//! The `Widget` trait and the type-erased widget containers.

use {
    crate::{
        accessibility::WidgetWithAccessibility,
        build_context::BuildContext,
        build_output::BuildOutput,
        draw::WidgetWithDraw,
        event::Event,
        input::{WidgetWithKeyEvents, WidgetWithMouseEvents},
        key::Key,
        layout::{WidgetWithLayout, WidgetWithScrollRequests, WidgetWithSizeHint},
        menu::MenuItem,
        style::{PseudoClasses, StyleComputer, WidgetWithStyle},
        widget_ref::{DynWidgetRef, WidgetRef, WidgetRefId},
    },
    bitflags::bitflags,
    std::{
        any::{Any, type_name},
        error::Error,
        fmt::{self, Debug, Display},
        ops::{Deref, DerefMut},
        sync::Arc,
    },
};

#[cfg(test)]
mod tests;

pub use crate::tree::WidgetId;
/// Derives `Widget` and generates the constructor, property and event methods of a widget.
///
/// See the documentation of the macro for the supported field kinds and attributes.
pub use widgem_macros::Widget;

/// Data that every widget has: the state required for the `Widget` trait.
/// A widget stores it in a field and returns it from `Widget::common`
/// and `Widget::common_mut`. `#[derive(Widget)]` does the latter for a field of this type.
///
/// The content is set by the parent of the widget. Except for the sorting key
/// (see `sorting_key`), a change of the content doesn't cause the widget
/// to be built again, so the output of `build` must not depend on it.
/// The key (see `key`) never changes in a persistent widget.
/// The widget can also read whether it's current (see `is_current`),
/// to use it in its event handlers.
#[derive(Clone)]
pub struct WidgetCommon {
    is_enabled: bool,
    is_current: bool,
    /// See `Widget::with_key`.
    key: Option<Key>,
    /// See `Widget::with_sorting_key`.
    sorting_key: Option<Key>,
    /// The references attached to the widget (see `add_ref`).
    refs: Vec<WidgetRefId>,
}

impl WidgetCommon {
    /// Sets whether the widget is enabled. See `Widget::with_enabled`.
    pub fn set_enabled(&mut self, enabled: bool) {
        self.is_enabled = enabled;
    }

    /// Sets whether the widget is current. See `Widget::with_current`.
    pub fn set_current(&mut self, current: bool) {
        self.is_current = current;
    }

    /// Whether the parent of the widget has marked it as current
    /// (see `Widget::with_current`).
    ///
    /// The output of `build` must not depend on it: the widget is not built again
    /// when it changes.
    pub fn is_current(&self) -> bool {
        self.is_current
    }

    /// Sets the key of the widget, or removes it. See `Widget::with_key`.
    ///
    /// This is for a built widget of an unknown type (see `Widget::with_current`).
    /// Changing it in a persistent widget has no effect: the key of the widget
    /// is set by what `build` of its parent returns.
    pub fn set_key(&mut self, key: Option<Key>) {
        self.key = key;
    }

    /// The key that was set for the widget, if any. See `Widget::with_key`.
    ///
    /// `None` doesn't mean that the widget has no key among the children
    /// of its parent: a widget that is added without a key gets an auto key,
    /// which is not available here.
    pub fn key(&self) -> Option<&Key> {
        self.key.as_ref()
    }

    /// Sets the sorting key of the widget, or removes it. See `Widget::with_sorting_key`.
    ///
    /// This is for a built widget of an unknown type (see `Widget::with_current`).
    /// Changing it in a persistent widget has no effect: the position of the widget
    /// is set by what `build` of its parent returns.
    pub fn set_sorting_key(&mut self, key: Option<Key>) {
        self.sorting_key = key;
    }

    /// The sorting key of the widget, if it has one. See `Widget::with_sorting_key`.
    ///
    /// The output of `build` can depend on it: the widget is built again
    /// when it changes.
    pub fn sorting_key(&self) -> Option<&Key> {
        self.sorting_key.as_ref()
    }

    /// Attaches a reference to the widget: whoever has a copy of the reference
    /// can refer to this widget. See `Widget::with_ref` and `Widget::with_dyn_ref`.
    ///
    /// This is for a built widget of an unknown type (see `Widget::with_current`).
    pub fn add_ref(&mut self, widget_ref: DynWidgetRef) {
        let id = widget_ref.id();
        if !self.refs.contains(&id) {
            self.refs.push(id);
        }
    }

