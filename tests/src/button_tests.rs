use {
    crate::common::TestWindow,
    widgem::declarative::{
        style::WidgetWithLayoutStyle,
        widget::Widget,
        widgets::{Button, Window},
    },
    widgem_tester::Context,
};

#[widgem_tester::test]
pub fn main(ctx: &mut Context) -> anyhow::Result<()> {
    ctx.run(|| {
        TestWindow::new(|| {
            Window::new(module_path!())
                .with_default_padding()
                .with_child(0, Button::new("Test").arc())
        })
    })?;
    let window = ctx.wait_for_window_by_pid()?;
    window.snapshot("button")?;
    window.close()?;
    Ok(())
}
