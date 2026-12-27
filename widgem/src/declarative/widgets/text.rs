use {
    crate::{
        declarative::{
            accessibility::{
                Accessibility, AccessibilityNodes, AccessibilityQuery, ActionData, ActionRequest,
                TextSelection, WidgetWithAccessibility,
            },
            bind::Bind,
            build_context::BuildContext,
            build_output::BuildOutput,
            draw::{DrawContext, WidgetWithDraw},
            event::{Event, EventEmitter, Handler},
            input::{
                FocusEvent, FocusReason, InputMethodEvent, KeyEvents, KeyboardInput, MouseEvents,
                MouseInputEvent, MouseMoveEvent, WidgetWithKeyEvents, WidgetWithMouseEvents,
            },
            layout::{
                ArrangeContext, SizeHint, SizeHintRequest, WidgetWithLayout, WidgetWithSizeHint,
            },
            property::{ObservableProperty, Property},
            style::{
                InheritedStyle, Style, StyleComputer, TextStyle, WidgetWithItemStyle,
                WidgetWithStyle,
            },
            system::{System, SystemContext},
            timer::Timer,
            widget::{Build, TypeMismatch, UpdateFlags, Widget, WidgetBox, WidgetCommon},
        },
        shortcut::standard_shortcuts,
        text::{
            Metadata,
            action::Action,
            edit::Edit,
            editor::{Editor, EditorDrawStyle},
            text_without_preedit, unrestricted_text_size,
        },
        types::{LogicalPixels, PhysicalPixels, Point, PpxSuffix, Rect, Size},
    },
    anyhow::{Context, bail},
    cosmic_text::{
        Attrs, Buffer, Cursor, FontSystem, Metrics, Motion, Scroll, Selection, Shaping, Wrap,
    },
    derive_more::Debug,
    std::{
        borrow::Cow,
        cmp::{max, min},
        sync::{Mutex, MutexGuard, PoisonError},
        time::Duration,
    },
    tiny_skia::{Color, Paint, Pixmap, Shader, Transform},
    tracing::warn,
    winit::{
        event::{ElementState, Ime, MouseButton},
        keyboard::{Key, ModifiersState, NamedKey},
        window::CursorIcon,
    },
};

mod accessibility;
#[cfg(test)]
mod tests;

/// A widget that displays a text and, if it's editable, lets the user edit it.
///
/// An editable text handles the keyboard and input method events it receives:
/// the keys that move the cursor, select and delete the text, the clipboard shortcuts
/// and the input of a text. When the user changes the text, the widget shows the new text.
/// If `text` is not specified, it changes as well. If it's specified, it stays as it is,
/// and the widget emits `text_change_requested` with the new text (see `ObservableProperty`).
/// The handler of `text_change_requested` is expected to build the widget with the new text.
/// If the text that is specified is the text that the widget already shows, the cursor
/// and the selection stay in place. Any other text replaces the shown text
/// and puts the cursor at its end: this is what happens to an edit
/// that the handler doesn't accept. The cursor is at the start of the text
/// that the widget is created with.
///
/// An editable text also handles the mouse: a press of the left button puts
/// the cursor at the pointer, and moving the pointer while the button is held
/// selects the text (see `WidgetWithMouseEvents::mouse_input`).
///
/// On the platforms that have the primary selection (see
/// `System::supports_primary_selection`), the text selected by the user becomes
/// the primary selection, and a press of the middle mouse button pastes
/// the primary selection at the pointer.
///
/// The widget is not focusable unless `with_focusable(true)` is used. Normally
/// another widget receives the focus and names the text as its key event delegate
/// (see `WidgetWithKeyEvents::key_event_delegate`).
///
/// The cursor is shown while the widget is editable and has the focus. It blinks,
/// starting again from the phase in which it's visible whenever the user does something
/// with the text.
///
/// The widget doesn't scroll its text: the part of the text that doesn't fit
/// into the widget is cut off. A widget that shows a part of the text
/// (e.g. `TextInput` or `ScrollArea`) gives the text the size it needs and is asked
/// to show the cursor (see `WidgetWithLayout::arrange`).
///
/// Assistive technologies see the widget as a label, or as a text input
/// if it's editable (see `WidgetWithAccessibility::accessibility_nodes`).
#[derive(Debug, Clone)]
pub struct Text {
    text: ObservableProperty<String>,
    editable: Property<bool>,
    multiline: Property<bool>,
    wrap: Property<Wrap>,
    /// Emitted with the selected part of the text when it changes
    /// (see `on_selected_text_changed`).
    #[debug(skip)]
    selected_text_changed: EventEmitter<String>,
    #[debug(skip)]
    mouse_events: MouseEvents,
    #[debug(skip)]
    key_events: KeyEvents,
    #[debug(skip)]
    style: Style,
    #[debug(skip)]
    accessibility: Accessibility,
    #[debug(skip)]
    common: WidgetCommon,
    /// Whether the widget has the keyboard focus or is a key event delegate
    /// of the widget that has it.
    #[debug(skip)]
    is_focused: bool,
    /// Whether the text is being selected with the left mouse button that is held.
    #[debug(skip)]
    is_selecting_with_mouse: bool,
    /// The selected text as it was when the primary selection was updated last.
    #[debug(skip)]
    published_selection: String,
    /// The selected text that `selected_text_changed` was emitted with last.
    #[debug(skip)]
    reported_selection: String,
    /// Shaped text. It exists only in a persistent widget: it's created by `added`.
    ///
    /// The text, the cursor and the selection are the state of the widget:
    /// they are changed only by its event handlers. The layout of the text
    /// is changed by everything that measures or shows it.
    #[debug(skip)]
    editor: Option<Locked<Editor<'static>>>,
    /// Image of the text that was drawn last. It exists only in a persistent widget.
    #[debug(skip)]
    image: Locked<Option<TextImage>>,
    /// The timer that makes the cursor blink. It ticks while the widget is editable
    /// and has the focus.
    #[debug(skip)]
    blink_timer: Option<Timer>,
    /// Whether the cursor is in the phase of blinking in which it's not shown.
    #[debug(skip)]
    is_cursor_blinked_out: bool,
    /// The area of the cursor that the widgets containing this widget
    /// have been asked to show last (see `WidgetWithLayout::arrange`).
    /// `None` if they have to be asked again, wherever the cursor is.
    #[debug(skip)]
    requested_cursor_rect: Locked<Option<Rect>>,
    /// Whether the widget that builds this widget has replaced the text
    /// and the closest widget that scrolls the text has not been asked to show
    /// the cursor since then (see `WidgetWithLayout::arrange`).
    #[debug(skip)]
    is_replaced_text_unshown: Locked<bool>,
}

/// A value that can be changed through a shared reference to the widget: by what
/// measures, draws or describes the widget and so cannot change the widget itself
/// (e.g. `WidgetWithDraw::draw`). It's cloned with the widget.
///
/// Nothing that the rest of the system should learn about may be changed
/// through `lock`: only what is calculated from the widget and can be calculated again.
struct Locked<T>(Mutex<T>);

impl<T> Locked<T> {
    fn new(value: T) -> Self {
        Self(Mutex::new(value))
    }

    /// Returns the value for a function that cannot change the widget.
    fn lock(&self) -> MutexGuard<'_, T> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Returns the value for a function that can change the widget, without locking.
    fn get_mut(&mut self) -> &mut T {
        self.0.get_mut().unwrap_or_else(PoisonError::into_inner)
    }
}

impl<T: Clone> Clone for Locked<T> {
    fn clone(&self) -> Self {
        Self::new(self.lock().clone())
    }
}

/// Time between the cursor of an edited text being shown and hidden when it blinks.
const CURSOR_BLINK_INTERVAL: Duration = Duration::from_millis(500);

/// Width of the cursor of an edited text that the editor draws, in physical pixels.
const CURSOR_WIDTH: i32 = 1;