    /// The references attached to the widget.
    pub(crate) fn refs(&self) -> &[WidgetRefId] {
        &self.refs
    }

    /// Replaces the content with the content of `new`.
    /// Returns `UpdateFlags::style_modified` if whether the widget is enabled or current
    /// was modified, and `UpdateFlags::refs_modified` if the references attached
    /// to the widget were, and `UpdateFlags::data_modified` if the sorting key was:
    /// the widget can read it in `build`. The tree moves the widget and reports
    /// that itself (see `Change::Moved`).
    ///
    /// The key is left as it is: a persistent widget is only updated from a widget
    /// that has the same key among the children of its parent.
    ///
    /// To be called from `Widget::update`, which must include the result in its own result.
    pub fn update(&mut self, new: &Self) -> UpdateFlags {
        let Self {
            is_enabled,
            is_current,
            key: _,
            sorting_key,
            refs,
        } = new;
        let mut flags = UpdateFlags::empty();
        if self.sorting_key != *sorting_key {
            self.sorting_key.clone_from(sorting_key);
            flags |= UpdateFlags::data_modified;
        }
        if self.is_enabled != *is_enabled || self.is_current != *is_current {
            self.is_enabled = *is_enabled;
            self.is_current = *is_current;
            flags |= UpdateFlags::style_modified;
        }
        if self.refs != *refs {
            self.refs.clone_from(refs);
            flags |= UpdateFlags::refs_modified;
        }
        flags
    }

    /// Returns `false` if the widget has been explicitly disabled.
    ///
    /// `true` doesn't mean that the widget is currently enabled:
    /// that also depends on its ancestors.
    pub(crate) fn is_enabled(&self) -> bool {
        self.is_enabled
    }
}

impl Default for WidgetCommon {
    /// The widget is enabled and not current, it has no key and no sorting key,
    /// and no references are attached to it.
    fn default() -> Self {
        Self {
            is_enabled: true,
            is_current: false,
            key: None,
            sorting_key: None,
            refs: Vec::new(),
        }
    }
}

/// Doesn't show the content: it's not available to the widget.
impl Debug for WidgetCommon {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("WidgetCommon")
    }
}

bitflags! {
    /// What was modified by `Widget::update`.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub struct UpdateFlags: u32 {
        /// Something that can affect the output of `build` or the content of the widget
        /// is not the same as before, so the widget must be built again.
        const data_modified = 1;
        /// Something that can affect the style of the widget or its descendants
        /// (`Style` or `WidgetCommon`) is not the same as before,
        /// so the styles must be calculated again.
        const style_modified = 1 << 1;
        /// Something that only affects how the widget is presented to assistive
        /// technologies (`Accessibility`) is not the same as before. It includes
        /// the references to the labels of the widget
        /// (see `WidgetWithAccessibility::with_labelled_by`), which also decide
        /// what receives the keyboard focus when a label is pressed.
        const accessibility_modified = 1 << 2;
        /// The references attached to the widget (see `Widget::with_ref`)
        /// are not the same as before.
        const refs_modified = 1 << 3;
    }
}

impl Default for UpdateFlags {
    /// Nothing was modified.
    fn default() -> Self {
        Self::empty()
    }
}

/// The hand-written part of a widget: the function that produces its content.
///
/// This is a supertrait of `Widget`, so `build` can be called on any widget.
pub trait Build {
    /// Returns the content of this widget: the widgets that become its children.
    ///
    /// A single widget converts into the output: `Ok(widget.arc().into())`.
    /// The children are identified by their keys (see `Widget::with_key`).
    ///
    /// The implementation should be deterministic
    /// and should only use the widget's fields and the context.
    /// The system calls it again when the widget is modified. The geometry
    /// of the widget is available through the context: a widget that reads it
    /// is also built again when what it has read changes (see `BuildContext::geometry`).
    ///
    /// If an error is returned, it is logged as a warning, and the widgets
    /// previously derived from this widget are left unchanged.
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput>;
}

