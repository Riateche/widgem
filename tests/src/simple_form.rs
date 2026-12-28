use {
    widgem::{
        accessibility::WidgetWithAccessibility,
        build_context::BuildContext,
        build_output::BuildOutput,
        event::Event,
        style::{WidgetWithItemStyle, WidgetWithLayoutStyle},
        types::Axis,
        widget::{Build, Widget, WidgetCommon},
        widgets::{Button, Label, ScrollBar, TextArea, TextInput, Window},
    },
    widgem_tester::Context,
};

/// Builds a window with a form, until the user requests to close the window.
#[derive(Debug, Clone, Default, Widget)]
struct Form {
    /// Whether the submit button has been triggered.
    submitted: bool,
    closed: bool,
    common: WidgetCommon,
}

impl Form {
    fn close_requested(&mut self, _event: Event<'_, ()>) -> anyhow::Result<()> {
        self.closed = true;
        Ok(())
    }

    fn submit_triggered(&mut self, _event: Event<'_, ()>) -> anyhow::Result<()> {
        self.submitted = true;
        Ok(())
    }
}

impl Build for Form {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let mut output = BuildOutput::new();
        if self.closed {
            return Ok(output);
        }
        let user_name = ctx.new_ref();
        let scroll_bar = ctx.new_ref();
        let long_text = ctx.new_ref();
        let submit = Button::new(if self.submitted { "OK!" } else { "Submit" })
            .on_triggered(ctx, Self::submit_triggered);

        let cell = |widget: Label, column, row| widget.with_grid_column(column).with_grid_row(row);
        let window = Window::new(module_path!())
            .with_default_padding()
            .on_close_requested(ctx, Self::close_requested)
            .with_child(
                0,
                cell(Label::new("User name:").with_ref(user_name), 1, 1).arc(),
            )?
            .with_child(
                1,
                TextInput::new()
                    .with_grid_column(2)
                    .with_grid_row(1)
                    .with_labelled_by(user_name)
                    .arc(),
            )?
            .with_child(
                2,
                cell(Label::new("Scroll bar label:").with_ref(scroll_bar), 1, 2).arc(),
            )?
            .with_child(
                3,
                ScrollBar::new(Axis::X, 0..=100)?
                    .with_grid_column(2)
                    .with_grid_row(2)
                    .with_labelled_by(scroll_bar)
                    .arc(),
            )?
            .with_child(
                4,
                cell(Label::new("Multiline label\nSecond line"), 2, 3).arc(),
            )?
            .with_child(
                5,
                cell(Label::new("Long text:").with_ref(long_text), 1, 4).arc(),
            )?
            .with_child(
                6,
                TextArea::new()
                    .with_grid_column(2)
                    .with_grid_row(4)
                    .with_labelled_by(long_text)
                    .arc(),
            )?
            .with_child(7, submit.with_grid_column(2).with_grid_row(5).arc())?;
        output = output.with_child("window", window.arc())?;
        Ok(output)
    }
}

#[widgem_tester::test]
fn main(ctx: &mut Context) -> anyhow::Result<()> {
    ctx.run(Form::new)?;

    let window = ctx.wait_for_window_by_pid()?;
    ctx.set_blinking_expected(true);
    window.snapshot("form")?;
    window.close()?;
    Ok(())
}

#[cfg(target_os = "windows")]
mod windows {
    use {
        super::*,
        anyhow::{Context as _, ensure},
        cadd::prelude::IntoType,
        std::{thread::sleep, time::Duration},
        uiautomation::{
            UIAutomation, UIElement, UITreeWalker,
            controls::ControlType,
            patterns::{UIValuePattern, UIWindowPattern},
            types::{TreeScope, UIProperty},
        },
    };

