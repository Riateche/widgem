use {
    crate::{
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
/// let group = RadioGroup::new(ctx, bind!(self.color)).with_ref(ctx.new_ref());
/// BuildOutput::new()
///     .with_child("red", RadioButton::new(&group, 0xFF0000, "Red").arc())?
///     .with_child("green", RadioButton::new(&group, 0x00FF00, "Green").arc())?
///     .with_child("color", group.arc())
/// ```
///
/// `value` is always bound to the widget that builds the group (see `Bind`).
/// A radio button is checked if `value` of the group is the value of the button
/// *when the button is created*: the buttons don't follow the group afterwards.
/// When the user checks a radio button, the group requests the change of the value,
/// and the widget that builds the group is built again with the new value.
/// No radio button is checked while the value is not the value of any of them.
#[derive(Debug, Clone, Widget)]
pub struct RadioGroup<T: RadioValue> {
    /// The value of the checked radio button.
    #[property(required)]
    value: ObservableProperty<T>,
    #[debug(skip)]
    common: WidgetCommon,
}

impl<T: RadioValue> RadioGroup<T> {
    /// The first reference attached to the group (see `Widget::with_ref`), if any.
    /// It's what the radio buttons of the group refer to it with.
    pub fn widget_ref(&self) -> Option<WidgetRef<Self>> {
        let id = self.common.refs().first()?;
        Some(WidgetRef::from_id(*id))
    }

    /// Called by a radio button of the group when the user checks it, with the value
    /// of the button (see `SystemContext::call_widget`). Emits `value_change_requested`
    /// (see `ObservableProperty`), which the bound widget handles.
    pub fn radio_button_checked(&mut self, event: Event<'_, T>) -> anyhow::Result<()> {
        self.value.set_or_emit(event.into_data());
        Ok(())
    }
}

impl<T: RadioValue> Build for RadioGroup<T> {
    fn build(&self, _ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        Ok(BuildOutput::new())
    }
}