/// Color of the selected text when the stylesheet doesn't describe the selection.
fn default_selected_text() -> Color {
    Color::WHITE
}

/// Background of the selected text when the stylesheet doesn't describe the selection.
fn default_selection_background() -> Color {
    Color::from_rgba8(100, 100, 150, 255)
}

/// Image of a text and what it depends on, apart from the content of the buffer.
#[derive(Clone)]
struct TextImage {
    pixmap: Pixmap,
    colors: TextColors,
}

/// Colors that a text is drawn with.
#[derive(Clone, Copy, PartialEq)]
struct TextColors {
    text: Color,
    selected_text: Color,
    selection_background: Color,
}

impl TextColors {
    /// Returns the colors of a text with this style.
    ///
    /// If the stylesheet has no `::selection` rule for the widget, the selected text
    /// is white on a blue-gray background, so the selection can be seen without a theme.
    /// If the rule only has a background, the selected text keeps the color of the text.
    fn new(style: &InheritedStyle) -> Self {
        let (selected_text, selection_background) =
            match (style.selection_color, style.selection_background) {
                (None, None) => (default_selected_text(), default_selection_background()),
                (color, background) => (
                    color.unwrap_or(style.color),
                    background.unwrap_or(Color::TRANSPARENT),
                ),
            };
        Self {
            text: style.color,
            selected_text,
            selection_background,
        }
    }

    fn editor_style(&self) -> EditorDrawStyle {
        EditorDrawStyle {
            text_color: to_cosmic_color(self.text),
            cursor_color: to_cosmic_color(self.text),
            selection_color: to_cosmic_color(self.selection_background),
            selected_text_color: to_cosmic_color(self.selected_text),
        }
    }
}

/// A line under a part of the text that an input method is composing,
/// in the coordinates of the text.
#[derive(Debug, Clone, Copy, PartialEq)]
struct PreeditUnderline {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    color: cosmic_text::Color,
}

/// Returns the lines that mark the text that an input method is composing:
/// one line for each run of its glyphs that follow each other in a line of the text.
///
/// A line is drawn in the middle of the space between the baseline of the text
/// and the bottom of its line, with the color of the glyphs (`text_color`
/// if they don't have their own). The text must be shaped.
fn preedit_underlines(buffer: &Buffer, text_color: cosmic_text::Color) -> Vec<PreeditUnderline> {
    let mut underlines: Vec<PreeditUnderline> = Vec::new();
    for run in buffer.layout_runs() {
        let height = (run.line_height / 16.0).round().max(1.0);
        let space_below_baseline = run.line_top + run.line_height - run.line_y;
        let y = (run.line_y + (space_below_baseline - height) / 2.0).round() as i32;
        // The underline of the previous glyph of this line, if it's composed text as well.
        let mut current: Option<usize> = None;
        for glyph in run.glyphs {
            if !Metadata(glyph.metadata).is_preedit() {
                current = None;
                continue;
            }
            let color = glyph.color_opt.unwrap_or(text_color);
            let start = glyph.x.floor() as i32;
            let end = (glyph.x + glyph.w).ceil() as i32;
            let extended = current
                .map(|index| &mut underlines[index])
                .filter(|underline| underline.color == color);
            if let Some(underline) = extended {
                let old_end = underline.x + underline.width as i32;
                let new_start = min(underline.x, start);
                underline.width = (max(old_end, end) - new_start).max(0) as u32;
                underline.x = new_start;
            } else {
                current = Some(underlines.len());
                underlines.push(PreeditUnderline {
                    x: start,
                    y,
                    width: (end - start).max(0) as u32,
                    height: height as u32,
                    color,
                });
            }
        }
    }
    underlines
}

fn to_cosmic_color(color: Color) -> cosmic_text::Color {
    let color = color.to_color_u8();
    cosmic_text::Color::rgba(color.red(), color.green(), color.blue(), color.alpha())
}

/// Creates an empty text.
impl Default for Text {
    fn default() -> Self {
        Self {
            text: ObservableProperty::default(),
            editable: Property::unspecified(false),
            multiline: Property::unspecified(true),
            wrap: Property::unspecified(Wrap::WordOrGlyph),
            selected_text_changed: EventEmitter::new(),
            mouse_events: MouseEvents::default(),
            key_events: KeyEvents::default(),
            style: Style::default(),
            accessibility: Accessibility::default(),
            common: WidgetCommon::default(),
            is_focused: false,
            is_selecting_with_mouse: false,
            published_selection: String::new(),
            reported_selection: String::new(),
            editor: None,
            image: Locked::new(None),
            blink_timer: None,
            is_cursor_blinked_out: false,
            requested_cursor_rect: Locked::new(None),
            is_replaced_text_unshown: Locked::new(false),
        }
    }
}

impl Text {
    /// Creates an empty text. Use `with_text` to specify its content.
    pub fn new() -> Self {
        Self::default()
    }

    /// Specifies the text. It's empty by default.
    pub fn with_text(mut self, text: impl Into<String>) -> Self {
        self.text.specify(text.into());
        self
    }

    /// Binds `text` to a place in the widget being built (see `bind!`): specifies
    /// the text stored there and stores the text requested by the user there.
    pub fn bind_text<W: Widget>(mut self, ctx: &BuildContext<'_>, bind: Bind<W, String>) -> Self {
        self.text.bind(ctx, bind);
        self
    }

    /// Sets whether the user can edit the text. A text is not editable by default.
    pub fn with_editable(mut self, editable: bool) -> Self {
        self.editable.specify(editable);
        self
    }

    /// Sets whether the text can have more than one line. It can by default.
    ///
    /// A text of a single line is not wrapped, line breaks in it are replaced
    /// with spaces, and the keys that work with lines of a text are not handled:
    /// Enter, Up, Down and others.
    pub fn with_multiline(mut self, multiline: bool) -> Self {
        self.multiline.specify(multiline);
        self
    }

    /// Sets how the lines that are wider than the widget are wrapped.
    /// Default is `Wrap::WordOrGlyph`: between words, and inside a word that is
    /// wider than the widget. With `Wrap::None`, a line of the text is a line
    /// on the screen, and the part of it that doesn't fit into the widget is cut off.
    ///
    /// A text of a single line (see `with_multiline`) is never wrapped.
    pub fn with_wrap(mut self, wrap: Wrap) -> Self {
        self.wrap.specify(wrap);
        self
    }

    /// Registers a handler of the event emitted when the user wants to change `text`
    /// while it's specified. It receives the new text.
    pub fn on_text_change_requested<W: Widget>(
        mut self,
        ctx: &BuildContext<'_>,
        handler: impl Handler<W, String>,
    ) -> Self {
        self.text.add_change_requested_handler(ctx, handler);
        self
    }

    /// Registers a handler of the event emitted when `text` changes, whatever the reason.
    /// It receives the new text.
    pub fn on_text_changed<W: Widget>(
        mut self,
        ctx: &BuildContext<'_>,
        handler: impl Handler<W, String>,
    ) -> Self {
        self.text.add_changed_handler(ctx, handler);
        self
    }

    /// Registers a handler of the event emitted when the selected part of the text
    /// changes, whatever the reason. It receives the selected text, which is empty
    /// if nothing is selected (see `selected_text`).
    ///
    /// This is how a widget that builds the text learns about its selection:
    /// it cannot read the state of its children.
    pub fn on_selected_text_changed<W: Widget>(
        mut self,
        ctx: &BuildContext<'_>,
        handler: impl Handler<W, String>,
    ) -> Self {
        self.selected_text_changed.add_handler(ctx, handler);
        self
    }

    /// The text. If it's specified, the changes made by the user are not a part of it until
    /// the widget is built with the changed text (see `on_text_change_requested`).
    pub fn text(&self) -> &str {
        self.text.get()
    }

    pub fn is_editable(&self) -> bool {
        *self.editable.get()
    }

