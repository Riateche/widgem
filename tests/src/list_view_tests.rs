use {
    crate::common::TestWindow,
    widgem::{
        bind::bind,
        build_context::BuildContext,
        build_output::BuildOutput,
        event::Event,
        style::{WidgetWithItemStyle, WidgetWithLayoutStyle},
        types::LpxSuffix,
        widget::{Build, Widget, WidgetCommon},
        widgets::{Block, Button, ListItem, ListView, Window},
    },
    widgem_tester::{Context, Key},
};

const FRUITS: [&str; 5] = ["Apple", "Banana", "Cherry", "Grape", "Orange"];

const CITIES: [&str; 16] = [
    "Amsterdam",
    "Athens",
    "Berlin",
    "Brussels",
    "Copenhagen",
    "Dublin",
    "Helsinki",
    "Lisbon",
    "Madrid",
    "Oslo",
    "Paris",
    "Prague",
    "Rome",
    "Stockholm",
    "Vienna",
    "Warsaw",
];

/// Returns an item for each of the texts. The value of an item is its index.
fn items<const N: usize>(texts: [&'static str; N]) -> impl Iterator<Item = ListItem<usize>> {
    texts
        .into_iter()
        .enumerate()
        .map(|(index, text)| ListItem::new(index, text))
}

/// Builds a window with list views, until the user requests to close the window.
#[derive(Debug, Clone, Default, Widget)]
struct RootWidget {
    /// The selected cities of the second list.
    cities: Vec<usize>,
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
        let fruits = ListView::new().with_items(items(FRUITS))?;
        let cities = ListView::new()
            .with_items(items(CITIES))?
            .with_multi_selection(true)
            // The list shows only a part of its items. The width leaves space
            // for the vertical scroll bar.
            .with_width(130.lpx())
            .with_height(190.lpx())
            .bind_selection(ctx, bind!(self.cities));
        let disabled = ListView::new()
            .with_items(items(FRUITS))?
            .with_current_item(1)
            .with_selection(vec![1])
            .with_enabled(false);
        let lists =
            Block::horizontal().with_children([fruits.arc(), cities.arc(), disabled.arc()])?;
        let selected = format!("Selected cities: {}", self.cities.len());
        let window = Window::new(module_path!())
            .with_default_padding()
            .on_close_requested(ctx, Self::close_requested)
            .with_child(lists.arc())?
            .with_child(Button::new(selected).arc())?;
        output = output.with_child(window.arc())?;
        Ok(output)
    }
}

#[widgem_tester::test]
fn main(ctx: &mut Context) -> anyhow::Result<()> {
    let ctrl = if cfg!(target_os = "macos") {
        Key::Meta
    } else {
        Key::Control
    };
    ctx.run(RootWidget::default)?;
    let window = ctx.wait_for_window_by_pid()?;
    // The first list has the focus, but no item is current.
    window.snapshot("list views")?;

    // Over the third item of the first list.
    window.mouse_move(40, 53)?;
    ctx.mouse_left_click()?;
    window.snapshot("item selected with click")?;
    ctx.input_key(Key::DownArrow)?;
    window.snapshot("next item selected with down arrow")?;

    // The Tab key makes the first item of the second list current.
    ctx.input_key(Key::Tab)?;
    window.snapshot("focus moved to list with multi selection")?;
    ctx.input_key(Key::DownArrow)?;
    ctx.input_key_combination(&[Key::Shift, Key::DownArrow])?;
    ctx.input_key_combination(&[Key::Shift, Key::DownArrow])?;
    window.snapshot("range selected with shift and down arrow")?;
    // The current item moves without the selection, then it's added to the selection.
    ctx.input_key_combination(&[ctrl, Key::DownArrow])?;
    ctx.input_key_combination(&[ctrl, Key::DownArrow])?;
    window.snapshot("current item moved with ctrl and down arrow")?;
    // Cmd+Space is taken by the OS on macOS. The Space key alone also adds
    // the current item to the selection.
    if cfg!(target_os = "macos") {
        ctx.input_key(Key::Space)?;
    } else {
        ctx.input_key_combination(&[ctrl, Key::Space])?;
    }
    window.snapshot("current item added to selection")?;
    ctx.input_key(Key::End)?;
    window.snapshot("scrolled to last item with end key")?;

    // Over an item of the second list, then two items below it.
    window.mouse_move(120, 70)?;
    ctx.mouse_left_press()?;
    window.mouse_move(121, 104)?;
    window.snapshot("range selected by dragging")?;
    ctx.mouse_left_release()?;

    // The selection stays when the list loses the focus.
    ctx.input_key(Key::Tab)?;
    window.snapshot("focus moved to button")?;

    window.close()?;
    Ok(())
}

/// Returns the items of a list of fruits. "Banana" and "Grape" are disabled.
fn items_with_disabled() -> impl Iterator<Item = ListItem<usize>> {
    items(["Apple", "Banana", "Cherry", "Grape", "Orange", "Pear"]).map(|item| {
        let is_disabled = matches!(item.text(), "Banana" | "Grape");
        item.with_enabled(!is_disabled)
    })
}

#[widgem_tester::test]
fn disabled_items(ctx: &mut Context) -> anyhow::Result<()> {
    let ctrl = if cfg!(target_os = "macos") {
        Key::Meta
    } else {
        Key::Control
    };
    ctx.run(|| {
        TestWindow::new(|| {
            let list = ListView::new()
                .with_items(items_with_disabled())?
                .with_multi_selection(true);
            // The owner of the list can select a disabled item and make it current.
            let chosen_by_owner = ListView::new()
                .with_items(items_with_disabled())?
                .with_current_item(1)
                .with_selection(vec![1]);
            let lists = Block::horizontal().with_children([list.arc(), chosen_by_owner.arc()])?;
            Window::new(module_path!())
                .with_default_padding()
                .with_child(lists.arc())
        })
    })?;
    let window = ctx.wait_for_window_by_pid()?;
    window.snapshot("lists with disabled items")?;

    // Over the first item of the first list.
    window.mouse_move(40, 19)?;
    ctx.mouse_left_click()?;
    window.snapshot("first item selected with click")?;

    // A click on the disabled second item does nothing: it's not added
    // to the selection and it doesn't become current.
    window.mouse_move(41, 36)?;
    ctx.mouse_left_click()?;
    ctx.input_key_combination(&[ctrl, Key::DownArrow])?;
    window.snapshot("current item moved past disabled item")?;
    ctx.input_key_combination(&[Key::Shift, Key::End])?;
    window.snapshot("range selected without disabled items")?;
    ctx.input_key(Key::Home)?;
    window.snapshot("home key moved to first item")?;
    ctx.input_key_combination(&[ctrl, Key::Unicode('a')])?;
    window.snapshot("all enabled items selected")?;

    // Pressing the third item and dragging over the disabled fourth item
    // to the fifth one.
    window.mouse_move(42, 53)?;
    ctx.mouse_left_press()?;
    window.snapshot("third item selected with press")?;
    window.mouse_move(43, 70)?;
    window.mouse_move(44, 87)?;
    window.snapshot("range selected by dragging past disabled item")?;
    ctx.mouse_left_release()?;

    window.close()?;
    Ok(())
}