/// A piece of UI: a struct containing properties and internal state.
///
/// Widget values are created using the builder pattern and returned from `build` functions.
/// Such *built* values are immutable and shared (see `WidgetArc`). They are used
/// to create or update *persistent* widgets of the same type (see `WidgetBox`),
/// which keep their state and can be changed in response to events.
///
/// Every widget has a field of type `WidgetCommon`: the state required for this trait.
/// *Widget extension traits* (`WidgetWithStyle`, `WidgetWithMouseEvents`,
/// `WidgetWithKeyEvents`, `WidgetWithSizeHint`, `WidgetWithLayout`,
/// `WidgetWithScrollRequests`, `WidgetWithDraw`, `WidgetWithAccessibility`, `MenuItem`)
/// add optional functionality to a widget.
/// Each of them has a method of `Widget` (`as_widget_with_style` etc.) that gives
/// the system access to the implementation. Most of them have their own required state
/// that the widget stores in a field and provides with `AsRef` and `AsMut`.
///
/// A widget type implements `Build` by hand. `Widget` itself is normally implemented
/// with `#[derive(Widget)]`, which also generates `new`, getters, `with_<property>`,
/// `on_<event>` and `forward_<event>` functions from the fields of the struct.
/// A custom `update` can be specified with `#[custom_update(..)]`.
pub trait Widget: Build + Any + Debug + Send + Sync {
    /// Updates this persistent widget from a newly built widget.
    ///
    /// Properties are updated (see `Property::update` and `ObservableProperty::update`),
    /// internal state is retained.
    ///
    /// Returns what was modified. `UpdateFlags::data_modified` means that `self` should be
    /// re-built: the build pass does not process a widget without this flag.
    /// `UpdateFlags::style_modified` means that the style of `self` should be
    /// calculated again.
    ///
    /// If `new` has a different type, an error is returned and `self` is unchanged.
    ///
    /// `event` gives access to the global state of the application, so the widget
    /// can react to a change of its properties (e.g. start or stop a timer).
    fn update(
        &mut self,
        new: &dyn Widget,
        event: Event<'_, ()>,
    ) -> Result<UpdateFlags, TypeMismatch>;

    /// Called when this persistent widget is added to the tree, before it is built
    /// for the first time.
    ///
    /// It is called once for each persistent widget. It is not called when the widget
    /// is updated from a newly built widget, and it is never called for built values:
    /// widgets returned from `build`.
    /// The root widget is added when the tree is created.
    ///
    /// If an error is returned, it is logged as a warning; the widget is still added.
    fn added(&mut self, _event: Event<'_, ()>) -> anyhow::Result<()> {
        Ok(())
    }

    /// Called when this persistent widget is removed from the tree,
    /// just before it is dropped.
    ///
    /// It is called once for each persistent widget that is removed, including
    /// the widgets below a removed widget: the successors of a widget are notified
    /// and dropped before the widget itself. When the application is dropped,
    /// all its widgets are removed in this way, the root widget being the last
    /// (see `Tree::clear`).
    /// It is not called when the widget is updated from a newly built widget,
    /// and it is never called for built values.
    ///
    /// If an error is returned, it is logged as a warning.
    fn removed(&mut self, _event: Event<'_, ()>) -> anyhow::Result<()> {
        Ok(())
    }

    /// Returns a new persistent widget that is a copy of this widget.
    fn clone_box(&self) -> WidgetBox;

    /// Returns this widget as an implementation of the `WidgetWithMouseEvents`
    /// extension trait.
    ///
    /// Must return `Some(self)` if the widget implements the trait and `None` otherwise.
    fn as_widget_with_mouse_events(&self) -> Option<&dyn WidgetWithMouseEvents> {
        None
    }

    /// Returns this widget as an implementation of the `WidgetWithMouseEvents`
    /// extension trait.
    ///
    /// Must return `Some(self)` if the widget implements the trait and `None` otherwise.
    fn as_widget_with_mouse_events_mut(&mut self) -> Option<&mut dyn WidgetWithMouseEvents> {
        None
    }

    /// Returns this widget as an implementation of the `WidgetWithKeyEvents`
    /// extension trait.
    ///
    /// Must return `Some(self)` if the widget implements the trait and `None` otherwise.
    fn as_widget_with_key_events(&self) -> Option<&dyn WidgetWithKeyEvents> {
        None
    }

    /// Returns this widget as an implementation of the `WidgetWithKeyEvents`
    /// extension trait.
    ///
    /// Must return `Some(self)` if the widget implements the trait and `None` otherwise.
    fn as_widget_with_key_events_mut(&mut self) -> Option<&mut dyn WidgetWithKeyEvents> {
        None
    }