    pub fn is_multiline(&self) -> bool {
        *self.multiline.get()
    }

    /// How the lines of the text are wrapped if it can have more than one line
    /// (see `with_wrap`).
    pub fn wrap(&self) -> Wrap {
        *self.wrap.get()
    }

    /// How the lines of the text are wrapped: a text of a single line is not.
    fn effective_wrap(&self) -> Wrap {
        if *self.multiline.get() {
            *self.wrap.get()
        } else {
            Wrap::None
        }
    }

    /// Returns the selected part of the text. Returns `None` if nothing is selected
    /// or this is not a persistent widget.
    pub fn selected_text(&self) -> Option<String> {
        let selection = self.editor.as_ref()?.lock().copy_selection()?;
        (!selection.is_empty()).then_some(selection)
    }

    /// Applies the font size and the line height of the style of the widget,
    /// which handles `event`, to the shaped text (see `apply_metrics`).
    fn apply_style<E>(&mut self, event: &Event<'_, E>) {
        let editor = self.editor.as_mut().map(Locked::get_mut);
        if let (Some(editor), Some(style)) = (editor, event.style()) {
            apply_metrics(editor, style.inherited());
        }
    }

    /// Shows the cursor if the widget is editable and has the focus, unless the cursor
    /// is in the hidden phase of blinking. Hides it otherwise.
    fn update_cursor_visibility(&mut self) {
        if let Some(editor) = self.editor.as_mut().map(Locked::get_mut) {
            editor.set_cursor_hidden(
                !*self.editable.get() || !self.is_focused || self.is_cursor_blinked_out,
            );
        }
    }

    /// Makes the cursor blink if the widget is editable and has the focus, starting
    /// from the phase in which the cursor is shown. Stops the blinking otherwise.
    ///
    /// It's called when something happens to the text or its cursor,
    /// so the user sees where the cursor is. For the same reason, the cursor
    /// is scrolled to (see `scroll_to_cursor`).
    fn restart_blink(&mut self, system: &mut SystemContext<'_>) {
        self.scroll_to_cursor();
        self.is_cursor_blinked_out = false;
        if *self.editable.get() && self.is_focused {
            match &self.blink_timer {
                Some(timer) => system.reset_timer(timer),
                None => {
                    let timer = system.add_interval(CURSOR_BLINK_INTERVAL, Self::blink);
                    self.blink_timer = Some(timer);
                }
            }
        } else if let Some(timer) = &self.blink_timer {
            system.cancel_timer(timer);
        }
        self.update_cursor_visibility();
    }

    /// Makes the widgets that contain this widget show the cursor when the layout
    /// is calculated, even if the cursor stays where it is
    /// (see `WidgetWithLayout::arrange`).
    fn scroll_to_cursor(&mut self) {
        *self.requested_cursor_rect.get_mut() = None;
    }

    /// Switches the phase of blinking of the cursor.
    fn blink(&mut self, _event: Event<'_, ()>) -> anyhow::Result<()> {
        self.is_cursor_blinked_out = !self.is_cursor_blinked_out;
        self.update_cursor_visibility();
        Ok(())
    }

    /// Changes `text` or emits `text_change_requested` if the text of the editor
    /// is not `old_text`, which is the text it had before the user's action.
    fn report_edit(&mut self, old_text: &str) {
        let Some(editor) = self.editor.as_mut().map(Locked::get_mut) else {
            return;
        };
        let text = editor.with_buffer(text_without_preedit);
        if text != old_text {
            self.text.set_or_emit(text);
        }
        // An edit replaces the selected text.
        self.report_selection();
    }

    /// Makes the text that an input method is composing a part of the text
    /// and tells the input method to discard it.
    fn interrupt_preedit(&mut self, system: &mut System) {
        let Some(editor) = self.editor.as_mut().map(Locked::get_mut) else {
            return;
        };
        let Some(preedit) = editor.preedit_text() else {
            return;
        };
        let old_text = editor.with_buffer(text_without_preedit);
        let action = Action::SetPreedit {
            preedit: String::new(),
            cursor: None,
            attrs: None,
        };
        editor.action(system.font_system_mut(), action);
        if !preedit.is_empty() {
            editor.insert_string(&preedit, None);
        }
        system.cancel_ime_preedit();
        self.report_edit(&old_text);
    }

    /// Emits `selected_text_changed` if the selected text is not the one
    /// that it was emitted with last. It's called after everything that can change
    /// the selection.
    fn report_selection(&mut self) {
        let selection = self.selected_text().unwrap_or_default();
        if selection != self.reported_selection {
            self.reported_selection.clone_from(&selection);
            self.selected_text_changed.emit(selection);
        }
    }

    /// Makes the text selected by the user the primary selection, if the platform
    /// has it and the selected text has changed. Also reports the selected text
    /// (see `report_selection`).
    ///
    /// Removing the selection keeps the primary selection, so a text can be pasted
    /// with the middle mouse button after the cursor is moved.
    fn publish_selection(&mut self, system: &mut System) {
        self.report_selection();
        if !system.supports_primary_selection() {
            return;
        }
        let selection = self.selected_text().unwrap_or_default();
        if selection == self.published_selection {
            return;
        }
        if !selection.is_empty() {
            if let Err(error) = system.set_primary_selection_text(&selection) {
                warn!("failed to set the primary selection: {error:#}");
            }
        }
        self.published_selection = selection;
    }

    /// Inserts the primary selection at the cursor.
    fn paste_primary_selection(&mut self, system: &mut System) {
        let Some(editor) = self.editor.as_mut().map(Locked::get_mut) else {
            return;
        };
        let old_text = editor.with_buffer(text_without_preedit);
        match system.primary_selection_text() {
            Ok(text) => {
                if !text.is_empty() {
                    editor.insert_string(&sanitize(&text, *self.multiline.get()), None);
                }
            }
            Err(error) => warn!("failed to paste the primary selection: {error:#}"),
        }
        self.report_edit(&old_text);
    }

    /// Handles a press of a mouse button on an editable text: puts the cursor
    /// at the pointer. Unless `is_single_click`, selects the text according to
    /// the number of clicks and the Shift key.
    ///
    /// Returns `false` if the press does nothing: it's on the text
    /// that an input method is composing.
    ///
    /// `origin` is the position of the text in the widget: the top left corner
    /// of the area inside its paddings and its border.
    fn press_at_pointer(
        &mut self,
        input: &MouseInputEvent,
        origin: Point,
        system: &mut System,
    ) -> anyhow::Result<bool> {
        let editor = self
            .editor
            .as_mut()
            .map(Locked::get_mut)
            .context("Text is not added to a tree")?;
        if system.font_system_mut().db().is_empty() {
            bail!("no fonts are loaded");
        }
        // Measuring the text leaves its lines laid out for another width
        // until the text is shaped again.
        shape(editor, system.font_system_mut());
        let x = (input.pos().x() - origin.x()).to_i32();
        let y = (input.pos().y() - origin.y()).to_i32();
        let Some(hit) = editor.with_buffer(|buffer| buffer.hit(x as f32, y as f32)) else {
            return Ok(false);
        };
        let is_in_preedit = hit.line == editor.cursor().line
            && editor
                .preedit_range()
                .is_some_and(|range| range.contains(&hit.index));
        if is_in_preedit {
            // The text that an input method is composing is left to the input method.
            return Ok(false);
        }
        self.interrupt_preedit(system);
        let Some(editor) = self.editor.as_mut().map(Locked::get_mut) else {
            return Ok(false);
        };
        shape(editor, system.font_system_mut());
        let action = if input.button() == MouseButton::Middle {
            Action::Click {
                x,
                y,
                select: false,
            }
        } else {
            match input.num_clicks().saturating_sub(1) % 3 {
                0 => Action::Click {
                    x,
                    y,
                    select: input.modifiers().shift_key(),
                },
                1 => Action::DoubleClick { x, y },
                _ => Action::TripleClick { x, y },
            }
        };
        editor.action(system.font_system_mut(), action);
        Ok(true)
    }

