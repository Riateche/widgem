use {
    crate::{
        accessibility::{
            Accessibility, AccessibilityNodes, AccessibilityQuery, ActionRequest,
            WidgetWithAccessibility,
        },
        build_context::BuildContext,
        build_output::BuildOutput,
        event::Event,
        input::{KeyEvents, KeyboardInput, WidgetWithKeyEvents},
        key::KeyPath,
        property::{ObservableProperty, Property},
        style::{Style, WidgetWithStyle},
        widget::{Build, Widget, WidgetCommon},
        widgets::{ItemValue, Tab},
    },
    anyhow::bail,
    derive_more::Debug,
    winit::keyboard::{Key, NamedKey},
};

#[cfg(test)]
mod tests;

/// The class of the `Tab` that follows the current tab of a `TabBar`.
/// The theme uses it to draw the border between them.
const AFTER_CURRENT_CLASS: &str = "after_current";

/// A row of tabs, of which one is current. It's the part of a `TabView`
/// that chooses the page; it can also be used on its own.
///
/// Each tab has a value of type `T` and a title. The tabs are not widgets
/// of the caller: the tab bar builds a `Tab` for each of them, in the order
/// in which they are added. `T` is `usize` by default, and the value of a tab
/// added with `with_tab` or `with_tabs` is its index. Use `with_data_tab`
/// or `with_data_tabs` for tabs with other values.
///
/// ```ignore
/// TabBar::new()
///     .with_tab("General")
///     .with_tab("Advanced")
///     .bind_current_tab(ctx, bind_some!(self.tab))
///     .arc()
/// ```
///
/// `current_tab` is the value of the current tab. The current tab is the first tab
/// that has this value. If `current_tab` is `None` or no tab has this value,
/// the first tab is current, so there is always a current tab unless there are no tabs.
/// When the user chooses another tab, the tab bar changes `current_tab` or,
/// if it's specified, emits `current_tab_change_requested` (see `ObservableProperty`).
/// The values of the events and of `bind_current_tab` are `Option<T>`;
/// the tab bar never requests `None`. Use `bind_some!` to bind `current_tab`
/// to a place of type `T`.
///
/// Builds a `Tab` for each tab; its key is the index of the tab. The tab after
/// the current one has the `after_current` class.
///
/// Mouse: pressing the left mouse button on a tab makes it current and gives
/// the tab bar the keyboard focus. The mouse wheel does nothing.
///
/// Keyboard, while the tab bar has the keyboard focus and no modifier key is held down:
/// - Left and Right make the previous and the next tab current. They don't go
///   from the first tab to the last one or back.
/// - Home and End make the first and the last tab current.
///
/// Holding a key down repeats it. The tab bar is one stop of the Tab key.
/// Use `with_focusable(false)` to make it unreachable with the keyboard.
/// The current `Tab` is the key event delegate of the tab bar, so it has
/// the `:focus` pseudo-class while the tab bar has the focus.
///
/// Not supported: tabs that don't fit are not scrolled, and there are no keys
/// that switch tabs while the focus is elsewhere (like Ctrl+Tab).
///
/// Assistive technologies see it as a list of tabs. They know which tab is selected,
/// the keyboard focus is reported on the current tab, and they can choose a tab.
#[derive(Debug, Clone, Widget)]
#[derive_extensions(WidgetWithItemStyle, WidgetWithBackground, WidgetWithLayoutStyle)]
pub struct TabBar<T: ItemValue = usize> {
    /// The value of the current tab. Default is `None`: the first tab is current.
    current_tab: ObservableProperty<Option<T>>,
    /// The values and the titles of the tabs, in the order in which they are shown.
    #[property(skip_builder)]
    tabs: Property<Vec<(T, String)>>,
    #[provide_extension]
    #[debug(skip)]
    key_events: KeyEvents,
    #[derive_extension]
    #[debug(skip)]
    style: Style,
    #[provide_extension]
    #[debug(skip)]
    accessibility: Accessibility,
    #[debug(skip)]
    common: WidgetCommon,
}

impl TabBar<usize> {
    /// Adds a tab after the tabs that the tab bar already has.
    /// Its value is its index: the number of the tabs before it.
    pub fn with_tab(self, title: impl Into<String>) -> Self {
        self.with_tabs([title])
    }

    /// Adds tabs with these titles after the tabs that the tab bar already has,
    /// in the order of the iterator. See `with_tab`.
    pub fn with_tabs<S: Into<String>>(self, titles: impl IntoIterator<Item = S>) -> Self {
        let first = self.tabs().len();
        let tabs = titles.into_iter().enumerate();
        self.with_data_tabs(tabs.map(|(index, title)| (first + index, title)))
    }
}

impl<T: ItemValue> TabBar<T> {
    /// Adds a tab after the tabs that the tab bar already has. `data` is what
    /// `current_tab` becomes when the user chooses the tab.
    pub fn with_data_tab(self, data: T, title: impl Into<String>) -> Self {
        self.with_data_tabs([(data, title)])
    }