    /// Returns the name that identifies this type of widget in CSS selectors:
    /// the name of the type without the module path and generic arguments.
    ///
    /// The result may only depend on the type of the widget.
    fn tag(&self) -> &'static str {
        type_tag(type_name::<Self>())
    }

    /// Returns this widget as an implementation of the `WidgetWithStyle` extension trait.
    ///
    /// Must return `Some(self)` if the widget implements the trait and `None` otherwise.
    /// Only widgets that can be styled implement it.
    fn as_widget_with_style(&self) -> Option<&dyn WidgetWithStyle> {
        None
    }

    /// Returns the pseudo-classes that this widget currently has according to its own state,
    /// e.g. `:active` for a button that is held down, `:checked` for a checked checkbox
    /// or `:selected` for a selected item of a list.
    ///
    /// Pseudo-classes that are determined by the system (`:hover`, `:focus`, `:disabled`)
    /// or assigned by the parent of the widget (`:current`) must not be returned.
    fn pseudoclasses(&self) -> PseudoClasses {
        PseudoClasses::empty()
    }

    /// Returns the function that calculates the style of this widget from its CSS properties.
    /// The type of the style is specific to the type of the widget.
    ///
    /// The function doesn't have access to the widget, so the style doesn't depend
    /// on the content of the widget. The result may only depend on the type of the widget.
    /// It is read once, when the widget is added to the persistent tree.
    ///
    /// Only widgets that need a style of their own type return `Some` (e.g. `Text`).
    /// Every widget has the inherited style, the item style and, if it can contain
    /// other widgets, the container style: they don't need this function.
    /// `#[derive(Widget)]` returns the function specified
    /// in the `#[style_computer(..)]` attribute of the struct.
    fn style_computer(&self) -> Option<StyleComputer> {
        None
    }

    /// Returns this widget as an implementation of the `WidgetWithSizeHint` extension trait.
    ///
    /// Must return `Some(self)` if the widget implements the trait and `None` otherwise.
    /// Widgets that have content of their own implement it (e.g. `Text`).
    /// A widget that contains other widgets can implement it to replace
    /// the size hints that follow from them.
    /// `#[derive(Widget)]` returns the widget if the struct has
    /// the `#[provide_extensions(WidgetWithSizeHint)]` attribute.
    fn as_widget_with_size_hint(&self) -> Option<&dyn WidgetWithSizeHint> {
        None
    }

    /// Returns this widget as an implementation of the `WidgetWithLayout` extension trait.
    ///
    /// Must return `Some(self)` if the widget implements the trait and `None` otherwise.
    /// Only widgets that change how the widgets they contain are arranged
    /// or that react to their size being chosen implement it.
    /// `#[derive(Widget)]` returns the widget if the struct has
    /// the `#[provide_extensions(WidgetWithLayout)]` attribute.
    fn as_widget_with_layout(&self) -> Option<&dyn WidgetWithLayout> {
        None
    }

    /// Returns this widget as an implementation of the `WidgetWithScrollRequests`
    /// extension trait.
    ///
    /// Must return `Some(self)` if the widget implements the trait and `None` otherwise.
    /// Only widgets that show a part of their content and can choose that part
    /// implement it (e.g. `ScrollArea`).
    /// `#[derive(Widget)]` returns the widget if the struct has
    /// the `#[provide_extensions(WidgetWithScrollRequests)]` attribute.
    fn as_widget_with_scroll_requests_mut(&mut self) -> Option<&mut dyn WidgetWithScrollRequests> {
        None
    }

    /// Returns this widget as an implementation of the `WidgetWithDraw` extension trait.
    ///
    /// Must return `Some(self)` if the widget implements the trait and `None` otherwise.
    /// Only widgets that draw content of their own implement it (e.g. `Text`).
    /// `#[derive(Widget)]` returns the widget if the struct has
    /// the `#[provide_extensions(WidgetWithDraw)]` attribute.
    fn as_widget_with_draw(&self) -> Option<&dyn WidgetWithDraw> {
        None
    }

    /// Returns this widget as an implementation of the `WidgetWithAccessibility`
    /// extension trait.
    ///
    /// Must return `Some(self)` if the widget implements the trait and `None` otherwise.
    /// Only widgets that are visible to assistive technologies implement it.
    fn as_widget_with_accessibility(&self) -> Option<&dyn WidgetWithAccessibility> {
        None
    }

    /// Returns this widget as an implementation of the `WidgetWithAccessibility`
    /// extension trait.
    ///
    /// Must return `Some(self)` if the widget implements the trait and `None` otherwise.
    fn as_widget_with_accessibility_mut(&mut self) -> Option<&mut dyn WidgetWithAccessibility> {
        None
    }

    /// Returns this widget as an implementation of the `MenuItem` extension trait.
    ///
    /// Must return `Some(self)` if the widget implements the trait and `None` otherwise.
    /// Only widgets that work as items of a menu implement it.
    fn as_menu_item(&self) -> Option<&dyn MenuItem> {
        None
    }

    /// Returns this widget as an implementation of the `MenuItem` extension trait.
    ///
    /// Must return `Some(self)` if the widget implements the trait and `None` otherwise.
    fn as_menu_item_mut(&mut self) -> Option<&mut dyn MenuItem> {
        None
    }

    /// Returns the state required for this trait.
    fn common(&self) -> &WidgetCommon;

    /// Returns the state required for this trait.
    fn common_mut(&mut self) -> &mut WidgetCommon;

    /// Sets whether the widget is enabled. A widget is enabled by default.
    ///
    /// `false` explicitly disables the widget. A disabled widget and all its descendants
    /// do not handle input events and are displayed with
    /// the `:disabled` pseudo-class. `true` means that the widget is not explicitly
    /// disabled: it's still disabled if any of its ancestors is.
    fn with_enabled(mut self, enabled: bool) -> Self
    where
        Self: Sized,
    {
        self.common_mut().set_enabled(enabled);
        self
    }

    /// Sets whether the widget is current: the one that its parent has chosen
    /// among its children, e.g. the highlighted item of a menu. No widget is current
    /// by default.
    ///
    /// A current widget is displayed with the `:current` pseudo-class. When a widget
    /// becomes current, it receives the keyboard focus if it can receive it
    /// (see `FocusReason::Current`).
    ///
    /// A parent that only has a built widget of an unknown type (a `WidgetArc`)
    /// makes a copy of it with `Widget::clone_box`, changes the copy with
    /// `WidgetCommon::set_current` and returns it from `build`
    /// (see `WidgetBox::into_arc`).
    fn with_current(mut self, current: bool) -> Self
    where
        Self: Sized,
    {
        self.common_mut().set_current(current);
        self
    }

    /// Sets the key of the widget. The key defines the correspondence between the widgets
    /// when the `build()` output of the parent changes. The widgets with the same keys
    /// are kept, so they retain their full state. Widgets with keys that are no longer present
    /// are deleted. The keys of the children of a widget must be unique.
    ///
    /// If the number or order of the widget's children returned from the output
    /// of your `build()` function changes over time, assign a stable key to each
    /// of the widgets to reduce the cost of the update and ensure that the widgets
    /// don't lose their state. It's recommended to assign the key in accordance
    /// with the semantics of the widget.
    /// For example, in forms, you can use the field names ("username", "password").
    /// In a list of users, use the user ID or another unique identifier as the key.
    ///
    /// You may omit the keys in cases where the set of the children is static.
    /// Widgets without an explicit key get an auto key based on the insertion order.
    ///
    /// The key doesn't affect the order of the children: they are in the order
    /// in which they were added. If you need to change the ordering of the children
    /// without changing the order in which you add them,
    /// use [`with_sorting_key`](Self::with_sorting_key).
    fn with_key(mut self, key: impl Into<Key>) -> Self
    where
        Self: Sized,
    {
        self.common_mut().set_key(Some(key.into()));
        self
    }

    /// Sets the sorting key of the widget. A widget has no sorting key by default.
    ///
    /// The children of a widget are ordered by their sorting keys, and the children
    /// with the same sorting key are in the order in which they were added.
    /// The children without a sorting key go first. This is the order in which
    /// the widgets are arranged, drawn, receive the keyboard focus and are presented
    /// to assistive technologies.
    ///
    /// Unlike a change of the key, a change of the sorting key or of the order
    /// in which the children are added keeps the persistent widget with its state:
    /// the widget is only moved among the children of its parent.
    fn with_sorting_key(mut self, key: impl Into<Key>) -> Self
    where
        Self: Sized,
    {
        self.common_mut().set_sorting_key(Some(key.into()));
        self
    }

    /// Attaches a reference to the widget: whoever has a copy of the reference
    /// can refer to this widget, e.g. send a call to it
    /// (see `SystemContext::call_widget`). See `WidgetRef`.
    ///
    /// It can be used multiple times to attach multiple references.
    fn with_ref(mut self, widget_ref: WidgetRef<Self>) -> Self
    where
        Self: Sized,
    {
        self.common_mut().add_ref(widget_ref.into());
        self
    }

    /// Attaches a reference that doesn't know the type of the widget.
    /// See `with_ref` and `DynWidgetRef`.
    fn with_dyn_ref(mut self, widget_ref: DynWidgetRef) -> Self
    where
        Self: Sized,
    {
        self.common_mut().add_ref(widget_ref);
        self
    }

    /// Erases the type of the widget, producing a persistent, mutable widget.
    fn boxed(self) -> WidgetBox
    where
        Self: Sized,
    {
        WidgetBox(Box::new(self))
    }

    /// Erases the type of the widget, producing a built, immutable widget.
    fn arc(self) -> WidgetArc
    where
        Self: Sized,
    {
        WidgetArc(Arc::new(self))
    }
}