    /// Returns the size of the text when its height is not restricted.
    ///
    /// If `width` is specified, the text is wrapped at that width. Otherwise, its width
    /// is not restricted either.
    ///
    /// `style` is the inherited style of the widget: it provides the font size
    /// and the line height.
    ///
    /// Returns an error if this is not a persistent widget: only a widget
    /// that has been added to a tree can be measured. Also returns an error
    /// if `font_system` has no fonts: a text cannot be shaped without them.
    pub fn unrestricted_text_size(
        &self,
        font_system: &mut FontSystem,
        style: &InheritedStyle,
        width: Option<PhysicalPixels>,
    ) -> anyhow::Result<Size> {
        let editor = self
            .editor
            .as_ref()
            .context("Text is not added to a tree")?;
        if font_system.db().is_empty() {
            bail!("no fonts are loaded");
        }
        let mut editor = editor.lock();
        apply_metrics(&mut editor, style);
        Ok(editor.with_buffer_mut(|buffer| {
            unrestricted_text_size(
                &mut buffer.borrow_with(font_system),
                width.map(|width| width.to_i32() as f32),
            )
        }))
    }
}

/// Lays the text out in an area of the specified size, which must not be empty:
/// the lines are wrapped at its width (if the text can have more than one line),
/// and the lines that fit into it are shaped (see `shape`).
fn shape_for_size(editor: &mut Editor<'_>, font_system: &mut FontSystem, size: Size) {
    set_buffer_size(editor, font_system, size);
    shape(editor, font_system);
}

/// Sets the size of the area that the text is laid out in.
fn set_buffer_size(editor: &mut Editor<'_>, font_system: &mut FontSystem, size: Size) {
    let buffer_size = (
        Some(size.x().to_i32() as f32),
        Some(size.y().to_i32() as f32),
    );
    editor.with_buffer_mut(|buffer| {
        // Changing the size sets the redraw flag of the buffer.
        if buffer.size() != buffer_size {
            buffer
                .borrow_with(font_system)
                .set_size(buffer_size.0, buffer_size.1);
        }
    });
}

/// Shapes the lines that fit into the area of the text, starting with its first line.
///
/// The text is not scrolled in its area: the widgets that contain the widget
/// choose which part of it is shown. So the position of a line doesn't depend
/// on where the cursor is.
fn shape(editor: &mut Editor<'_>, font_system: &mut FontSystem) {
    // The editor scrolls the text to its cursor if the cursor is outside of the area,
    // which can be smaller than the text until the layout is calculated.
    editor.shape_as_needed(font_system, false);
    editor.with_buffer_mut(|buffer| {
        if buffer.scroll() != Scroll::default() {
            buffer.set_scroll(Scroll::default());
            buffer.borrow_with(font_system).shape_until_scroll(false);
        }
    });
}

/// Applies the font size and the line height of `style` to the text, if they are
/// not the ones it already has. It's done before the text is measured or shown,
/// wherever the style of the widget is available.
fn apply_metrics(editor: &mut Editor<'_>, style: &InheritedStyle) {
    let metrics = metrics(style);
    editor.with_buffer_mut(|buffer| {
        if buffer.metrics() != metrics {
            buffer.set_metrics(metrics);
        }
    });
}

/// Font size and line height of a text with the specified style, in physical pixels.
fn metrics(style: &InheritedStyle) -> Metrics {
    let to_physical = |value: LogicalPixels| {
        let value = value.to_physical(style.total_scale()).to_i32();
        // `cosmic_text` doesn't support zero values.
        value.max(1) as f32
    };
    Metrics {
        font_size: to_physical(style.font_size),
        line_height: to_physical(style.line_height()),
    }
}

fn set_buffer_text(buffer: &mut Buffer, text: &str) {
    buffer.set_text(text, &Attrs::new(), Shaping::Advanced, None);
}

/// Returns the text as a text with one line or many lines can have it:
/// line breaks in a text of one line are replaced with spaces.
fn sanitize(text: &str, is_multiline: bool) -> Cow<'_, str> {
    if is_multiline || !text.contains('\n') {
        text.into()
    } else {
        text.replace('\n', " ").into()
    }
}

/// Replaces the text of the editor and removes the selection. The cursor is put
/// at the end of the text if `cursor_at_end`, at the start of the text otherwise.
fn set_editor_text(editor: &mut Editor<'_>, text: &str, cursor_at_end: bool) {
    let end = editor.with_buffer_mut(|buffer| {
        set_buffer_text(buffer, text);
        let line = buffer.lines.len().saturating_sub(1);
        let index = buffer.lines.last().map_or(0, |line| line.text().len());
        Cursor::new(line, index)
    });
    editor.set_selection(Selection::None);
    editor.set_cursor(if cursor_at_end {
        end
    } else {
        Cursor::new(0, 0)
    });
}

/// What an editable text does when a key is pressed.
enum EditCommand {
    Action(Action),
    Cut,
    Copy,
    Paste,
    /// The key is consumed, but nothing is done: the command is not supported yet.
    Nothing,
}

/// Returns the command of the standard shortcut that the key press matches.
fn edit_command(input: &KeyboardInput, is_multiline: bool) -> Option<EditCommand> {
    let shortcuts = standard_shortcuts();
    let motion = |motion: Motion, select: bool| {
        EditCommand::Action(Action::Motion {
            motion: motion.into(),
            select,
        })
    };
    // The shortcut, whether it's only for a text with many lines, and its command.
    // If shortcuts overlap, the first one is used.
    let commands = [
        (
            &shortcuts.move_to_next_char,
            false,
            motion(Motion::Next, false),
        ),
        (
            &shortcuts.move_to_previous_char,
            false,
            motion(Motion::Previous, false),
        ),
        (
            &shortcuts.move_to_next_line,
            true,
            motion(Motion::Down, false),
        ),
        (
            &shortcuts.move_to_previous_line,
            true,
            motion(Motion::Up, false),
        ),
        (
            &shortcuts.move_to_next_page,
            true,
            motion(Motion::PageDown, false),
        ),
        (
            &shortcuts.move_to_previous_page,
            true,
            motion(Motion::PageUp, false),
        ),
        (
            &shortcuts.delete,
            false,
            EditCommand::Action(Action::Delete),
        ),
        (
            &shortcuts.backspace,
            false,
            EditCommand::Action(Action::Backspace),
        ),
        (&shortcuts.cut, false, EditCommand::Cut),
        (&shortcuts.copy, false, EditCommand::Copy),
        (&shortcuts.paste, false, EditCommand::Paste),
        (&shortcuts.undo, false, EditCommand::Nothing),
        (&shortcuts.redo, false, EditCommand::Nothing),
        (
            &shortcuts.select_all,
            false,
            EditCommand::Action(Action::SelectAll),
        ),
        (
            &shortcuts.deselect,
            false,
            EditCommand::Action(Action::ClearSelection),
        ),
        (
            &shortcuts.move_to_next_word,
            false,
            motion(Motion::NextWord, false),
        ),
        (
            &shortcuts.move_to_previous_word,
            false,
            motion(Motion::PreviousWord, false),
        ),
        (
            &shortcuts.move_to_start_of_line,
            false,
            motion(Motion::Home, false),
        ),
        (
            &shortcuts.move_to_end_of_line,
            false,
            motion(Motion::End, false),
        ),
        (
            &shortcuts.move_to_start_of_paragraph,
            true,
            motion(Motion::ParagraphStart, false),
        ),
        (
            &shortcuts.move_to_end_of_paragraph,
            true,
            motion(Motion::ParagraphEnd, false),
        ),
        (
            &shortcuts.move_to_start_of_document,
            true,
            motion(Motion::BufferStart, false),
        ),
        (
            &shortcuts.move_to_end_of_document,
            true,
            motion(Motion::BufferEnd, false),
        ),
        (
            &shortcuts.select_next_char,
            false,
            motion(Motion::Next, true),
        ),
        (
            &shortcuts.select_previous_char,
            false,
            motion(Motion::Previous, true),
        ),
        (
            &shortcuts.select_next_line,
            true,
            motion(Motion::Down, true),
        ),
        (
            &shortcuts.select_previous_line,
            true,
            motion(Motion::Up, true),
        ),
        (
            &shortcuts.select_next_page,
            true,
            motion(Motion::PageDown, true),
        ),
        (
            &shortcuts.select_previous_page,
            true,
            motion(Motion::PageUp, true),
        ),
        (
            &shortcuts.select_next_word,
            false,
            motion(Motion::NextWord, true),
        ),
        (
            &shortcuts.select_previous_word,
            false,
            motion(Motion::PreviousWord, true),
        ),
        (
            &shortcuts.select_start_of_line,
            false,
            motion(Motion::Home, true),
        ),
        (
            &shortcuts.select_end_of_line,
            false,
            motion(Motion::End, true),
        ),
        (
            &shortcuts.select_start_of_paragraph,
            true,
            motion(Motion::ParagraphStart, true),
        ),
        (
            &shortcuts.select_end_of_paragraph,
            true,
            motion(Motion::ParagraphEnd, true),
        ),
        (
            &shortcuts.select_start_of_document,
            true,
            motion(Motion::BufferStart, true),
        ),
        (
            &shortcuts.select_end_of_document,
            true,
            motion(Motion::BufferEnd, true),
        ),
        (
            &shortcuts.delete_start_of_word,
            false,
            EditCommand::Action(Action::DeleteStartOfWord),
        ),
        (
            &shortcuts.delete_end_of_word,
            false,
            EditCommand::Action(Action::DeleteEndOfWord),
        ),
        (
            &shortcuts.insert_paragraph_separator,
            true,
            EditCommand::Action(Action::Enter),
        ),
    ];
    let mut commands = commands.into_iter();
    let (_, _, command) = commands.find(|(shortcut, is_multiline_only, _)| {
        (is_multiline || !is_multiline_only) && input.matches(shortcut)
    })?;
    Some(command)
}

