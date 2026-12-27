use {
    crate::common::TestWindow,
    widgem::declarative::{
        style::WidgetWithLayoutStyle,
        widget::Widget,
        widgets::{TextArea, Window},
    },
    widgem_tester::Context,
};

#[widgem_tester::test]
pub fn main(ctx: &mut Context) -> anyhow::Result<()> {
    ctx.run(|| {
        TestWindow::new(|| {
            let text_area = TextArea::new().with_value("Hello world!\nBye world!");
            Window::new(module_path!())
                .with_default_padding()
                .with_child(0, text_area.arc())
        })
    })?;
    let window = ctx.wait_for_window_by_pid()?;
    ctx.set_blinking_expected(true);
    window.snapshot("label")?;
    window.close()?;
    Ok(())
}
