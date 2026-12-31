use {
    widgem::{
        bind::bind_some,
        build_context::BuildContext,
        build_output::BuildOutput,
        event::Event,
        style::WidgetWithLayoutStyle,
        widget::{Build, Widget, WidgetCommon},
        widgets::{Block, Button, Checkbox, Label, TabView, TextInput, Window},
    },
    widgem_tester::{Context, Key},
};

/// Builds a window with tab views, until the user requests to close the window.
#[derive(Debug, Clone, Default, Widget)]
struct RootWidget {
    /// The current tab of the first tab view.
    tab: usize,
    closed: bool,
    common: WidgetCommon,
}

impl RootWidget {
    fn close_requested(&mut self, _event: Event<'_, ()>) -> anyhow::Result<()> {
        self.closed = true;
        Ok(())
    }
}

impl Build for RootWidget {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let mut output = BuildOutput::new();
        if self.closed {
            return Ok(output);
        }
        let general = Block::vertical()
            .with_child(0, Label::new("File Name:").arc())?
            .with_child(1, TextInput::new().arc())?;
        let permissions = Block::vertical()
            .with_child(0, Checkbox::new("Readable").arc())?
            .with_child(1, Checkbox::new("Writable").arc())?
            .with_child(2, Checkbox::new("Executable").arc())?;
        let applications = Block::vertical()
            .with_child(0, Label::new("Open with:").arc())?
            .with_child(1, Button::new("Choose").arc())?;
        let tabs = TabView::new()
            .with_item("General", general.arc())
            .with_item("Permissions", permissions.arc())
            .with_item("Applications", applications.arc())
            .bind_current_tab(ctx, bind_some!(self.tab));
        let disabled = TabView::new()
            .with_item("First", Label::new("Disabled page").arc())
            .with_item("Second", Label::new("Second page").arc())
            .with_enabled(false);
        let window = Window::new(module_path!())
            .with_default_padding()
            .on_close_requested(ctx, Self::close_requested)
            .with_child(0, tabs.arc())?
            .with_child(1, disabled.arc())?;
        output = output.with_child("window", window.arc())?;
        Ok(output)
    }
}

#[widgem_tester::test]
fn main(ctx: &mut Context) -> anyhow::Result<()> {
    ctx.run(RootWidget::default)?;
    let window = ctx.wait_for_window_by_pid()?;
    // The tab bar of the first tab view has the focus.
    window.snapshot("tab views")?;

    // Over the second tab.
    window.mouse_move(137, 24)?;
    ctx.mouse_left_click()?;
    window.snapshot("second tab chosen with click")?;

    ctx.input_key(Key::RightArrow)?;
    window.snapshot("third tab chosen with right arrow")?;
    // There is no tab after the last one.
    ctx.input_key(Key::RightArrow)?;
    ctx.input_key(Key::LeftArrow)?;
    window.snapshot("second tab chosen with left arrow")?;
    ctx.input_key(Key::Home)?;
    window.snapshot("first tab chosen with home key")?;
    ctx.input_key(Key::End)?;
    window.snapshot("third tab chosen with end key")?;

    // The Tab key moves the focus from the tab bar to the page.
    ctx.input_key(Key::Tab)?;
    window.snapshot("focus moved to page")?;
    // The arrow keys don't change the tab while the focus is in the page.
    ctx.input_key(Key::LeftArrow)?;

    // The tab is chosen when the mouse button is pressed, and the tab bar
    // receives the focus.
    window.mouse_move(48, 22)?;
    ctx.mouse_left_press()?;
    window.snapshot("first tab chosen with press")?;
    ctx.mouse_left_release()?;

    window.close()?;
    Ok(())
}
