use {
    crate::{
        accessibility::{
            Accessibility, AccessibilityNodes, AccessibilityQuery, ActionRequest,
            WidgetWithAccessibility,
        },
        build_context::BuildContext,
        build_output::BuildOutput,
        event::Event,
        input::{KeyEvents, WidgetWithKeyEvents},
        key::{Key, KeyPath},
        property::{ObservableProperty, Property},
        style::Style,
        widget::{Build, Widget, WidgetCommon},
        widgets::{ScrollArea, Text},
    },
    cosmic_text::Wrap,
    derive_more::Debug,
};

#[cfg(test)]
mod tests;

/// Class of a `TextArea` that is as wide as its text needs.
const GROW_X_CLASS: &str = "grow-x";
/// Class of a `TextArea` that is as high as its text needs.
const GROW_Y_CLASS: &str = "grow-y";

/// A text editor for a text of many lines.
///
/// Builds a `ScrollArea` that contains an editable `Text`
/// that shows the value. The text is wrapped at the width of the scroll area.
/// A text that is higher is scrolled vertically: with the scroll bar,
/// with the mouse wheel and when its cursor has to be shown (see `Text`).
/// With `Wrap::None` (see `with_wrap`), the text is not wrapped,
/// and a text that is wider is scrolled horizontally in the same way.
///
/// The size of the widget doesn't depend on its text, unless `with_grow_to_fit_x`
/// or `with_grow_to_fit_y` is used.
///
/// The widget receives the keyboard focus, and the `Text` is its key event delegate:
/// it handles the keys and the events of the input method.
/// Enter starts a new line. Tab is not consumed, so it moves the focus
/// to the next widget.
///
/// The `Text` also describes the widget to assistive technologies: its node
/// has the bounds of this widget.
///
/// When the user changes the text, the widget changes `value` or, if it's specified,
/// emits `value_change_requested` (see `ObservableProperty`).
#[derive(Debug, Clone, Widget)]
#[derive_extensions(WidgetWithItemStyle, WidgetWithBackground, WidgetWithLayoutStyle)]
pub struct TextArea {
    /// The edited text.
    value: ObservableProperty<String>,
    /// The selected part of the text as its `Text` has reported it last.
    #[debug(skip)]
    selected_text: String,
    /// How the lines that are wider than the widget are wrapped (see `Text::with_wrap`).
    /// Default is `Wrap::WordOrGlyph`.
    #[property(copy, default = Wrap::WordOrGlyph)]
    wrap: Property<Wrap>,
    #[provide_extension]
    #[debug(skip)]
    key_events: KeyEvents,
    #[derive_extension]
    #[debug(skip)]
    style: Style,
    #[provide_extension]
    #[debug(skip)]
    accessibility: Accessibility,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Default for TextArea {
    fn default() -> Self {
        Self::new()
    }
}

impl TextArea {
    /// Sets whether the widget is as wide as its text needs, instead of the width
    /// that the stylesheet gives to text areas. It's not by default.
    ///
    /// The width still follows the layout that the widget is in: in a place
    /// that is narrower, the text is wrapped or scrolled.
    /// The widget has the `grow-x` class while this is on: the theme uses it.
    pub fn with_grow_to_fit_x(mut self, grow: bool) -> Self {
        self.style.set_class(GROW_X_CLASS, grow);
        self
    }

    /// Sets whether the widget is as high as its text needs, instead of the height
    /// that the stylesheet gives to text areas. It's not by default.
    ///
    /// The height still follows the layout that the widget is in: in a place
    /// that is lower, the text is scrolled.
    /// The widget has the `grow-y` class while this is on: the theme uses it.
    pub fn with_grow_to_fit_y(mut self, grow: bool) -> Self {
        self.style.set_class(GROW_Y_CLASS, grow);
        self
    }

    /// Sets both `with_grow_to_fit_x` and `with_grow_to_fit_y`.
    pub fn with_grow_to_fit(self, grow: bool) -> Self {
        self.with_grow_to_fit_x(grow).with_grow_to_fit_y(grow)
    }

    /// Returns the selected part of the text. Returns `None` if nothing is selected.
    pub fn selected_text(&self) -> Option<&str> {
        (!self.selected_text.is_empty()).then_some(self.selected_text.as_str())
    }

    /// Remembers the selected text reported by the `Text`.
    fn selected_text_changed(&mut self, event: Event<'_, String>) -> anyhow::Result<()> {
        self.selected_text = event.into_data();
        Ok(())
    }

    /// Handles the text changed by the user in the `Text`.
    fn text_change_requested(&mut self, event: Event<'_, String>) -> anyhow::Result<()> {
        self.value.set_or_emit(event.into_data());
        Ok(())
    }

    /// Path of the `Text` relative to the widget.
    fn text_path() -> KeyPath {
        // The scroll area has the auto key of a single child.
        KeyPath::root()
            .child(Key::auto(0))
            .child(ScrollArea::content_key())
    }
}

impl WidgetWithKeyEvents for TextArea {
    fn key_event_delegate(&self) -> Option<KeyPath> {
        Some(Self::text_path())
    }
}

impl WidgetWithAccessibility for TextArea {
    /// Returns no nodes: the widget is described by the node of its `Text`.
    fn accessibility_nodes(
        &self,
        _event: Event<'_, AccessibilityQuery>,
    ) -> anyhow::Result<Option<AccessibilityNodes>> {
        Ok(None)
    }

    /// Returns an error: the widget has no nodes.
    fn action_request(&mut self, event: Event<'_, ActionRequest>) -> anyhow::Result<()> {
        anyhow::bail!(
            "unsupported action of a text area: {:?}",
            event.data().action
        )
    }

    fn accessibility_delegate(&self) -> Option<KeyPath> {
        Some(Self::text_path())
    }
}

impl Build for TextArea {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let text = Text::new()
            .with_text(self.value())
            .with_editable(true)
            .with_multiline(true)
            .with_wrap(self.wrap())
            .on_text_change_requested(ctx, Self::text_change_requested)
            .on_selected_text_changed(ctx, Self::selected_text_changed);
        // A text that is wrapped adapts to the width of the scroll area.
        let scroll_area =
            ScrollArea::new(text.arc()).with_allow_expand_x(self.wrap() == Wrap::None);
        Ok(scroll_area.arc().into())
    }
}