/// Returns the text that a key press adds to an edited text.
fn typed_text(input: &KeyboardInput) -> Option<&str> {
    let text = input.text.as_deref()?;
    if let Key::Named(key) = &input.logical_key {
        if [NamedKey::Tab, NamedKey::Enter, NamedKey::Escape].contains(key) {
            return None;
        }
    }
    // Ctrl with Alt is AltGr, which is used to type characters.
    let modifiers = input.modifiers;
    let is_control =
        modifiers.contains(ModifiersState::CONTROL) && !modifiers.contains(ModifiersState::ALT);
    if is_control || modifiers.contains(ModifiersState::SUPER) {
        return None;
    }
    if text.is_empty() || text.chars().any(char::is_control) {
        return None;
    }
    Some(text)
}

impl Build for Text {
    /// Returns nothing: the widget displays the text itself.
    fn build(&self, _ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        Ok(BuildOutput::new())
    }
}

impl Widget for Text {
    fn update(
        &mut self,
        new: &dyn Widget,
        mut event: Event<'_, ()>,
    ) -> Result<UpdateFlags, TypeMismatch> {
        let Self {
            text,
            editable,
            multiline,
            wrap,
            selected_text_changed,
            mouse_events,
            key_events,
            style,
            accessibility,
            common,
            is_focused: _,
            is_selecting_with_mouse: _,
            published_selection: _,
            reported_selection: _,
            editor: _,
            image: _,
            blink_timer: _,
            is_cursor_blinked_out: _,
            requested_cursor_rect: _,
            is_replaced_text_unshown: _,
        } = new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        let mut flags = UpdateFlags::default();
        let editable_flags = self.editable.update(editable);
        let multiline_flags = self.multiline.update(multiline);
        let wrap_flags = self.wrap.update(wrap);
        let mut text_flags = self.text.update(text);
        let wrap = self.effective_wrap();
        if let Some(editor) = self.editor.as_mut().map(Locked::get_mut) {
            if !multiline_flags.is_empty() || !wrap_flags.is_empty() {
                editor.with_buffer_mut(|buffer| buffer.set_wrap(wrap));
            }
            // The editor can have another text even if the specified text is the same:
            // the text edited by the user. And if it already has the new text,
            // its cursor and selection are kept.
            let text = sanitize(self.text.get(), *self.multiline.get());
            if editor.with_buffer(text_without_preedit) != *text {
                // The text is shaped when it's measured.
                set_editor_text(editor, &text, *self.editable.get());
                text_flags |= UpdateFlags::data_modified;
                *self.is_replaced_text_unshown.get_mut() = true;
            }
        }
        flags |= self.selected_text_changed.update(selected_text_changed);
        // A text that is replaced loses its selection.
        self.report_selection();
        if !editable_flags.is_empty() {
            self.restart_blink(event.system());
        }
        flags |= editable_flags | multiline_flags | wrap_flags | text_flags;
        flags |= self.mouse_events.update(mouse_events);
        flags |= self.key_events.update(key_events);
        flags |= self.style.update(style);
        flags |= self.accessibility.update(accessibility);
        flags |= self.common.update(common);
        Ok(flags)
    }

    fn added(&mut self, _event: Event<'_, ()>) -> anyhow::Result<()> {
        // The metrics are replaced when the style is available (see `apply_metrics`).
        let mut buffer = Buffer::new_empty(metrics(&InheritedStyle::default()));
        buffer.set_wrap(self.effective_wrap());
        let mut editor = Editor::new(buffer);
        let text = sanitize(self.text.get(), *self.multiline.get());
        set_editor_text(&mut editor, &text, false);
        // The widget doesn't have the focus yet.
        editor.set_cursor_hidden(true);
        self.editor = Some(Locked::new(editor));
        Ok(())
    }

    fn clone_box(&self) -> WidgetBox {
        self.clone().boxed()
    }

    fn as_widget_with_mouse_events(&self) -> Option<&dyn WidgetWithMouseEvents> {
        Some(self)
    }

    fn as_widget_with_mouse_events_mut(&mut self) -> Option<&mut dyn WidgetWithMouseEvents> {
        Some(self)
    }

    fn as_widget_with_key_events(&self) -> Option<&dyn WidgetWithKeyEvents> {
        Some(self)
    }

    fn as_widget_with_key_events_mut(&mut self) -> Option<&mut dyn WidgetWithKeyEvents> {
        Some(self)
    }

    fn as_widget_with_style(&self) -> Option<&dyn WidgetWithStyle> {
        Some(self)
    }

    fn as_widget_with_size_hint(&self) -> Option<&dyn WidgetWithSizeHint> {
        Some(self)
    }

    fn as_widget_with_layout(&self) -> Option<&dyn WidgetWithLayout> {
        Some(self)
    }

    fn as_widget_with_draw(&self) -> Option<&dyn WidgetWithDraw> {
        Some(self)
    }

    fn as_widget_with_accessibility(&self) -> Option<&dyn WidgetWithAccessibility> {
        Some(self)
    }

    fn as_widget_with_accessibility_mut(&mut self) -> Option<&mut dyn WidgetWithAccessibility> {
        Some(self)
    }

    fn style_computer(&self) -> Option<StyleComputer> {
        Some(TextStyle::compute)
    }

    fn common(&self) -> &WidgetCommon {
        &self.common
    }

    fn common_mut(&mut self) -> &mut WidgetCommon {
        &mut self.common
    }
}

impl AsRef<MouseEvents> for Text {
    fn as_ref(&self) -> &MouseEvents {
        &self.mouse_events
    }
}

