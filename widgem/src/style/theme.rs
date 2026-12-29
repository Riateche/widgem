//! Themes: the stylesheets that define the default look of the widgets.

use {
    super::{resource::ResourceOrigin, sheet::StyleSheet},
    std::sync::{Arc, LazyLock},
};

#[cfg(test)]
mod tests;

/// The stylesheets that an application starts with. Stylesheets added to the application
/// take priority over the theme.
///
/// `Theme::default()` is the built-in theme.
#[derive(Debug, Clone, PartialEq)]
pub struct Theme {
    sheets: Vec<Arc<StyleSheet>>,
}

static BUILT_IN: LazyLock<Arc<StyleSheet>> = LazyLock::new(|| {
    let css = include_str!("../../themes/default/theme.css");
    let sheet = StyleSheet::parse(css).expect("built-in theme must be valid");
    Arc::new(sheet.with_origin(built_in_resources()))
});

/// The files that the built-in theme can reference.
fn built_in_resources() -> ResourceOrigin {
    macro_rules! icon {
        ($name:literal) => {
            (
                $name,
                &include_bytes!(concat!("../../themes/default/", $name))[..],
            )
        };
    }
    ResourceOrigin::bundle([
        icon!("checkbox.svg"),
        icon!("checkbox_checked.svg"),
        icon!("checkbox_active.svg"),
        icon!("checkbox_checked_active.svg"),
        icon!("checkbox_focus.svg"),
        icon!("checkbox_checked_focus.svg"),
        icon!("checkbox_focus_active.svg"),
        icon!("checkbox_checked_focus_active.svg"),
        icon!("checkbox_disabled.svg"),
        icon!("checkbox_checked_disabled.svg"),
        icon!("dropdown_arrow.svg"),
        icon!("dropdown_arrow_disabled.svg"),
        icon!("radio_button.svg"),
        icon!("radio_button_checked.svg"),
        icon!("radio_button_active.svg"),
        icon!("radio_button_checked_active.svg"),
        icon!("radio_button_focus.svg"),
        icon!("radio_button_checked_focus.svg"),
        icon!("radio_button_focus_active.svg"),
        icon!("radio_button_checked_focus_active.svg"),
        icon!("radio_button_disabled.svg"),
        icon!("radio_button_checked_disabled.svg"),
        icon!("scroll_left.svg"),
        icon!("scroll_left_disabled.svg"),
        icon!("scroll_right.svg"),
        icon!("scroll_right_disabled.svg"),
        icon!("scroll_up.svg"),
        icon!("scroll_up_disabled.svg"),
        icon!("scroll_down.svg"),
        icon!("scroll_down_disabled.svg"),
        icon!("scroll_grip_x.svg"),
        icon!("scroll_grip_x_disabled.svg"),
        icon!("scroll_grip_y.svg"),
        icon!("scroll_grip_y_disabled.svg"),
    ])
}

impl Theme {
    /// A theme without any rules: only the initial values of the properties apply.
    pub fn empty() -> Self {
        Self { sheets: Vec::new() }
    }

    /// The built-in theme.
    pub fn built_in() -> Self {
        Self::empty().with_style_sheet(Arc::clone(&BUILT_IN))
    }

    /// Adds a stylesheet that takes priority over the stylesheets that are already in the theme.
    pub fn with_style_sheet(mut self, sheet: Arc<StyleSheet>) -> Self {
        self.sheets.push(sheet);
        self
    }

    /// Stylesheets of the theme in order of increasing priority.
    pub fn style_sheets(&self) -> &[Arc<StyleSheet>] {
        &self.sheets
    }
}

/// The built-in theme.
impl Default for Theme {
    fn default() -> Self {
        Self::built_in()
    }
}
