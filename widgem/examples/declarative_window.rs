//! Shows a window using the declarative widgets: a text, an image, a text input
//! and a text area with their labels, a button, a button that opens a menu below itself,
//! a scroll bar with its value, a tab view and a list with multiple selection
//! in a window with a background and a border.
//! A click on a label gives the focus
//! to its field. The content is in a scroll area, so it can be scrolled
//! when the window is smaller than the content.
//! The application quits when the window is closed.

use {
    std::{process, sync::LazyLock},
    tiny_skia::{Color, Paint, Rect, Transform},
    widgem::{
        Pixmap,
        accessibility::WidgetWithAccessibility,
        app::App,
        bind::{bind, bind_some},
        build_context::BuildContext,
        build_output::BuildOutput,
        event::Event,
        menu::MenuItem,
        style::{WidgetWithItemStyle, WidgetWithStyle, values::SizePolicy},
        types::{Axis, Point, PpxSuffix},
        widget::{Build, Widget, WidgetCommon},
        widgets::{
            Block, Button, Checkbox, Dropdown, Image, Label, ListView, Menu, MenuAction,
            RadioButton, RadioGroup, ScrollArea, ScrollBar, TabView, Text, TextArea, TextInput,
            Window,
        },
    },
};

const CSS: &str = "
    Window { background: #e8f0ff; padding: 12px }
    ScrollArea { size-policy-x: expanding; size-policy-y: expanding }
    .content { gap: 8px }
    .frame { background: #ffffff; border: 2px solid #4060a0; border-radius: 6px; padding: 8px }
    .content > Text, .frame > Text { color: #203050 }
    Window.menu { background: #ffffff }
";

/// A checkered image.
static IMAGE: LazyLock<Pixmap> = LazyLock::new(|| {
    const CELL: u32 = 8;
    const CELLS: u32 = 6;
    let mut pixmap =
        tiny_skia::Pixmap::new(CELL * CELLS, CELL * CELLS).expect("the size is not zero");
    pixmap.fill(Color::from_rgba8(64, 96, 160, 255));
    let mut paint = Paint::default();
    paint.set_color_rgba8(255, 200, 64, 255);
    for row in 0..CELLS {
        for column in (row % 2..CELLS).step_by(2) {
            let rect = Rect::from_xywh(
                (column * CELL) as f32,
                (row * CELL) as f32,
                CELL as f32,
                CELL as f32,
            );
            if let Some(rect) = rect {
                pixmap.fill_rect(rect, &paint, Transform::identity(), None);
            }
        }
    }
    pixmap.into()
});

/// A button that shows a menu below itself and remembers the item that was chosen.
#[derive(Debug, Clone, Default, Widget)]
struct MenuButton {
    /// Where the menu is on the desktop while it's shown.
    menu_position: Option<Point>,
    choice: Option<&'static str>,
    common: WidgetCommon,
}

impl MenuButton {
    /// Shows the menu below this widget.
    fn open(&mut self, mut event: Event<'_, ()>) -> anyhow::Result<()> {
        let height = event.geometry().map(|geometry| geometry.size().y());
        let below = match (event.pos_on_desktop(), height) {
            (Some(pos), Some(height)) => Some(pos + Point::new(0.ppx(), height)),
            _ => None,
        };
        // The OS may not tell where the window is.
        let position = below.or_else(|| event.system().cursor_pos_on_desktop());
        self.menu_position = Some(position.unwrap_or_default());
        Ok(())
    }

    fn close(&mut self, _event: Event<'_, ()>) -> anyhow::Result<()> {
        self.menu_position = None;
        Ok(())
    }
}

impl Build for MenuButton {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let text = match self.choice {
            Some(choice) => format!("Menu (chosen: {choice})"),
            None => "Menu".into(),
        };
        let button = Button::new(text).on_triggered(ctx, Self::open);
        let mut output = BuildOutput::new().with_child("button", button.arc())?;
        if let Some(position) = self.menu_position {
            let action = |text: &'static str| {
                MenuAction::new(text).on_triggered(ctx, move |this: &mut Self, _| {
                    this.choice = Some(text);
                    Ok(())
                })
            };
            let menu = Menu::new(position)
                .with_item(1, action("Open").arc())?
                .with_item(2, action("Save").arc())?
                .with_item(3, action("Export").with_enabled(false).arc())?
                .with_item(4, action("Print").arc())?
                .on_close_requested(ctx, Self::close);
            output = output.with_child("menu", menu.arc())?;
        }
        Ok(output)
    }
}

/// Renders a window until the user requests to close it.
#[derive(Debug, Clone, Default, Widget)]
struct Root {
    closed: bool,
    triggers: usize,
    name: String,
    notes: String,
    is_checked: bool,
    color: u32,
    scroll_value: i32,
    /// The current tab of the tab view.
    tab: usize,
    /// The selected items of the list.
    toppings: Vec<&'static str>,
    common: WidgetCommon,
}

impl Root {
    fn close_requested(&mut self, _event: Event<'_, ()>) -> anyhow::Result<()> {
        self.closed = true;
        Ok(())
    }
}

impl Build for Root {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let mut layout = Block::new();
        if !self.closed {
            let frame = Block::vertical()
                .with_class("frame")
                .with_child("image", Image::new(IMAGE.clone()).arc())?
                .with_child(
                    "text",
                    Text::new().with_text("Close the window to quit").arc(),
                )?;
            let name_label = ctx.new_ref();
            let color_group = RadioGroup::new(ctx, bind!(self.color)).with_ref(ctx.new_ref());
            let notes_label = ctx.new_ref();
            let notes_text = format!(
                "Notes ({} lines, {} characters):",
                self.notes.lines().count(),
                self.notes.chars().count()
            );
            let content = Block::vertical()
                .with_class("content")
                .with_child("1 frame", frame.arc())?
                .with_child(
                    "2 name label",
                    Label::new("Name:").with_ref(name_label).arc(),
                )?
                .with_child(
                    "3 name",
                    TextInput::new()
                        .with_labelled_by(name_label)
                        .bind_value(ctx, bind!(self.name))
                        .arc(),
                )?
                .with_child(
                    "4 notes label",
                    Label::new(notes_text).with_ref(notes_label).arc(),
                )?
                .with_child(
                    "5 notes",
                    TextArea::new()
                        .with_labelled_by(notes_label)
                        .bind_value(ctx, bind!(self.notes))
                        .arc(),
                )?
                .with_child(
                    "6 greeting",
                    Text::new()
                        .with_text(if self.name.is_empty() {
                            "Type a name, press Tab to move between the fields".into()
                        } else {
                            format!("Hello, {}!", self.name)
                        })
                        .arc(),
                )?
                .with_child(
                    "7 button",
                    Button::new(if self.triggers > 0 {
                        format!("Button clicked {} times!", self.triggers)
                    } else {
                        "Button".into()
                    })
                    .on_triggered(ctx, |this: &mut Self, _| {
                        this.triggers += 1;
                        Ok(())
                    })
                    .arc(),
                )?
                .with_child("7b menu", MenuButton::new().arc())?
                .with_child(
                    "7c checkbox",
                    Checkbox::new(if self.is_checked {
                        "Checkbox is checked"
                    } else {
                        "Checkbox"
                    })
                    .bind_checked(ctx, bind!(self.is_checked))
                    .arc(),
                )?
                .with_child(
                    "7d red",
                    RadioButton::new(&color_group, 0xFF0000, "Red").arc(),
                )?
                .with_child(
                    "7e green",
                    RadioButton::new(&color_group, 0x00FF00, "Green").arc(),
                )?
                .with_child(
                    "7f blue",
                    RadioButton::new(&color_group, 0x0000FF, "Blue").arc(),
                )?
                .with_child("7g color", color_group.arc())?
                .with_child(
                    "7h color dropdown",
                    Dropdown::new(ctx, bind!(self.color))
                        .with_item(0xFF0000, "Red")
                        .with_items([(0x00FF00, "Green"), (0x0000FF, "Blue")])
                        .with_size_policy_x(SizePolicy::Fixed)
                        .arc(),
                )?
                .with_child(
                    "8 scroll bar",
                    ScrollBar::new(Axis::X, 0..=1000)?
                        .bind_value(ctx, bind!(self.scroll_value))?
                        .arc(),
                )?
                .with_child(
                    "9 scroll value",
                    Text::new()
                        .with_text(format!("Scroll bar value: {}", self.scroll_value))
                        .arc(),
                )?
                .with_child(
                    "9b tabs",
                    TabView::new()
                        .with_item(
                            "Summary",
                            Text::new()
                                .with_text(format!(
                                    "Name: {}\nColor: #{:06X}",
                                    self.name, self.color
                                ))
                                .arc(),
                        )
                        .with_item(
                            "Counters",
                            Text::new()
                                .with_text(format!(
                                    "The button was clicked {} times",
                                    self.triggers
                                ))
                                .arc(),
                        )
                        .with_item(
                            "Help",
                            Text::new()
                                .with_text("Click a tab or use the arrow keys to switch tabs")
                                .arc(),
                        )
                        .bind_current_tab(ctx, bind_some!(self.tab))
                        .arc(),
                )?
                .with_child(
                    "9c list",
                    ListView::new()
                        .with_items(
                            ["Cheese", "Ham", "Mushrooms", "Olives", "Onion", "Tomato"]
                                .map(|topping| (topping, topping)),
                        )
                        .with_multi_selection(true)
                        .bind_selection(ctx, bind!(self.toppings))
                        .arc(),
                )?
                .with_child(
                    "9d toppings",
                    Text::new()
                        .with_text(format!("Toppings: {}", self.toppings.join(", ")))
                        .arc(),
                )?;
            let window = Window::new("Declarative window")
                .on_close_requested(ctx, Self::close_requested)
                .with_child("content", ScrollArea::new(content.arc()).arc())?;
            layout = layout.with_child("window", window.arc())?;
        }
        Ok(layout.arc().into())
    }
}

fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt::init();
    let status = App::builder(Root::new()).with_css(CSS)?.run()?;
    process::exit(status);
}