impl AsMut<MouseEvents> for Text {
    fn as_mut(&mut self) -> &mut MouseEvents {
        &mut self.mouse_events
    }
}

impl WidgetWithMouseEvents for Text {
    /// Puts the cursor of an editable text at the pointer when the left button
    /// is pressed. With Shift, the text between the cursor and the pointer is selected.
    /// A double click selects the word at the pointer, a triple click selects the line.
    ///
    /// On the platforms that have the primary selection, a press of the middle button
    /// puts the cursor at the pointer and inserts the primary selection there,
    /// and the text that is selected when the left button is pressed or released
    /// becomes the primary selection.
    ///
    /// The text that an input method is composing becomes a part of the text,
    /// unless the press is on it: such a press does nothing.
    ///
    /// All presses and releases are consumed, so the widget grabs the mouse
    /// while a button is held, and a press gives the focus to the widget
    /// or to its closest ancestor that can receive it.
    ///
    /// Nothing is consumed if the text is not editable. Returns an error
    /// if the application has no fonts.
    fn mouse_input(&mut self, mut event: Event<'_, MouseInputEvent>) -> anyhow::Result<bool> {
        self.apply_style(&event);
        if !*self.editable.get() {
            return Ok(false);
        }
        let input = event.data().clone();
        let origin = content_origin(&event);
        let system = event.system();
        match (input.button(), input.state()) {
            (MouseButton::Left, ElementState::Pressed) => {
                if self.press_at_pointer(&input, origin, system)? {
                    self.is_selecting_with_mouse = true;
                }
                self.publish_selection(system);
            }
            (MouseButton::Left, ElementState::Released) => {
                self.is_selecting_with_mouse = false;
                self.publish_selection(system);
            }
            (MouseButton::Middle, ElementState::Pressed) => {
                if system.supports_primary_selection()
                    && self.press_at_pointer(&input, origin, system)?
                {
                    self.paste_primary_selection(system);
                }
            }
            _ => {}
        }
        if input.state() == ElementState::Pressed {
            self.restart_blink(system);
        }
        Ok(true)
    }

    /// The mouse pointer has the shape of a text cursor over an editable text.
    fn cursor_icon(&self) -> Option<CursorIcon> {
        self.editable.get().then_some(CursorIcon::Text)
    }

    /// Selects the text of an editable text from the place where the left button
    /// was pressed to the pointer, while the button is held. After a double
    /// or a triple click, whole words or lines are selected. The end of the selection
    /// that follows the pointer is scrolled to.
    ///
    /// The event is consumed only while the text is being selected.
    fn mouse_move(&mut self, mut event: Event<'_, MouseMoveEvent>) -> anyhow::Result<bool> {
        self.apply_style(&event);
        if !*self.editable.get() || !self.is_selecting_with_mouse {
            return Ok(false);
        }
        let editor = self
            .editor
            .as_mut()
            .map(Locked::get_mut)
            .context("Text is not added to a tree")?;
        let origin = content_origin(&event);
        let pos = event.data().pos();
        let pos = Point::new(pos.x() - origin.x(), pos.y() - origin.y());
        let font_system = event.system().font_system_mut();
        // The text is measured again after each event.
        shape(editor, font_system);
        let action = Action::Drag {
            x: pos.x().to_i32(),
            y: pos.y().to_i32(),
        };
        editor.action(font_system, action);
        // The pointer can be outside of the part of the text that is shown.
        self.scroll_to_cursor();
        self.report_selection();
        Ok(true)
    }
}

impl AsRef<KeyEvents> for Text {
    fn as_ref(&self) -> &KeyEvents {
        &self.key_events
    }
}

impl AsMut<KeyEvents> for Text {
    fn as_mut(&mut self) -> &mut KeyEvents {
        &mut self.key_events
    }
}

impl WidgetWithKeyEvents for Text {
    /// Edits the text if it's editable.
    ///
    /// A press of a key is consumed if it's one of the standard shortcuts
    /// of a text editor (even if it changes nothing) or it types a text.
    /// The clipboard shortcuts work with the clipboard of `System`.
    /// The text that is selected after the press becomes the primary selection
    /// on the platforms that have it.
    /// Tab, Escape without a selection to remove, and Enter in a text of a single line
    /// are not consumed. All releases are consumed.
    ///
    /// Nothing is consumed if the text is not editable. Returns an error
    /// if the application has no fonts: a text cannot be edited without them.
    fn keyboard_input(&mut self, mut event: Event<'_, KeyboardInput>) -> anyhow::Result<bool> {
        self.apply_style(&event);
        if !*self.editable.get() {
            return Ok(false);
        }
        let editor = self
            .editor
            .as_mut()
            .map(Locked::get_mut)
            .context("Text is not added to a tree")?;
        let input = event.data().clone();
        if !input.is_pressed() {
            return Ok(true);
        }
        if event.system().font_system_mut().db().is_empty() {
            bail!("no fonts are loaded");
        }
        let old_text = editor.with_buffer(text_without_preedit);
        let system = event.system();
        match edit_command(&input, *self.multiline.get()) {
            Some(EditCommand::Action(action)) => {
                if action == Action::ClearSelection && !editor.has_selection() {
                    return Ok(false);
                }
                // Measuring the text leaves its lines laid out for another width
                // until the text is shaped again, and the keys that work
                // with lines depend on it.
                shape(editor, system.font_system_mut());
                editor.action(system.font_system_mut(), action);
            }
            Some(EditCommand::Cut) => {
                if let Some(text) = editor.copy_selection() {
                    if !text.is_empty() {
                        system.set_clipboard_text(&text)?;
                        editor.delete_selection();
                    }
                }
            }
            Some(EditCommand::Copy) => {
                if let Some(text) = editor.copy_selection() {
                    if !text.is_empty() {
                        system.set_clipboard_text(&text)?;
                    }
                }
            }
            Some(EditCommand::Paste) => match system.clipboard_text() {
                Ok(text) => {
                    if !text.is_empty() {
                        editor.insert_string(&sanitize(&text, *self.multiline.get()), None);
                    }
                }
                Err(error) => warn!("failed to paste: {error:#}"),
            },
            Some(EditCommand::Nothing) => {}
            None => {
                let Some(text) = typed_text(&input) else {
                    return Ok(false);
                };
                editor.insert_string(&sanitize(text, *self.multiline.get()), None);
            }
        }
        self.report_edit(&old_text);
        self.publish_selection(system);
        self.restart_blink(system);
        Ok(true)
    }

    /// Shows the text that the input method is composing (the preedit) at the cursor
    /// and inserts the text that it commits. Consumes the event.
    ///
    /// Nothing is done if the text is not editable. Returns an error
    /// if the application has no fonts.
    fn input_method_event(
        &mut self,
        mut event: Event<'_, InputMethodEvent>,
    ) -> anyhow::Result<bool> {
        self.apply_style(&event);
        if !*self.editable.get() {
            return Ok(false);
        }
        let editor = self
            .editor
            .as_mut()
            .map(Locked::get_mut)
            .context("Text is not added to a tree")?;
        if event.system().font_system_mut().db().is_empty() {
            bail!("no fonts are loaded");
        }
        let old_text = editor.with_buffer(text_without_preedit);
        match event.data().ime().clone() {
            Ime::Enabled | Ime::Disabled => {}
            Ime::Preedit(preedit, cursor) => {
                let action = Action::SetPreedit {
                    preedit: sanitize(&preedit, *self.multiline.get()).into_owned(),
                    cursor,
                    attrs: None,
                };
                editor.action(event.system().font_system_mut(), action);
            }
            Ime::Commit(text) => {
                if !text.is_empty() {
                    editor.insert_string(&sanitize(&text, *self.multiline.get()), None);
                }
            }
        }
        self.report_edit(&old_text);
        self.restart_blink(event.system());
        Ok(true)
    }