impl dyn Widget {
    /// Returns `true` if the widget has type `W`.
    pub fn is<W: Widget>(&self) -> bool {
        let any: &dyn Any = self;
        any.is::<W>()
    }

    pub fn downcast_ref<W: Widget>(&self) -> Option<&W> {
        let any: &dyn Any = self;
        any.downcast_ref()
    }

    pub fn downcast_mut<W: Widget>(&mut self) -> Option<&mut W> {
        let any: &mut dyn Any = self;
        any.downcast_mut()
    }
}

/// Returns the last segment of the path of a type, without generic arguments.
fn type_tag(type_name: &'static str) -> &'static str {
    let without_arguments = type_name.split('<').next().unwrap_or(type_name);
    without_arguments
        .rsplit("::")
        .next()
        .unwrap_or(without_arguments)
}

/// Sets `current` to `new` if they differ.
/// Returns `UpdateFlags::data_modified` if `current` was modified.
///
/// This is a helper for implementing `Widget::update` for a field
/// that the output of `build` depends on.
pub fn update_field<T: Clone + PartialEq>(current: &mut T, new: &T) -> UpdateFlags {
    if current == new {
        return UpdateFlags::empty();
    }
    current.clone_from(new);
    UpdateFlags::data_modified
}

/// Error of `Widget::update`: the new widget has a different type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TypeMismatch;

impl Display for TypeMismatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("widget type mismatch")
    }
}