    #[widgem_tester::test]
    fn windows_accessibility(ctx: &mut Context) -> anyhow::Result<()> {
        ctx.run(Form::new)?;

        let window = ctx.wait_for_window_by_pid()?;
        ctx.set_blinking_expected(true);
        window.snapshot("form")?;
        sleep(Duration::from_secs(1));

        let automation = UIAutomation::new()?;
        let root = automation.get_root_element()?;
        let pid_condition = automation.create_property_condition(
            UIProperty::ProcessId,
            (ctx.test_subject_pid()? as i32).into(),
            None,
        )?;
        let uia_window = root
            .find_first(TreeScope::Children, &pid_condition)
            .context("failed to find window by pid")?;

        ensure!(uia_window.get_name()? == "widgem_tests::simple_form");
        let window_rect = uia_window.get_bounding_rectangle()?;
        ensure!(window_rect.get_width() == 270);
        ensure!(window_rect.get_height() == 279);
        let walker = automation.get_control_view_walker()?;
        let title_bar = walker.get_first_child(&uia_window)?;
        ensure!(title_bar.get_control_type()? == ControlType::TitleBar);

        let user_name_label = walker.get_next_sibling(&title_bar)?;
        ensure!(user_name_label.get_control_type()? == ControlType::Text);
        ensure!(user_name_label.get_name()? == "User name:");

        let user_name = walker.get_next_sibling(&user_name_label)?;
        ensure!(user_name.get_control_type()? == ControlType::Edit);
        ensure!(user_name.get_name()? == "User name:");
        let user_name_value = user_name.get_pattern::<UIValuePattern>()?;
        ensure!(user_name_value.get_value()? == "");
        ensure!(
            user_name
                .get_property_value(UIProperty::HasKeyboardFocus)?
                .try_into_type::<bool>()?
                == true
        );
        let user_name_rect = user_name.get_bounding_rectangle()?;
        ensure!(user_name_rect.get_width() == 131);
        ensure!(user_name_rect.get_height() == 27);

        user_name_value.set_value("Hello")?;
        window.snapshot("input hello")?;
        ensure!(user_name_value.get_value()? == "Hello");

        let scroll_bar_label = walker.get_next_sibling(&user_name)?;
        ensure!(scroll_bar_label.get_control_type()? == ControlType::Text);
        ensure!(scroll_bar_label.get_name()? == "Scroll bar label:");

        let scroll_bar = walker.get_next_sibling(&scroll_bar_label)?;
        ensure!(scroll_bar.get_control_type()? == ControlType::ScrollBar);
        ensure!(scroll_bar.get_name()? == "Scroll bar label:");

        let multiline_label = walker.get_next_sibling(&scroll_bar)?;
        ensure!(multiline_label.get_control_type()? == ControlType::Text);
        ensure!(multiline_label.get_name()? == "Multiline label\nSecond line");
        let multiline_label_rect = multiline_label.get_bounding_rectangle()?;
        ensure!(multiline_label_rect.get_width() == 88);
        ensure!(multiline_label_rect.get_height() == 37);
        ensure!(multiline_label_rect.get_left() - user_name_rect.get_left() == 0);
        ensure!(multiline_label_rect.get_top() - user_name_rect.get_top() == 58);

        let text_area_label = walker.get_next_sibling(&multiline_label)?;
        ensure!(text_area_label.get_control_type()? == ControlType::Text);
        ensure!(text_area_label.get_name()? == "Long text:");

        let text_area = walker.get_next_sibling(&text_area_label)?;
        ensure!(text_area.get_control_type()? == ControlType::Edit);
        ensure!(text_area.get_name()? == "Long text:");

        // The scroll bar of the text area.
        let text_area_scroll_bar = walker.get_next_sibling(&text_area)?;
        ensure!(text_area_scroll_bar.get_control_type()? == ControlType::ScrollBar);

        let submit_button = walker.get_next_sibling(&text_area_scroll_bar)?;
        ensure!(submit_button.get_control_type()? == ControlType::Button);
        ensure!(submit_button.get_name()? == "Submit");
        let submit_button_rect = submit_button.get_bounding_rectangle()?;
        ensure!(submit_button_rect.get_width() == 55);
        ensure!(submit_button_rect.get_height() == 29);
        ensure!(submit_button_rect.get_left() - user_name_rect.get_left() == 0);
        ensure!(submit_button_rect.get_top() - user_name_rect.get_top() == 189);

        submit_button.set_focus()?;
        ctx.set_blinking_expected(false);
        window.snapshot("focused submit button")?;

        submit_button.click()?;
        window.snapshot("clicked submit button")?;

        ensure!(walker.get_next_sibling(&submit_button).is_err());

        uia_window.get_pattern::<UIWindowPattern>()?.close()?;

        Ok(())
    }