    /// Shows the cursor of an editable text while it has the focus
    /// and makes it blink.
    ///
    /// The whole text is selected when the focus is received with the Tab key.
    /// When the focus is lost, the selection is removed. When the focus
    /// or the focus of the window is lost, the text that an input method
    /// is composing becomes a part of the text. In both cases, selecting with the mouse
    /// stops: the release of the button can be missed.
    fn focus_event(&mut self, mut event: Event<'_, FocusEvent>) -> anyhow::Result<()> {
        self.apply_style(&event);
        match *event.data() {
            FocusEvent::In(reason) => {
                self.is_focused = true;
                if reason == FocusReason::Tab && *self.editable.get() {
                    if let Some(editor) = self.editor.as_mut().map(Locked::get_mut) {
                        editor.action(event.system().font_system_mut(), Action::SelectAll);
                        if !editor.has_selection() {
                            // The cursor is not shown while there is a selection,
                            // even if it's empty.
                            editor.set_selection(Selection::None);
                        }
                    }
                }
            }
            FocusEvent::Out => {
                self.is_focused = false;
                self.is_selecting_with_mouse = false;
                self.interrupt_preedit(event.system());
                if let Some(editor) = self.editor.as_mut().map(Locked::get_mut) {
                    editor.set_selection(Selection::None);
                }
            }
            FocusEvent::WindowFocusChanged(is_window_focused) => {
                if !is_window_focused {
                    self.is_selecting_with_mouse = false;
                    self.interrupt_preedit(event.system());
                }
            }
        }
        self.report_selection();
        self.restart_blink(event.system());
        Ok(())
    }

    fn is_focusable_by_default(&self) -> bool {
        false
    }

    fn accepts_input_method(&self) -> bool {
        *self.editable.get()
    }
}

impl AsRef<Style> for Text {
    fn as_ref(&self) -> &Style {
        &self.style
    }
}

impl AsMut<Style> for Text {
    fn as_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

impl WidgetWithStyle for Text {}

impl WidgetWithItemStyle for Text {}

impl AsRef<Accessibility> for Text {
    fn as_ref(&self) -> &Accessibility {
        &self.accessibility
    }
}

impl AsMut<Accessibility> for Text {
    fn as_mut(&mut self) -> &mut Accessibility {
        &mut self.accessibility
    }
}

impl WidgetWithAccessibility for Text {
    /// Returns a node with the text as its value: a label, or a text input
    /// (of a single line or of many lines) if the text is editable. An editable text
    /// can be replaced and selected by an assistive technology.
    ///
    /// The lines of the text as they are displayed in the widget are text runs:
    /// additional nodes with the positions of the characters and the words.
    /// The selection and the cursor of an editable text are reported
    /// as the text selection. Only the lines that fit into the widget have text runs,
    /// and there are none if the application has no fonts.
    ///
    /// Returns no nodes if this is not a persistent widget.
    fn accessibility_nodes(
        &self,
        mut event: Event<'_, AccessibilityQuery>,
    ) -> anyhow::Result<Option<AccessibilityNodes>> {
        let Some(editor) = &self.editor else {
            return Ok(None);
        };
        let mut editor = editor.lock();
        let editor = &mut *editor;
        if let Some(style) = event.style() {
            apply_metrics(editor, style.inherited());
        }
        let role = if !*self.editable.get() {
            accesskit::Role::Label
        } else if *self.multiline.get() {
            accesskit::Role::MultilineTextInput
        } else {
            accesskit::Role::TextInput
        };
        let mut node = accesskit::Node::new(role);
        node.set_value(editor.with_buffer(text_without_preedit));
        if *self.editable.get() {
            node.add_action(accesskit::Action::SetValue);
            node.add_action(accesskit::Action::SetTextSelection);
        }
        let mut nodes = AccessibilityNodes::new(node);
        // The text is inside the paddings and the border of the widget.
        let whole = Rect::from_pos_size(Point::default(), event.data().size);
        let content = event
            .geometry()
            .map_or(whole, |geometry| geometry.content_rect());
        let size = content.size();
        let font_system = event.system().font_system_mut();
        if font_system.db().is_empty() || size.x() <= 0.ppx() || size.y() <= 0.ppx() {
            return Ok(Some(nodes));
        }
        shape_for_size(editor, font_system, size);
        let width = size.x().to_i32() as f32;
        let origin = (
            content.left().to_i32() as f32,
            content.top().to_i32() as f32,
        );
        let runs = editor.with_buffer(|buffer| accessibility::text_runs(buffer, width, origin));
        if *self.editable.get() {
            let cursor = editor.cursor();
            let anchor = match editor.selection() {
                Selection::None => cursor,
                Selection::Normal(anchor) => anchor,
                Selection::Line(_) | Selection::Word(_) => {
                    // The cursor is at one of the ends of the selected lines or words.
                    match editor.selection_bounds() {
                        Some((start, end)) => {
                            if start == cursor {
                                end
                            } else {
                                start
                            }
                        }
                        None => cursor,
                    }
                }
            };
            // The ends of the selection have no positions if their lines don't fit
            // into the widget.
            if let Some(focus) = accessibility::position_of(&runs, cursor) {
                let anchor = accessibility::position_of(&runs, anchor).unwrap_or(focus);
                nodes = nodes.with_text_selection(TextSelection { anchor, focus });
            }
        }
        for (index, run) in runs.into_iter().enumerate() {
            nodes = nodes.with_child(accessibility::run_key(index), run.node)?;
        }
        Ok(Some(nodes))
    }

