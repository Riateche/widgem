//! Shows a window using the declarative widgets. The application quits
//! when the window is closed.

use {
    std::process,
    widgem::declarative::{
        app::App,
        event::Event,
        render_context::RenderContext,
        render_output::RenderOutput,
        widget::{Render, Widget, WidgetCommon},
        widgets::{Layout, Text, Window},
    },
};

/// Renders a window until the user requests to close it.
#[derive(Debug, Clone, Default, Widget)]
struct Root {
    #[hidden]
    closed: bool,
    common: WidgetCommon,
}

impl Root {
    fn close_requested(&mut self, _event: Event<'_, ()>) -> anyhow::Result<()> {
        self.closed = true;
        Ok(())
    }
}

impl Render for Root {
    fn render(&self, ctx: &mut RenderContext<'_>) -> anyhow::Result<RenderOutput> {
        let mut layout = Layout::new();
        if !self.closed {
            let window = Window::new("Declarative window")
                .on_close_requested(ctx, Self::close_requested)
                .with_child("text", Text::new("Close the window to quit").arc())?;
            layout = layout.with_child("window", window.arc())?;
        }
        Ok(layout.arc().into())
    }
}

fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt::init();
    let status = App::run(Root::new())?;
    process::exit(status);
}
