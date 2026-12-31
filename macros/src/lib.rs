use {
    proc_macro::TokenStream,
    quote::quote,
    syn::{Error, Ident, ItemFn, parse_macro_input},
};

mod widget;

#[cfg(test)]
mod test_utils;

#[proc_macro_attribute]
pub fn test(_attr: TokenStream, item: TokenStream) -> TokenStream {
    let func = parse_macro_input!(item as ItemFn);
    let ident = &func.sig.ident;
    let ident_str = ident.to_string();
    let register_ident = Ident::new(&format!("__register_{}", ident), ident.span());

    let q = quote! {
        // Safety: `add_test()` doesn't do anything that's
        // problematic before `main`.
        #[::widgem_tester::__ctor::ctor(unsafe, crate_path = ::widgem_tester::__ctor)]
        fn #register_ident() {
            ::widgem_tester::add_test(
                ::widgem_tester::test_name_from_module_path(module_path!(), #ident_str),
                #ident,
            );
        }

        #func
    };
    q.into()
}

/// Generates the boilerplate of a declarative widget: the `new` function,
/// property getters and setters, event methods and the implementation of the `Widget` trait
/// (`update`, `clone_box`, `common` and `common_mut`).
/// Nothing else is implemented unless an attribute requests it (see "Extensions").
///
/// The type must be a struct with named fields. It must implement
/// `Debug`, `Clone` and `Build` (`Build::build` is the part of a widget
/// that is always written by hand).
///
/// `Debug` should be derived with `derive_more::Debug`, and the fields that have
/// nothing to show (`EventEmitter`, `MouseEvents`, `KeyEvents`, `MenuItemEvents`)
/// or that the widget cannot read (`Style`, `Accessibility`, `WidgetCommon`)
/// should be marked with `#[debug(skip)]`.
///
/// # Style
///
/// `#[style_computer(path)]` on the struct specifies the function returned by
/// `Widget::style_computer`: a path to a `StyleComputer`,
/// e.g. `#[style_computer(TextStyle::compute)]`. Without the attribute the widget
/// only has the inherited style.
///
/// # Constructor
///
/// `#[skip(new)]` on the struct skips the generation of the `new` function,
/// so it can be written by hand. It's useful if the arguments must be validated,
/// or if the default value of a property depends on them.
/// `#[property(default = expr)]` cannot be used in such a struct:
/// `new` must set the default values.
///
/// # Update
///
/// `#[custom_update(path)]` on the struct specifies a function that implements
/// `Widget::update`, e.g. `#[custom_update(Self::update_fields)]`. It has the same arguments
/// and the same return type as `Widget::update`. The function must update all fields
/// that the generated implementation would update (see "Fields"): nothing is generated for them.
/// It's useful if the values of some properties depend on each other.
///
/// # Extensions
///
/// Widget extension traits are only supported by the widget if an attribute enables them.
/// `Widget` has methods that return the widget as an implementation of each trait
/// (e.g. `as_widget_with_key_events` and `as_widget_with_key_events_mut`).
/// All attributes described here implement these methods for the traits they enable.
/// The traits that only have builder methods (e.g. `WidgetWithItemStyle`)
/// don't have methods of `Widget`.
///
/// Some of the traits require state (e.g. `KeyEvents` for `WidgetWithKeyEvents`) and access it
/// with `AsRef` and `AsMut`.
///
/// Attributes of the struct:
///
/// - `#[derive_extensions(WidgetWithKeyEvents, WidgetWithMouseEvents)]`
///   also implements the listed traits. If a trait requires state,
///   `AsRef` and `AsMut` must be implemented by hand.
/// - `#[provide_extensions(WidgetWithKeyEvents, WidgetWithMouseEvents)]`
///   doesn't implement anything else. The listed traits must be implemented by hand,
///   as well as `AsRef` and `AsMut` if a trait requires state.
///
/// Attributes of a field that stores the state required for a trait.
/// The trait is determined by the type of the field:
///
/// - `#[derive_extension]` also implements the trait, `AsRef` and `AsMut`.
/// - `#[provide_extension]` also implements `AsRef` and `AsMut`. The trait must be
///   implemented by hand, which allows to override its provided functions.
///
/// | Trait                      | State            | Can be derived |
/// |----------------------------|------------------|----------------|
/// | `WidgetWithMouseEvents`    | `MouseEvents`    | yes            |
/// | `WidgetWithKeyEvents`      | `KeyEvents`      | yes            |
/// | `WidgetWithStyle`          | `Style`          | yes            |
/// | `WidgetWithAccessibility`  | `Accessibility`  | no             |
/// | `MenuItem`                 | `MenuItemEvents` | yes            |
/// | `WidgetWithSizeHint`       |                  | no             |
/// | `WidgetWithLayout`         |                  | no             |
/// | `WidgetWithScrollRequests` |                  | no             |
/// | `WidgetWithDraw`           |                  | no             |
/// | `WidgetWithItemStyle`      |                  | yes            |
/// | `WidgetWithBackground`     |                  | yes            |
/// | `WidgetWithLayoutStyle`    |                  | yes            |
///
/// A trait that cannot be derived has functions that the widget must provide.
/// Each trait can only be enabled once.
///
/// `WidgetWithItemStyle`, `WidgetWithBackground` and `WidgetWithLayoutStyle` set CSS properties
/// that are only supported by some widgets. They are based on `WidgetWithStyle`,
/// so it must be implemented as well. They can only be listed in `#[derive_extensions(..)]`.
///
/// # Fields
///
/// Each field is one of the following:
///
/// - **Property**: a field of type `Property<T>` or `ObservableProperty<T>`.
///   `ObservableProperty` is for the properties that can be changed by the user.
///   A property has a getter. `update` updates it (see `Property::update`
///   and `ObservableProperty::update`); `T` must implement `Clone` and `PartialEq`.
///   - The getter has the name of the field. `<name>` in the names of the other methods
///     of the property is the name of the field without the `is_` prefix: a field named
///     `is_checked` has `is_checked`, `with_checked`, `bind_checked`, `on_checked_changed`
///     and `on_checked_change_requested` methods. Name a `bool` property with the `is_` prefix.
///   - A **required** property is marked with `#[property(required)]`.
///     It is an argument of `new` (in the order of the fields).
///     A required `ObservableProperty` is always bound: its argument is a `Bind`
///     (see `bind!`), and the first argument of `new` is the `BuildContext`
///     of the widget being built. It has no `bind_<name>` method.
///   - Any other property is **optional**. It has a `with_<name>` builder method
///     that specifies the value. The initial value is `T::default()`, or `expr`
///     if the field is marked with `#[property(default = expr)]`.
///     `#[property(skip_builder)]` skips the generation of the `with_<name>` method,
///     so it can be written by hand, e.g. to validate the value.
///   - An `ObservableProperty` also has `on_<name>_changed` and `on_<name>_change_requested`
///     builder methods that register handlers of its events, and, if it's optional,
///     a `bind_<name>` builder method that binds it to a place in the widget being built
///     (see `bind!`).
///     `#[property(skip_builder)]` also skips the generation of `bind_<name>`.
/// - **Event**: a field of type `EventEmitter<E>`.
///   It has an `on_<name>` builder method that registers a handler and
///   a `forward_<name>` function that returns a handler emitting the same event
///   of this widget, for passing an event of a child on.
///   `update` replaces the handlers.
/// - **State required for a widget extension trait**: a field of type `MouseEvents`,
///   `KeyEvents`, `Style`, `Accessibility` or `MenuItemEvents`. It must be marked with `#[derive_extension]`
///   or `#[provide_extension]`, or the trait must be listed in an attribute of the struct
///   (see "Extensions"). `update` replaces the handlers, the focusable setting
///   of `KeyEvents` and the content of `Style` and `Accessibility`;
///   a change is reported as `UpdateFlags::style_modified` for `Style`
///   and as `UpdateFlags::accessibility_modified` for `Accessibility`.
///   A widget cannot have more than one field of each of these types.
/// - **State required for the `Widget` trait**: a field of type `WidgetCommon`.
///   Every widget must have exactly one. `Widget::common` and `Widget::common_mut`
///   return the field. `update` replaces it; a change is reported
///   as `UpdateFlags::style_modified`, or as `UpdateFlags::refs_modified`
///   for the references attached to the widget.
/// - **Hidden state**: any other field.
///   It is initialized with `Default::default()` and gets no methods.
///   `update` retains it.
///   A hidden field of type `WidgetRef` or `DynWidgetRef` is a reference with an id
///   that stays the same for as long as the persistent widget exists.
///
/// A hidden field of type `bool` and a property of type `bool` can be marked with
/// `#[pseudoclass(active)]`, `#[pseudoclass(checked)]` or `#[pseudoclass(selected)]`:
/// `Widget::pseudoclasses` then reports the `:active`, the `:checked` or the `:selected`
/// pseudo-class while the value is `true`.
/// When `update` changes the value of such a property, it also reports
/// `UpdateFlags::style_modified`, so the style of the widget is calculated again.
///
/// Documentation comments of a field are copied to its getter,
/// `with_<name>` and `on_<name>` methods. `on_<name>_changed` and
/// `on_<name>_change_requested` have their own documentation.
///
/// # Signatures
///
/// The types of arguments and getters are chosen by the type `T` of the property
/// as it is written in the struct:
///
/// | `T`                     | Argument                     | Getter         |
/// |-------------------------|------------------------------|----------------|
/// | `String`                | `impl Into<String>`          | `&str`         |
/// | `bool`, `char`, numbers | `T`                          | `T`            |
/// | `Option<String>`        | `with_`: `impl Into<String>` | `Option<&str>` |
/// | `Option<U>`             | `with_`: `U`                 | `Option<&U>`   |
/// | other                   | `T`                          | `&T`           |
///
/// A `with_` method of an `Option` property takes the inner value and wraps it in `Some`.
/// `new` takes a required `Option` property as is.
///
/// For a type that implements `Copy`, `#[property(copy)]`
/// makes the getter return `T` (or `Option<U>`) by value.
///
/// # Example
///
/// ```ignore
/// #[derive(derive_more::Debug, Clone, Widget)]
/// #[derive_extensions(WidgetWithItemStyle, WidgetWithBackground)]
/// pub struct Button {
///     #[property(required)]
///     text: Property<String>,
///     icon: Property<Option<String>>,
///     #[pseudoclass(checked)]
///     is_checked: ObservableProperty<bool>,
///     #[property(default = true)]
///     is_visible: Property<bool>,
///     #[debug(skip)]
///     triggered: EventEmitter<()>,
///     #[pseudoclass(active)]
///     is_active: bool,
///     #[derive_extension]
///     #[debug(skip)]
///     style: Style,
///     #[provide_extension]
///     #[debug(skip)]
///     key_events: KeyEvents,
///     #[debug(skip)]
///     common: WidgetCommon,
/// }
///
/// impl WidgetWithKeyEvents for Button {
///     fn keyboard_input(&mut self, event: Event<'_, KeyboardInput>) -> anyhow::Result<bool> {
///         // ...
///     }
/// }
///
/// impl Build for Button {
///     fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
///         // ...
///     }
/// }
/// ```
#[proc_macro_derive(
    Widget,
    attributes(
        style_computer,
        custom_update,
        skip,
        derive_extensions,
        provide_extensions,
        property,
        pseudoclass,
        derive_extension,
        provide_extension
    )
)]
pub fn derive_widget(input: TokenStream) -> TokenStream {
    widget::expand(input.into())
        .unwrap_or_else(Error::into_compile_error)
        .into()
}
