//! Shows a window using the declarative widgets: a text, an image, a text input
//! and a text area with their labels, a button, and a scroll bar with its value
//! in a window with a background and a border. A click on a label gives the focus
//! to its field.
//! The application quits when the window is closed.

use {
    std::{process, sync::LazyLock},
    tiny_skia::{Color, Paint, Rect, Transform},
    widgem::{
        Pixmap,
        declarative::{
            accessibility::WidgetWithAccessibility,
            app::App,
            build_context::BuildContext,
            build_output::BuildOutput,
            event::Event,
            style::WidgetWithStyle,
            widget::{Build, Widget, WidgetCommon},
            widgets::{
                Button, Image, LabelSlot, Layout, ScrollBar, Text, TextArea, TextInput, Window,
            },
        },
        types::Axis,
    },
};

const CSS: &str = "
    Window { background: #e8f0ff; padding: 12px; gap: 8px }
    .frame { background: #ffffff; border: 2px solid #4060a0; border-radius: 6px; padding: 8px }
    Text { color: #203050 }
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

/// Renders a window until the user requests to close it.
#[derive(Debug, Clone, Default, Widget)]
struct Root {
    closed: bool,
    triggers: usize,
    name: String,
    notes: String,
    scroll_value: i32,
    common: WidgetCommon,
}

impl Root {
    fn close_requested(&mut self, _event: Event<'_, ()>) -> anyhow::Result<()> {
        self.closed = true;
        Ok(())
    }

    fn name_change_requested(&mut self, event: Event<'_, String>) -> anyhow::Result<()> {
        self.name = event.into_data();
        Ok(())
    }

    fn notes_change_requested(&mut self, event: Event<'_, String>) -> anyhow::Result<()> {
        self.notes = event.into_data();
        Ok(())
    }

    fn scroll_value_change_requested(&mut self, event: Event<'_, i32>) -> anyhow::Result<()> {
        self.scroll_value = event.into_data();
        Ok(())
    }
}

impl Build for Root {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let mut layout = Layout::new();
        if !self.closed {
            let frame = Layout::new()
                .with_class("frame")
                .with_child("image", Image::new(IMAGE.clone()).arc())?
                .with_child("text", Text::new("Close the window to quit").arc())?;
            let name = LabelSlot::new("Name:");
            let notes = LabelSlot::new(format!(
                "Notes ({} lines, {} characters):",
                self.notes.lines().count(),
                self.notes.chars().count()
            ));
            let window = Window::new("Declarative window")
                .on_close_requested(ctx, Self::close_requested)
                .with_child("1 frame", frame.arc())?
                .with_child("2 name label", name.label().arc())?
                .with_child(
                    "3 name",
                    TextInput::new()
                        .with_label(name)
                        .with_value(&self.name)
                        .on_value_change_requested(ctx, Self::name_change_requested)
                        .arc(),
                )?
                .with_child("4 notes label", notes.label().arc())?
                .with_child(
                    "5 notes",
                    TextArea::new()
                        .with_label(notes)
                        .with_value(&self.notes)
                        .on_value_change_requested(ctx, Self::notes_change_requested)
                        .arc(),
                )?
                .with_child(
                    "6 greeting",
                    Text::new(if self.name.is_empty() {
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
                .with_child(
                    "8 scroll bar",
                    ScrollBar::new(Axis::X)
                        .with_value_range(0..=1000)?
                        .with_value(self.scroll_value)?
                        .on_value_change_requested(ctx, Self::scroll_value_change_requested)
                        .arc(),
                )?
                .with_child(
                    "9 scroll value",
                    Text::new(format!("Scroll bar value: {}", self.scroll_value)).arc(),
                )?;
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