    #[allow(dead_code)]
    fn print_element(
        walker: &UITreeWalker,
        element: &UIElement,
        level: usize,
    ) -> anyhow::Result<()> {
        for _ in 0..level {
            print!(" ")
        }
        println!(
            "{} - {} [pid={}]",
            element.get_classname()?,
            element.get_name()?,
            element.get_process_id()?,
        );

        if level < 1 {
            if let Ok(child) = walker.get_first_child(element) {
                print_element(walker, &child, level + 1)?;

                let mut next = child;
                while let Ok(sibling) = walker.get_next_sibling(&next) {
                    print_element(walker, &sibling, level + 1)?;

                    next = sibling;
                }
            }
        }

        Ok(())
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use {
        super::*,
        anyhow::{Context as _, ensure},
        objc2_core_foundation::{CFBoolean, CFString},
        std::ops::Deref,
        uitest::{AXUIElementExt, WindowExt},
    };

    /// Checks that the element is a static text and returns the text.
    fn static_text<E>(element: &E) -> anyhow::Result<String>
    where
        E: Deref,
        E::Target: AXUIElementExt,
    {
        ensure!(element.role()? == "AXStaticText");
        Ok(element
            .attribute("AXValue")?
            .context("missing AXValue attribute")?
            .downcast_ref::<CFString>()
            .context("AXValue is not CFString")?
            .to_string())
    }

    #[widgem_tester::test]
    fn macos_accessibility(ctx: &mut Context) -> anyhow::Result<()> {
        ctx.run(Form::new)?;

        let window = ctx.wait_for_window_by_pid()?;
        ctx.set_blinking_expected(true);
        window.snapshot("form")?;
        let ax_window = window.ui_element();
        let _ = ax_window.children()?;
        let children = ax_window.children()?;
        let root_group = children.first().context("root group not found")?.clone();
        ensure!(root_group.role()? == "AXGroup");
        let mut root_children = root_group.children()?.into_iter();

        let mut next_child = || root_children.next().context("not enough root children");
        let user_name_label = next_child()?;
        ensure!(static_text(&user_name_label)? == "User name:");

        let user_name = next_child()?;
        ensure!(user_name.role()? == "AXTextField");

        ensure!(
            user_name
                .attribute("AXValue")?
                .context("missing AXValue attribute")?
                .downcast_ref::<CFString>()
                .context("AXValue is not CFString")?
                .to_string()
                == ""
        );

        ensure!(user_name.is_attribute_settable_safe("AXValue")?);
        user_name.set_attribute("AXValue", &CFString::from_static_str("Hello"))?;
        window.snapshot("input hello")?;
        ensure!(
            user_name
                .attribute("AXValue")?
                .context("missing AXValue attribute")?
                .downcast_ref::<CFString>()
                .context("AXValue is not CFString")?
                .to_string()
                == "Hello"
        );

        user_name.set_attribute("AXValue", &CFString::from_static_str("Hello мир"))?;
        window.snapshot("input hello world ru")?;
        ensure!(
            user_name
                .attribute("AXValue")?
                .context("missing AXValue attribute")?
                .downcast_ref::<CFString>()
                .context("AXRole is not CFString")?
                .to_string()
                == "Hello мир"
        );

        let scroll_bar_label = next_child()?;
        ensure!(static_text(&scroll_bar_label)? == "Scroll bar label:");

        let scroll_bar = next_child()?;
        ensure!(scroll_bar.role()? == "AXScrollBar");

        let label = next_child()?;
        ensure!(static_text(&label)? == "Multiline label\nSecond line");

        let text_area_label = next_child()?;
        ensure!(static_text(&text_area_label)? == "Long text:");

        let text_area = next_child()?;
        ensure!(text_area.role()? == "AXTextArea");

        // The scroll bar of the text area.
        let text_area_scroll_bar = next_child()?;
        ensure!(text_area_scroll_bar.role()? == "AXScrollBar");

        let submit = next_child()?;
        ensure!(submit.role()? == "AXButton");
        ensure!(
            submit
                .attribute("AXTitle")?
                .context("missing AXTitle attribute")?
                .downcast_ref::<CFString>()
                .context("AXTitle is not CFString")?
                .to_string()
                == "Submit"
        );
        ensure!(submit.action_names()?.iter().any(|s| s == "AXPress"));
        unsafe { submit.perform_action(&CFString::from_static_str("AXPress")) };
        window.snapshot("pressed submit")?;

        submit.set_attribute("AXFocused", CFBoolean::new(true))?;
        ctx.set_blinking_expected(false);
        window.snapshot("focused submit")?;

        window.close()?;
        Ok(())
    }
}
