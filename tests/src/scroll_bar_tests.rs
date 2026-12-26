use {
    std::ops::RangeInclusive,
    widgem::{
        declarative::{
            bind::bind,
            build_context::BuildContext,
            build_output::BuildOutput,
            event::Event,
            input::WidgetWithKeyEvents,
            style::{WidgetWithLayoutStyle, WidgetWithStyle},
            widget::{Build, Widget, WidgetCommon},
            widgets::{Block, Label, ScrollBar, Window},
        },
        shortcut::KeyCombinations,
        types::Axis,
    },
    widgem_tester::{Context, Key},
};

/// Builds a window with a scroll bar and its value, until the user requests
/// to close the window. Shortcuts of the window change the settings.
#[derive(Debug, Clone, Widget)]
#[skip(new)]
pub struct RootWidget {
    range: RangeInclusive<i32>,
    axis: Axis,
    focusable: bool,
    value: i32,
    placeholder_visible: bool,
    closed: bool,
    common: WidgetCommon,
}

impl RootWidget {
    pub fn new() -> Self {
        Self {
            range: 0..=100,
            axis: Axis::X,
            focusable: false,
            value: 0,
            placeholder_visible: false,
            closed: false,
            common: WidgetCommon::default(),
        }
    }

    fn close_requested(&mut self, _event: Event<'_, ()>) -> anyhow::Result<()> {
        self.closed = true;
        Ok(())
    }

    fn toggle_axis(&mut self, _event: Event<'_, ()>) -> anyhow::Result<()> {
        self.axis = match self.axis {
            Axis::X => Axis::Y,
            Axis::Y => Axis::X,
        };
        Ok(())
    }

    fn increase_range(&mut self, _event: Event<'_, ()>) -> anyhow::Result<()> {
        self.range = 0..=10000;
        Ok(())
    }

    fn toggle_focusable(&mut self, _event: Event<'_, ()>) -> anyhow::Result<()> {
        self.focusable = !self.focusable;
        Ok(())
    }

    fn toggle_placeholder(&mut self, _event: Event<'_, ()>) -> anyhow::Result<()> {
        self.placeholder_visible = !self.placeholder_visible;
        Ok(())
    }
}

impl Build for RootWidget {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let mut output = BuildOutput::new();
        if self.closed {
            return Ok(output);
        }
        let scroll_bar = ScrollBar::new(self.axis, self.range.clone())?
            .with_focusable(self.focusable)
            .bind_value(ctx, bind!(self.value))?;
        let column = Block::vertical()
            .with_child(0, scroll_bar.arc())?
            .with_child(1, Label::new(self.value.to_string()).arc())?;
        let placeholder = Label::new("placeholder").with_visible(self.placeholder_visible);
        let row = Block::horizontal()
            .with_child(0, placeholder.arc())?
            .with_child(1, column.arc())?;

        let shortcut = KeyCombinations::from_str_portable;
        let window = Window::new(module_path!())
            .with_default_padding()
            .on_close_requested(ctx, Self::close_requested)
            .on_shortcut(ctx, shortcut("R")?, Self::toggle_axis)
            .on_shortcut(ctx, shortcut("1; numpad1")?, Self::increase_range)
            .on_shortcut(ctx, shortcut("f")?, Self::toggle_focusable)
            .on_shortcut(ctx, shortcut("t")?, Self::toggle_placeholder)
            .with_child(0, row.arc())?;
        output = output.with_child("window", window.arc())?;
        Ok(output)
    }
}

#[widgem_tester::test]
pub fn main(ctx: &mut Context) -> anyhow::Result<()> {
    ctx.run(RootWidget::new)?;
    let window = ctx.wait_for_window_by_pid()?;
    window.mouse_move(0, 0)?;
    window.snapshot("scroll bar and label")?;
    window.resize(160, 66)?;
    window.snapshot("resized")?;

    window.close()?;
    Ok(())
}

