use {
    crate::{
        bind::Bind,
        build_context::BuildContext,
        build_output::BuildOutput,
        event::Event,
        property::ObservableProperty,
        widget::{Build, Widget, WidgetCommon},
        widget_ref::WidgetRef,
    },
    derive_more::Debug,
    std::fmt,
};

#[cfg(test)]
mod tests;

/// A value that a `RadioButton` can have. It's implemented for every type
/// that has the required traits.
pub trait RadioValue: Clone + PartialEq + fmt::Debug + Send + Sync + 'static {}

impl<T: Clone + PartialEq + fmt::Debug + Send + Sync + 'static> RadioValue for T {}

/// A group of radio buttons (see `RadioButton`): it holds the value of the checked one.
///
/// It's not a visual widget: it has no content, no style and no size, it doesn't take
/// a place in the layout of its parent, and assistive technologies don't see it.
/// It can be anywhere in the output of `Build::build`. The radio buttons
/// don't have to be next to it, or next to each other.
///
/// The radio buttons refer to the group with a reference that is attached to it
/// (see `Widget::with_ref`), so the group must have one:
///
/// ```ignore
/// let group = RadioGroup::<u32>::new()
///     .with_ref(ctx.new_ref())
///     .bind_some_value(ctx, bind!(self.color));
/// BuildOutput::new()
///     .with_child("red", RadioButton::new(&group, 0xFF0000, "Red").arc())?
///     .with_child("green", RadioButton::new(&group, 0x00FF00, "Green").arc())?
///     .with_child("color", group.arc())
/// ```
///
/// A radio button is checked if `value` of the group is the value of the button
/// *when the button is created*: the buttons don't follow the group afterwards.
/// So `value` must be specified (`with_value`) or bound (`bind_value`, `bind_some_value`),
/// and the widget that builds the group must be built again when the value changes,
/// which is what a bound value does. With an unspecified `value` the group still
/// keeps the value and emits `value_changed`, but the buttons don't show it.
#[derive(Debug, Clone, Widget)]
pub struct RadioGroup<T: RadioValue> {
    /// The value of the checked radio button. `None` (the default) if no button is checked.
    value: ObservableProperty<Option<T>>,
    #[debug(skip)]
    common: WidgetCommon,
}

impl<T: RadioValue> RadioGroup<T> {
    /// Binds `value` to a place of type `T` in the widget being built (see `bind!`):
    /// sets `value` to the current value of the place and updates the place
    /// when the user checks a radio button. With such a place, a radio button
    /// is always checked if one of them has the value of the place.
    ///
    /// Use `bind_value` for a place of type `Option<T>`.
    pub fn bind_some_value<W: Widget>(mut self, ctx: &BuildContext<'_>, bind: Bind<W, T>) -> Self {
        self.value.specify(Some(bind.value().clone()));
        self.value
            .add_change_requested_handler(ctx, bind.into_some_handler());
        self
    }

    /// The first reference attached to the group (see `Widget::with_ref`), if any.
    /// It's what the radio buttons of the group refer to it with.
    pub fn widget_ref(&self) -> Option<WidgetRef<Self>> {
        let id = self.common.refs().first()?;
        Some(WidgetRef::from_id(*id))
    }

    /// Called by a radio button of the group when the user checks it, with the value
    /// of the button (see `SystemContext::call_widget`). Changes `value` or,
    /// if it's specified, emits `value_change_requested` (see `ObservableProperty`).
    pub fn radio_button_checked(&mut self, event: Event<'_, T>) -> anyhow::Result<()> {
        self.value.set_or_emit(Some(event.into_data()));
        Ok(())
    }
}

impl<T: RadioValue> Build for RadioGroup<T> {
    fn build(&self, _ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        Ok(BuildOutput::new())
    }
}
