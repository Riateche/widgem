use {
    crate::common::TestWindow,
    anyhow::{Context as _, ensure},
    widgem::{
        declarative::{
            build_context::BuildContext,
            build_output::BuildOutput,
            event::Event,
            menu::MenuItem,
            style::WidgetWithLayoutStyle,
            widget::{Build, Widget, WidgetCommon},
            widgets::{Button, Menu, MenuAction, Window},
        },
        types::Point,
    },
    widgem_tester::Context,
};

/// A button that shows a menu at the mouse pointer and displays the number
/// of the item that was chosen.
#[derive(Debug, Clone, Default, Widget)]
pub struct MenuButton {
    /// Where the menu is on the desktop while it's shown.
    menu_position: Option<Point>,
    number: Option<u32>,
    common: WidgetCommon,
}

impl MenuButton {
    fn on_triggered(&mut self, mut event: Event<'_, ()>) -> anyhow::Result<()> {
        // This widget has the geometry of the button.
        let bottom_right = match (event.pos_on_desktop(), event.geometry()) {
            (Some(pos), Some(geometry)) => {
                let size = geometry.size();
                Some(pos + Point::new(size.x(), size.y()))
            }
            _ => None,
        };
        let position = event.system().cursor_pos_on_desktop().or(bottom_right);
        self.menu_position = Some(position.context("unknown position of the window")?);
        Ok(())
    }

    fn close_menu(&mut self, _event: Event<'_, ()>) -> anyhow::Result<()> {
        self.menu_position = None;
        Ok(())
    }
}

impl Build for MenuButton {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let text = match self.number {
            Some(number) => format!("#{number}"),
            None => "Open menu".into(),
        };
        let button = Button::new(text).on_triggered(ctx, Self::on_triggered);
        let mut output = BuildOutput::new().with_child(0, button.arc())?;
        if let Some(position) = self.menu_position {
            let action = |text: &str, number: u32| {
                MenuAction::new(text).on_triggered(ctx, move |this: &mut Self, _| {
                    this.number = Some(number);
                    Ok(())
                })
            };
            let menu = Menu::new(position)
                .with_item(1, action("Item 1", 1).arc())?
                .with_item(2, action("Item 2", 2).arc())?
                .with_item(3, action("Long item 3", 3).arc())?
                .on_close_requested(ctx, Self::close_menu);
            output = output.with_child(1, menu.arc())?;
        }
        Ok(output)
    }
}

#[widgem_tester::test]
fn main(ctx: &mut Context) -> anyhow::Result<()> {
    ctx.run(|| {
        TestWindow::new(|| {
            Window::new(module_path!())
                .with_default_padding()
                .with_child(0, MenuButton::new().arc())
        })
    })?;
    let main_window = ctx.wait_for_window_by_pid()?;
    main_window.snapshot("main window")?;
    main_window.mouse_move(50, 30)?;
    ctx.mouse_left_click()?;

    // Mouse events for a new window don't arrive until the mouse is moved.
    #[cfg(target_os = "macos")]
    {
        main_window.mouse_move(51, 31)?;
        main_window.mouse_move(50, 30)?;
    }

    let windows = ctx.wait_for_windows_by_pid(2)?;
    ensure!(
        windows.iter().any(|w| w.id().ok() == main_window.id().ok()),
        "no main window"
    );
    let menu_window = windows
        .into_iter()
        .find(|w| w.id().ok() != main_window.id().ok())
        .context("no non-main window")?;
    main_window.snapshot("main window after opening menu")?;
    menu_window.snapshot("menu")?;
    menu_window.mouse_move(60, 50)?;
    menu_window.snapshot("select second item")?;
    main_window.mouse_move(1, 1)?;
    ctx.mouse_left_click()?;
    let window2 = ctx.wait_for_window_by_pid()?;
    ensure!(window2.id()? == main_window.id()?, "no main window");
    main_window.snapshot("main window after closing menu")?;

    main_window.close()?;
    Ok(())
}