    /// Handles the actions of an editable text.
    ///
    /// - `SetValue` replaces the text as if the user has typed the new one:
    ///   `text_change_requested` is emitted if the text has changed.
    /// - `SetTextSelection` selects the text between two positions in the text runs
    ///   and puts the cursor at the second one.
    ///
    /// Returns an error if the text is not editable, if it's another action,
    /// if the data of the action is not what the action requires,
    /// or if the application has no fonts.
    fn action_request(&mut self, mut event: Event<'_, ActionRequest>) -> anyhow::Result<()> {
        self.apply_style(&event);
        if !*self.editable.get() {
            bail!(
                "unsupported action of a text that is not editable: {:?}",
                event.data().action
            );
        }
        let editor = self
            .editor
            .as_mut()
            .map(Locked::get_mut)
            .context("Text is not added to a tree")?;
        let request = event.data().clone();
        let system = event.system();
        if system.font_system_mut().db().is_empty() {
            bail!("no fonts are loaded");
        }
        match (request.action, request.data) {
            (accesskit::Action::SetValue, Some(ActionData::Other(data))) => {
                let text = match data {
                    accesskit::ActionData::Value(text) => text.into_string(),
                    accesskit::ActionData::NumericValue(value) => value.to_string(),
                    _ => bail!("unexpected data of SetValue: {data:?}"),
                };
                let old_text = editor.with_buffer(text_without_preedit);
                let text = sanitize(&text, *self.multiline.get());
                if old_text != *text {
                    // The cursor stays in the same place if possible.
                    let cursor = editor.cursor();
                    set_editor_text(editor, &text, false);
                    let is_valid = editor.with_buffer(|buffer| {
                        let line = buffer.lines.get(cursor.line);
                        line.is_some_and(|line| line.text().is_char_boundary(cursor.index))
                    });
                    if is_valid {
                        editor.set_cursor(cursor);
                    }
                }
                self.report_edit(&old_text);
            }
            (accesskit::Action::SetTextSelection, Some(ActionData::SetTextSelection(data))) => {
                // The positions refer to the text runs as they were reported.
                shape(editor, system.font_system_mut());
                let width = editor.with_buffer(|buffer| buffer.size().0.unwrap_or(0.0));
                let runs = editor
                    .with_buffer(|buffer| accessibility::text_runs(buffer, width, (0.0, 0.0)));
                let anchor = accessibility::cursor_at(&runs, data.anchor);
                let focus = accessibility::cursor_at(&runs, data.focus);
                let (Some(anchor), Some(focus)) = (anchor, focus) else {
                    bail!("no text run for the requested selection: {data:?}");
                };
                editor.set_selection(if anchor == focus {
                    Selection::None
                } else {
                    Selection::Normal(anchor)
                });
                editor.set_cursor(focus);
                self.publish_selection(system);
            }
            (accesskit::Action::SetValue | accesskit::Action::SetTextSelection, data) => {
                bail!("unexpected data of {:?}: {data:?}", request.action);
            }
            (action, _) => bail!("unsupported action of an editable text: {action:?}"),
        }
        self.restart_blink(system);
        Ok(())
    }
}

/// Returns the position of the text in its widget: the top left corner of the area
/// inside the paddings and the border of the widget that receives the event.
fn content_origin<E>(event: &Event<'_, E>) -> Point {
    let geometry = event.geometry();
    geometry.map_or(Point::default(), |geometry| {
        geometry.content_rect().top_left()
    })
}

impl WidgetWithSizeHint for Text {
    fn size_hint(&self, request: &mut SizeHintRequest<'_>) -> anyhow::Result<SizeHint> {
        let cursor_width = if *self.editable.get() {
            CURSOR_WIDTH.ppx()
        } else {
            0.ppx()
        };
        let width = request.width();
        let width = width.map(|width| (width - cursor_width).max(PhysicalPixels::ZERO));
        let style = request.style();
        let font_system = request.system().font_system_mut();
        let size = self.unrestricted_text_size(font_system, style.inherited(), width)?;
        // The cursor at the end of the longest line needs a place too.
        Ok(Size::new(size.x() + cursor_width, size.y()).into())
    }
}

impl WidgetWithLayout for Text {
    /// Asks the widgets that contain an editable text that has the focus to show
    /// its cursor (see `ArrangeContext::scroll_to_rect`), if the cursor is not
    /// where it was when they were asked last or if the user has done something
    /// with the text since then.
    ///
    /// The position of the cursor is the one it has in a text of the size
    /// chosen by the layout. If nothing has happened to the cursor, the part
    /// of the text that is shown stays as the user has chosen it.
    ///
    /// An editable text that doesn't have the focus asks for its cursor to be shown
    /// after its text is replaced by the widget that builds it, which puts
    /// the cursor at the end of the text. Only the closest widget that scrolls
    /// the text is asked (see `ArrangeContext::scroll_to_rect_in_closest`),
    /// e.g. the `TextInput` of the text.
    ///
    /// Nothing is done if the application has no fonts or this is not a persistent widget.
    fn arrange(&self, ctx: &mut ArrangeContext<'_>) -> anyhow::Result<()> {
        if !*self.editable.get() {
            return Ok(());
        }
        let is_replaced_text_unshown = *self.is_replaced_text_unshown.lock();
        if !self.is_focused && !is_replaced_text_unshown {
            return Ok(());
        }
        let Some(editor) = &self.editor else {
            return Ok(());
        };
        // The text is inside the paddings and the border of the widget.
        let content = ctx.content_rect();
        let size = content.size();
        if size.x() <= 0.ppx() || size.y() <= 0.ppx() {
            return Ok(());
        }
        let mut editor = editor.lock();
        let editor = &mut *editor;
        apply_metrics(editor, ctx.style().inherited());
        let font_system = ctx.system().font_system_mut();
        if font_system.db().is_empty() {
            return Ok(());
        }
        shape_for_size(editor, font_system, size);
        let Some((x, y)) = editor.cursor_position() else {
            return Ok(());
        };
        let line_height = editor.with_buffer(|buffer| buffer.metrics().line_height);
        let rect = Rect::from_xywh(
            content.left() + x.ppx(),
            content.top() + y.ppx(),
            CURSOR_WIDTH.ppx(),
            (line_height.ceil() as i32).ppx(),
        );
        *self.is_replaced_text_unshown.lock() = false;
        if !self.is_focused {
            ctx.scroll_to_rect_in_closest(rect);
            return Ok(());
        }
        let mut requested = self.requested_cursor_rect.lock();
        if *requested != Some(rect) {
            ctx.scroll_to_rect(rect);
            *requested = Some(rect);
        }
        Ok(())
    }
}

impl WidgetWithDraw for Text {
    /// Draws the text wrapped at the width of the widget (if it can have more than
    /// one line), with the text color of the style, and its cursor and selection.
    /// The text that doesn't fit into the size of the widget is not drawn.
    ///
    /// The image of the text is stored and drawn again while the text, the size
    /// and the style stay the same.
    ///
    /// Nothing is drawn if the application has no fonts. Returns an error
    /// if this is not a persistent widget.
    fn draw(&self, ctx: &mut DrawContext<'_>) -> anyhow::Result<()> {
        let editor = self
            .editor
            .as_ref()
            .context("Text is not added to a tree")?;
        let mut editor = editor.lock();
        let editor = &mut *editor;
        let mut image = self.image.lock();
        // The text is inside the paddings and the border of the widget.
        let content = ctx.content_rect();
        let size = content.size();
        if size.x() <= 0.ppx() || size.y() <= 0.ppx() {
            return Ok(());
        }
        let style = ctx.style().inherited();
        apply_metrics(editor, style);
        let colors = TextColors::new(style);
        let (font_system, swash_cache) = ctx.system().font_system_and_swash_cache_mut();
        if font_system.db().is_empty() {
            return Ok(());
        }
        set_buffer_size(editor, font_system, size);
        let pixmap_width = size.x().to_i32() as u32;
        let pixmap_height = size.y().to_i32() as u32;
        let is_image_valid = !editor.redraw()
            && image.as_ref().is_some_and(|image| {
                image.colors == colors
                    && image.pixmap.width() == pixmap_width
                    && image.pixmap.height() == pixmap_height
            });
        if !is_image_valid {
            shape(editor, font_system);
            let mut pixmap =
                Pixmap::new(pixmap_width, pixmap_height).context("failed to create pixmap")?;
            let editor_style = colors.editor_style();
            let mut fill_rect =
                |x: i32, y: i32, width: u32, height: u32, color: cosmic_text::Color| {
                    let Some(rect) =
                        tiny_skia::Rect::from_xywh(x as f32, y as f32, width as f32, height as f32)
                    else {
                        return;
                    };
                    let color = Color::from_rgba8(color.r(), color.g(), color.b(), color.a());
                    let paint = Paint {
                        shader: Shader::SolidColor(color),
                        anti_alias: false,
                        ..Paint::default()
                    };
                    pixmap.fill_rect(rect, &paint, Transform::default(), None);
                };
            editor.draw(font_system, swash_cache, &editor_style, &mut fill_rect);
            let underlines =
                editor.with_buffer(|buffer| preedit_underlines(buffer, editor_style.text_color));
            for underline in underlines {
                let PreeditUnderline {
                    x,
                    y,
                    width,
                    height,
                    color,
                } = underline;
                fill_rect(x, y, width, height, color);
            }
            editor.set_redraw(false);
            *image = Some(TextImage { pixmap, colors });
        }
        if let Some(image) = &*image {
            ctx.painter().draw_pixmap(
                content.top_left(),
                image.pixmap.as_ref(),
                Transform::default(),
            );
        }
        if *self.editable.get() && self.is_focused {
            if let Some((x, y)) = editor.cursor_position() {
                // The area is below the line of the cursor: on Windows, the window
                // of the input method covers the specified area.
                let line_height = editor.with_buffer(|buffer| buffer.metrics().line_height);
                let top_left = Point::new(
                    content.left() + x.ppx(),
                    content.top() + (y + line_height.ceil() as i32).ppx(),
                );
                ctx.set_ime_cursor_area(Rect::from_pos_size(top_left, size));
            }
        }
        Ok(())
    }
}
