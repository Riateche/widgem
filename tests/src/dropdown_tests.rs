use {
    anyhow::{Context as _, ensure},
    widgem::{
        bind::bind,
        build_context::BuildContext,
        build_output::BuildOutput,
        event::Event,
        style::WidgetWithLayoutStyle,
        widget::{Build, Widget, WidgetCommon},
        widgets::{Button, Dropdown, DropdownItem, Window},
    },
    widgem_tester::{Context, Key, Window as TesterWindow},
};

/// Builds a window with dropdowns, until the user requests to close the window.
#[derive(Debug, Clone, Widget)]
#[skip(new)]
struct RootWidget {
    choice: u32,
    /// The value of the disabled dropdown.
    disabled_choice: u32,
    closed: bool,
    common: WidgetCommon,
}

impl RootWidget {
    fn new() -> Self {
        Self {
            choice: 2,
            disabled_choice: 1,
            closed: false,
            common: WidgetCommon::default(),
        }
    }

    fn close_requested(&mut self, _event: Event<'_, ()>) -> anyhow::Result<()> {
        self.closed = true;
        Ok(())
    }
}

const ITEMS: [(u32, &str); 4] = [
    (1, "First option"),
    (2, "Second option"),
    (3, "Third option"),
    (4, "Last"),
];

fn items() -> impl Iterator<Item = DropdownItem<u32>> {
    ITEMS
        .into_iter()
        .map(|(value, text)| DropdownItem::new(value, text))
}

impl Build for RootWidget {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let mut output = BuildOutput::new();
        if self.closed {
            return Ok(output);
        }
        let dropdown = Dropdown::new(ctx, bind!(self.choice)).with_items(items())?;
        let disabled = Dropdown::new(ctx, bind!(self.disabled_choice))
            .with_items(items())?
            .with_enabled(false);
        let window = Window::new(module_path!())
            .with_default_padding()
            .on_close_requested(ctx, Self::close_requested)
            .with_child(dropdown.arc())?
            .with_child(disabled.arc())?
            .with_child(Button::new("Another widget").arc())?;
        output = output.with_child(window.arc())?;
        Ok(output)
    }
}

/// Waits for the window of the popup to appear next to the main window.
fn wait_for_popup(ctx: &Context, main_window: &TesterWindow) -> anyhow::Result<TesterWindow> {
    let windows = ctx.wait_for_windows_by_pid(2)?;
    windows
        .into_iter()
        .find(|window| window.id().ok() != main_window.id().ok())
        .context("no window of the popup")
}

/// Waits for the popup to disappear.
fn wait_for_popup_closed(ctx: &Context, main_window: &TesterWindow) -> anyhow::Result<()> {
    let window = ctx.wait_for_window_by_pid()?;
    ensure!(window.id()? == main_window.id()?, "no main window");
    Ok(())
}

#[widgem_tester::test]
fn main(ctx: &mut Context) -> anyhow::Result<()> {
    ctx.run(RootWidget::new)?;
    let window = ctx.wait_for_window_by_pid()?;
    window.snapshot("dropdowns")?;

    // Over the first dropdown.
    window.mouse_move(40, 22)?;
    window.snapshot("pointer over dropdown")?;
    ctx.mouse_left_click()?;
    let popup = wait_for_popup(ctx, &window)?;
    // Mouse events for a new window don't arrive until the mouse is moved.
    #[cfg(target_os = "macos")]
    {
        window.mouse_move(41, 23)?;
        window.mouse_move(40, 22)?;
    }
    window.snapshot("main window while popup is open")?;
    popup.snapshot("popup with second item current")?;

    // Over the third item.
    popup.mouse_move(40, 58)?;
    popup.snapshot("pointer over third item")?;
    ctx.mouse_left_click()?;
    wait_for_popup_closed(ctx, &window)?;
    window.snapshot("third item chosen with click")?;

    // The keys change the value while the popup is closed. On macOS the Down key
    // opens the popup instead, so the End key is used there.
    let next_item_key = if cfg!(target_os = "macos") {
        Key::End
    } else {
        Key::DownArrow
    };
    ctx.input_key(next_item_key)?;
    window.snapshot("last item chosen with key")?;
    ctx.input_text("f")?;
    window.snapshot("first item chosen by typing")?;

    // The keys of the popup. The pointer is moved out of the place of the popup:
    // otherwise the item under it would become current, except on macOS,
    // where a new window doesn't receive mouse events until the mouse is moved.
    window.mouse_move(40, 200)?;
    ctx.input_key(Key::Space)?;
    let popup = wait_for_popup(ctx, &window)?;
    popup.snapshot("popup opened with space")?;
    ctx.input_key(Key::DownArrow)?;
    popup.snapshot("second item current after down key")?;
    ctx.input_text("l")?;
    popup.snapshot("last item current after typing")?;
    ctx.input_key(Key::Escape)?;
    // Nothing is chosen.
    wait_for_popup_closed(ctx, &window)?;

    // Press, move to an item and release. The pointer is moved to another point
    // of the dropdown than before: on X11, a movement to the last point
    // that was reported for the window is not reported.
    window.mouse_move(50, 26)?;
    ctx.mouse_left_press()?;
    let popup = wait_for_popup(ctx, &window)?;
    popup.mouse_move(40, 58)?;
    popup.snapshot("pointer dragged to third item")?;
    ctx.mouse_left_release()?;
    wait_for_popup_closed(ctx, &window)?;
    window.snapshot("third item chosen by dragging")?;

    // The focus leaves the dropdown.
    window.mouse_move(40, 200)?;
    ctx.input_key(Key::Tab)?;
    window.snapshot("dropdown without focus")?;

    window.close()?;
    Ok(())
}
