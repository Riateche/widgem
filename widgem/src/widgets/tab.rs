use {
    crate::{
        accessibility::{
            Accessibility, AccessibilityNodes, AccessibilityQuery, ActionRequest,
            WidgetWithAccessibility,
        },
        build_context::BuildContext,
        build_output::BuildOutput,
        event::{Event, EventEmitter},
        input::{
            KeyEvents, MouseEvents, MouseInputEvent, MouseMoveEvent, WidgetWithKeyEvents,
            WidgetWithMouseEvents,
        },
        property::Property,
        style::Style,
        widget::{Build, Widget, WidgetCommon},
        widgets::Text,
    },
    anyhow::bail,
    cosmic_text::Wrap,
    derive_more::Debug,
    winit::event::{ElementState, MouseButton},
};

#[cfg(test)]
mod tests;

/// A tab of a `TabBar`: the title of a page that the user can choose.
///
/// It's built by `TabBar`, which decides which tab is selected and handles `pressed`.
/// The tab doesn't select itself. A selected tab has the `:checked` pseudo-class.
///
/// Builds a `Text` with the title in a single line.
///
/// `pressed` is emitted when the left mouse button is pressed on the tab:
/// the tab is chosen by the press, not by the release. The tab consumes
/// all mouse button events and mouse movements over it.
///
/// The tab cannot receive the keyboard focus. The selected tab is the key event
/// delegate of its `TabBar` (see `WidgetWithKeyEvents::key_event_delegate`),
/// so it has the `:focus` pseudo-class while the tab bar has the focus.
/// It doesn't handle any keys.
///
/// Assistive technologies see it as a tab with the title as its label,
/// know whether it's selected and can choose it.
#[derive(Debug, Clone, Widget)]
#[derive_extensions(WidgetWithItemStyle, WidgetWithBackground, WidgetWithLayoutStyle)]
pub struct Tab {
    /// The displayed text. It's also the label of the tab for assistive technologies.
    #[property(required)]
    title: Property<String>,
    /// Whether it's the tab of the current page. Default is `false`.
    #[pseudoclass(checked)]
    is_selected: Property<bool>,
    /// Emitted when the user chooses the tab: when the left mouse button is pressed on it
    /// or when an assistive technology requests a click.
    #[debug(skip)]
    pressed: EventEmitter<()>,
    #[provide_extension]
    #[debug(skip)]
    mouse_events: MouseEvents,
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

impl Build for Tab {
    fn build(&self, _ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        // The tab reports the title itself.
        let text = Text::new()
            .with_text(self.title())
            .with_multiline(false)
            .with_wrap(Wrap::None)
            .with_accessibility_enabled(false);
        BuildOutput::new().with_child(text.with_key("text").arc())
    }
}

impl WidgetWithKeyEvents for Tab {
    /// The tab only receives the keyboard events as the delegate of its `TabBar`.
    fn is_focusable_by_default(&self) -> bool {
        false
    }
}

impl WidgetWithMouseEvents for Tab {
    fn mouse_input(&mut self, event: Event<'_, MouseInputEvent>) -> anyhow::Result<bool> {
        let input = event.data();
        if input.button() == MouseButton::Left && input.state() == ElementState::Pressed {
            self.pressed.emit(());
        }
        Ok(true)
    }

    fn mouse_move(&mut self, _event: Event<'_, MouseMoveEvent>) -> anyhow::Result<bool> {
        Ok(true)
    }
}

impl WidgetWithAccessibility for Tab {
    /// Returns a node with the role of a tab, the title as its label
    /// and whether it's selected.
    fn accessibility_nodes(
        &self,
        _event: Event<'_, AccessibilityQuery>,
    ) -> anyhow::Result<Option<AccessibilityNodes>> {
        let mut node = accesskit::Node::new(accesskit::Role::Tab);
        node.set_label(self.title());
        node.set_selected(self.is_selected());
        node.add_action(accesskit::Action::Click);
        Ok(Some(node.into()))
    }

    /// Emits `pressed` when a click is requested.
    ///
    /// Returns an error if it's another action or if the request has data.
    fn action_request(&mut self, event: Event<'_, ActionRequest>) -> anyhow::Result<()> {
        let request = event.data();
        if request.action != accesskit::Action::Click {
            bail!("unsupported action of a tab: {:?}", request.action);
        }
        if let Some(data) = &request.data {
            bail!("unexpected data of Click: {data:?}");
        }
        self.pressed.emit(());
        Ok(())
    }
}