#[widgem_tester::test]
pub fn keyboard(ctx: &mut Context) -> anyhow::Result<()> {
    ctx.run(RootWidget::new)?;
    let window = ctx.wait_for_window_by_pid()?;
    window.resize(160, 66)?;
    window.snapshot("scroll bar")?;
    ctx.input_key(Key::Unicode('f'))?;
    window.snapshot("focused")?;
    ctx.input_key(Key::Unicode('1'))?;
    window.snapshot("increased range")?;

    ctx.input_key(Key::DownArrow)?;
    window.snapshot("step down")?;
    ctx.input_key(Key::DownArrow)?;
    window.snapshot("step down")?;

    ctx.input_key(Key::PageDown)?;
    window.snapshot("page down")?;
    ctx.input_key(Key::PageDown)?;
    window.snapshot("page down")?;

    ctx.input_key(Key::UpArrow)?;
    window.snapshot("step up")?;
    ctx.input_key(Key::UpArrow)?;
    window.snapshot("step up")?;

    ctx.input_key(Key::PageUp)?;
    window.snapshot("page up")?;
    ctx.input_key(Key::PageUp)?;
    window.snapshot("page up")?;

    ctx.input_key(Key::End)?;
    window.snapshot("end")?;
    ctx.input_key(Key::Home)?;
    window.snapshot("home")?;

    window.close()?;
    Ok(())
}

#[widgem_tester::test]
pub fn mouse_scroll(ctx: &mut Context) -> anyhow::Result<()> {
    ctx.run(RootWidget::new)?;
    let window = ctx.wait_for_window_by_pid()?;
    window.resize(160, 66)?;
    window.snapshot("scroll bar")?;

    window.mouse_move(100, 20)?;
    window.snapshot("highlighted pager")?;

    //println!("scroll down 1");
    ctx.mouse_scroll_down()?;
    window.snapshot("scrolled down")?;

    //println!("scroll down 2");
    ctx.mouse_scroll_down()?;
    window.snapshot("scrolled down")?;

    //println!("scroll up 3");
    ctx.mouse_scroll_up()?;
    window.snapshot("scrolled up")?;

    //println!("scroll up 4");
    ctx.mouse_scroll_up()?;
    window.snapshot("scrolled up")?;

    //println!("scroll right 5");
    ctx.mouse_scroll_right()?;
    window.snapshot("scrolled down")?;

    //println!("scroll right 6");
    ctx.mouse_scroll_right()?;
    window.snapshot("scrolled down")?;

    //println!("scroll left 7");
    ctx.mouse_scroll_left()?;
    window.snapshot("scrolled up")?;

    //println!("scroll left 8");
    ctx.mouse_scroll_left()?;
    window.snapshot("scrolled up")?;

    window.close()?;
    Ok(())
}

#[widgem_tester::test]
pub fn pager(ctx: &mut Context) -> anyhow::Result<()> {
    ctx.run(RootWidget::new)?;
    let window = ctx.wait_for_window_by_pid()?;
    window.resize(160, 66)?;
    window.snapshot("scroll bar")?;

    window.mouse_move(100, 20)?;
    window.snapshot("highlighted pager")?;
    ctx.mouse_left_click()?;
    window.snapshot("page right")?;
    window.mouse_move(0, 0)?;
    window.snapshot("no highlight")?;

    window.mouse_move(43, 20)?;
    window.snapshot("highlighted pager")?;
    ctx.mouse_left_click()?;
    window.snapshot("page left")?;
    window.mouse_move(0, 0)?;
    window.snapshot("no highlight")?;

    ctx.input_key(Key::Unicode('1'))?;
    window.snapshot("increase range")?;
    window.mouse_move(100, 20)?;
    window.snapshot("highlighted pager")?;

    ctx.mouse_left_press()?;
    window.snapshot("page right")?;
    ctx.mouse_left_release()?;
    ctx.set_changing_expected(false);
    window.snapshot("released pager - no auto repeat")?;
    ctx.set_changing_expected(true);

    ctx.mouse_left_press()?;
    window.snapshot("page right")?;
    window.snapshot("page right - first auto repeat")?;
    window.snapshot("page right - second auto repeat")?;
    ctx.mouse_left_release()?;
    ctx.set_changing_expected(false);
    window.snapshot("released pager - no more auto repeats")?;
    ctx.set_changing_expected(true);

    window.close()?;
    Ok(())
}