impl Error for TypeMismatch {}

/// A persistent widget of any type: owned and mutable.
///
/// This is how widgets are stored in the persistent tree.
/// Cloning creates an independent copy of the widget.
pub struct WidgetBox(Box<dyn Widget>);

impl WidgetBox {
    /// Converts the widget into a built, immutable widget.
    ///
    /// Together with `Widget::clone_box`, this allows `build` to return a changed copy
    /// of a built widget of an unknown type.
    pub fn into_arc(self) -> WidgetArc {
        WidgetArc(Arc::from(self.0))
    }
}

impl Deref for WidgetBox {
    type Target = dyn Widget;

    fn deref(&self) -> &Self::Target {
        &*self.0
    }
}

impl DerefMut for WidgetBox {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut *self.0
    }
}

impl Clone for WidgetBox {
    fn clone(&self) -> Self {
        self.0.clone_box()
    }
}

impl Debug for WidgetBox {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// A built widget of any type: shared and immutable.
///
/// This is what `Build::build` returns (see `BuildOutput`) and what container widgets
/// store as their children.
/// Cloning is cheap: the copies refer to the same widget.
#[derive(Clone)]
pub struct WidgetArc(Arc<dyn Widget>);

impl WidgetArc {
    /// Returns `true` if `self` and `other` refer to the same widget,
    /// i.e. one of them is a clone of the other.
    pub fn ptr_eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Deref for WidgetArc {
    type Target = dyn Widget;

    fn deref(&self) -> &Self::Target {
        &*self.0
    }
}

impl Debug for WidgetArc {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}