    /// Adds tabs after the tabs that the tab bar already has, in the order
    /// of the iterator. See `with_data_tab`.
    pub fn with_data_tabs<S: Into<String>>(
        mut self,
        tabs: impl IntoIterator<Item = (T, S)>,
    ) -> Self {
        let mut all = self.tabs.get().clone();
        all.extend(tabs.into_iter().map(|(data, title)| (data, title.into())));
        self.tabs.specify(all);
        self
    }

    /// Index of the current tab: the first tab that has the value of `current_tab`,
    /// or the first tab if there is no such tab. `None` if there are no tabs.
    pub fn current_index(&self) -> Option<usize> {
        current_index(self.tabs().iter().map(|(data, _)| data), self.current_tab())
    }

    /// Makes the tab with this index current on behalf of the user: changes `current_tab`
    /// or requests the change (see `ObservableProperty::set_or_emit`).
    /// Nothing is done if the tab is current or if there is no such tab.
    fn choose(&mut self, index: usize) {
        if self.current_index() == Some(index) {
            return;
        }
        let Some((data, _)) = self.tabs().get(index) else {
            return;
        };
        let data = data.clone();
        self.current_tab.set_or_emit(Some(data));
    }
}

/// Returns the index of the current item of a tab bar or of a tab view:
/// the first of `values` that is `current`, or the first item if there is
/// no such item. `None` if there are no items.
pub(crate) fn current_index<'a, T: ItemValue>(
    values: impl ExactSizeIterator<Item = &'a T>,
    current: Option<&T>,
) -> Option<usize> {
    if values.len() == 0 {
        return None;
    }
    let found = current.and_then(|current| {
        let mut values = values;
        values.position(|value| value == current)
    });
    Some(found.unwrap_or(0))
}

/// What a key asks a tab bar to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KeyAction {
    /// Make the tab before the current one current.
    Previous,
    /// Make the tab after the current one current.
    Next,
    /// Make the first tab current.
    First,
    /// Make the last tab current.
    Last,
}

/// Returns what a keyboard event asks a tab bar to do, if anything.
/// Only presses of keys without modifiers ask for something.
fn key_action(input: &KeyboardInput) -> Option<KeyAction> {
    if !input.is_pressed() || !input.modifiers.is_empty() {
        return None;
    }
    let Key::Named(key) = &input.logical_key else {
        return None;
    };
    match key {
        NamedKey::ArrowLeft => Some(KeyAction::Previous),
        NamedKey::ArrowRight => Some(KeyAction::Next),
        NamedKey::Home => Some(KeyAction::First),
        NamedKey::End => Some(KeyAction::Last),
        _ => None,
    }
}

impl<T: ItemValue> Build for TabBar<T> {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let current = self.current_index();
        let mut output = BuildOutput::new();
        for (index, (_, title)) in self.tabs().iter().enumerate() {
            let mut tab = Tab::new(title.as_str())
                .with_selected(current == Some(index))
                .on_pressed(ctx, move |this: &mut Self, _: Event<'_, ()>| {
                    this.choose(index);
                    Ok(())
                });
            if index > 0 && current == Some(index - 1) {
                tab = tab.with_class(AFTER_CURRENT_CLASS);
            }
            output = output.with_child(tab.with_key(index).arc())?;
        }
        Ok(output)
    }
}

impl<T: ItemValue> WidgetWithKeyEvents for TabBar<T> {
    fn keyboard_input(&mut self, event: Event<'_, KeyboardInput>) -> anyhow::Result<bool> {
        let Some(action) = key_action(event.data()) else {
            return Ok(false);
        };
        let Some(current) = self.current_index() else {
            // There are no tabs.
            return Ok(true);
        };
        let target = match action {
            KeyAction::Previous => current.saturating_sub(1),
            KeyAction::Next => current + 1,
            KeyAction::First => 0,
            KeyAction::Last => self.tabs().len() - 1,
        };
        // There is no tab after the last one.
        self.choose(target);
        Ok(true)
    }

    /// The current tab: it has the `:focus` pseudo-class while the tab bar
    /// has the focus, and assistive technologies see the focus on it.
    fn key_event_delegate(&self) -> Option<KeyPath> {
        let index = self.current_index()?;
        Some(KeyPath::root().child(index))
    }
}

impl<T: ItemValue> WidgetWithAccessibility for TabBar<T> {
    /// Returns a node with the role of a list of tabs. The nodes of the tabs
    /// are its children.
    fn accessibility_nodes(
        &self,
        _event: Event<'_, AccessibilityQuery>,
    ) -> anyhow::Result<Option<AccessibilityNodes>> {
        let node = accesskit::Node::new(accesskit::Role::TabList);
        Ok(Some(node.into()))
    }

    /// Returns an error: the tab bar has no actions. The tabs are chosen
    /// with the actions of their own nodes.
    fn action_request(&mut self, event: Event<'_, ActionRequest>) -> anyhow::Result<()> {
        bail!("unsupported action of a tab bar: {:?}", event.data().action);
    }
}