#[widgem_tester::test]
pub fn resize(ctx: &mut Context) -> anyhow::Result<()> {
    ctx.run(RootWidget::new)?;
    let window = ctx.wait_for_window_by_pid()?;
    ctx.input_key(Key::Unicode('t'))?;
    window.resize(234, 66)?;
    window.snapshot("scroll bar")?;

    window.resize(1, 1)?;
    window.snapshot("min size")?;

    window.resize(274, 66)?;
    window.snapshot("resized")?;

    window.resize(374, 66)?;
    window.snapshot("resized")?;

    window.resize(374, 200)?;
    window.snapshot("no change - fixed y size")?;

    window.resize(374, 5)?;
    window.snapshot("min y size")?;

    ctx.input_key(Key::Unicode('r'))?;
    window.snapshot("changed to vertical scroll bar")?;

    window.resize(1, 1)?;
    window.snapshot("min size")?;

    window.resize(274, 200)?;
    window.snapshot("resized")?;

    window.resize(274, 300)?;
    window.snapshot("resized")?;

    window.resize(1, 300)?;
    window.snapshot("min x size")?;

    window.close()?;
    Ok(())
}

#[widgem_tester::test]
pub fn right_arrow(ctx: &mut Context) -> anyhow::Result<()> {
    ctx.run(RootWidget::new)?;
    let window = ctx.wait_for_window_by_pid()?;
    window.resize(160, 66)?;
    window.snapshot("scroll bar")?;
    window.mouse_move(142, 22)?;
    window.snapshot("highlighted right arrow")?;
    ctx.mouse_left_press()?;
    window.snapshot("pressed right arrow - step right by 5")?;
    ctx.mouse_left_release()?;
    window.snapshot("released right arrow - no auto repeat")?;

    ctx.mouse_left_press()?;
    window.snapshot("pressed right arrow - step right by 5")?;
    window.snapshot("first auto repeat")?;
    window.snapshot("second auto repeat")?;
    window.snapshot("third auto repeat")?;
    ctx.mouse_left_release()?;
    window.snapshot("released right arrow - no more auto repeats")?;

    window.close()?;
    Ok(())
}

#[widgem_tester::test]
pub fn slider_extremes(ctx: &mut Context) -> anyhow::Result<()> {
    ctx.run(RootWidget::new)?;
    let window = ctx.wait_for_window_by_pid()?;
    window.resize(160, 66)?;
    window.snapshot("scroll bar")?;

    window.mouse_move(60, 20)?;
    window.snapshot("highlighted slider")?;
    ctx.mouse_left_press()?;
    window.snapshot("grabbed slider")?;
    window.mouse_move(300, 24)?;
    window.snapshot("dragged all the way right")?;
    ctx.mouse_left_release()?;
    window.snapshot("released slider - no highlight")?;

    window.mouse_move(90, 24)?;
    ctx.mouse_left_press()?;
    window.snapshot("grabbed slider")?;
    window.mouse_move(0, 20)?;
    window.snapshot("dragged all the way left")?;
    window.mouse_move(20, 20)?;
    ctx.set_changing_expected(false);
    window.snapshot("still all the way left")?;
    ctx.set_changing_expected(true);
    window.mouse_move(58, 20)?;
    window.snapshot("no longer all the way left")?;
    ctx.mouse_left_release()?;
    window.snapshot("released slider")?;

    window.close()?;
    Ok(())
}

#[widgem_tester::test]
pub fn slider(ctx: &mut Context) -> anyhow::Result<()> {
    ctx.run(RootWidget::new)?;
    let window = ctx.wait_for_window_by_pid()?;
    window.resize(160, 66)?;
    window.snapshot("scroll bar")?;

    window.mouse_move(40, 20)?;
    window.snapshot("highlighted slider")?;
    ctx.mouse_left_press()?;
    window.snapshot("grabbed slider")?;
    window.mouse_move(50, 20)?;
    window.snapshot("moved slider by 10 px")?;
    ctx.mouse_left_release()?;
    window.snapshot("released slider")?;
    window.mouse_move(15, 15)?;
    window.snapshot("highlighted left arrow")?;
    ctx.mouse_left_click()?;
    window.snapshot("step left by 5")?;

    window.mouse_move(60, 18)?;
    window.snapshot("highlighted slider")?;
    ctx.mouse_left_press()?;
    window.snapshot("grabbed slider")?;
    window.mouse_move(60, 88)?;
    window.snapshot("dragged down and outside - no effect")?;
    window.mouse_move(50, 88)?;
    window.snapshot("dragged left")?;
    ctx.mouse_left_release()?;
    window.snapshot("released slider - no highlight")?;

    window.close()?;
    Ok(())
}
