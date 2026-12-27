//! Widgets shared by the tests.

use widgem::{
    build_context::BuildContext,
    build_output::BuildOutput,
    event::Event,
    widget::{Build, Widget, WidgetCommon},
    widgets::Window,
};

/// Root widget of a test with a single window that doesn't change:
/// builds the window until the user requests to close it.
/// The application quits then.
#[derive(Debug, Clone, Widget)]
#[skip(new)]
pub(crate) struct TestWindow {
    build_window: fn() -> anyhow::Result<Window>,
    closed: bool,
    common: WidgetCommon,
}

impl TestWindow {
    /// `build_window` creates the window with its content.
    pub(crate) fn new(build_window: fn() -> anyhow::Result<Window>) -> Self {
        Self {
            build_window,
            closed: false,
            common: WidgetCommon::default(),
        }
    }

    fn close_requested(&mut self, _event: Event<'_, ()>) -> anyhow::Result<()> {
        self.closed = true;
        Ok(())
    }
}

impl Build for TestWindow {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let mut output = BuildOutput::new();
        if !self.closed {
            let window = (self.build_window)()?.on_close_requested(ctx, Self::close_requested);
            output = output.with_child("window", window.arc())?;
        }
        Ok(output)
    }
}
