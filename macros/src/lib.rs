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
/// # Style
///
/// `#[style_computer(path)]` on the struct specifies the function returned by
/// `Widget::style_computer`: a path to a `StyleComputer`,
/// e.g. `#[style_computer(TextStyle::compute)]`. Without the attribute the widget
/// only has the inherited style.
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
/// | Trait                     | State           | Can be derived |
/// |---------------------------|-----------------|----------------|
/// | `WidgetWithMouseEvents`   | `MouseEvents`   | yes            |
/// | `WidgetWithKeyEvents`     | `KeyEvents`     | yes            |
/// | `WidgetWithStyle`         | `Style`         | yes            |
/// | `WidgetWithAccessibility` | `Accessibility` | no             |
/// | `WidgetWithSizeHint`      |                 | no             |
/// | `WidgetWithLayout`        |                 | no             |
/// | `WidgetWithDraw`          |                 | no             |
/// | `WidgetWithItemStyle`     |                 | yes            |
/// | `WidgetWithBackground`    |                 | yes            |
/// | `WidgetWithLayoutStyle`   |                 | yes            |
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
/// - **Required property**: a field marked with `#[required]`.
///   It is an argument of `new` (in the order of the fields) and has a getter.
///   `update` overwrites it; its type must implement `Clone` and `PartialEq`.
/// - **Optional property**: a field of type `Property<T>`.
///   It has a getter and a `with_<name>` builder method that specifies the value.
///   The initial value is `T::default()`, or `expr` if the field is marked with
///   `#[property(default = expr)]`. `update` reconciles it;
///   `T` must implement `Clone` and `PartialEq`.
/// - **Event**: a field of type `EventEmitter<E>`.
///   It has an `on_<name>` builder method that registers a handler and
///   a `forward_<name>` function that returns a handler emitting the same event
///   of this widget, for passing an event of a child on.
///   `update` replaces the handlers.
/// - **State required for a widget extension trait**: a field of type `MouseEvents`,
///   `KeyEvents`, `Style` or `Accessibility`. It must be marked with `#[derive_extension]`
///   or `#[provide_extension]`, or the trait must be listed in an attribute of the struct
///   (see "Extensions"). `update` replaces the handlers, the focusable setting
///   of `KeyEvents` and the content of `Style` and `Accessibility`;
///   a change is reported as `UpdateFlags::style_modified` for `Style`
///   and as `UpdateFlags::accessibility_modified` for `Accessibility`.
///   A widget cannot have more than one field of each of these types.
/// - **State required for the `Widget` trait**: a field of type `WidgetCommon`.
///   Every widget must have exactly one. `Widget::common` and `Widget::common_mut`
///   return the field. `update` replaces it; a change is reported
///   as `UpdateFlags::style_modified`.
/// - **Hidden state**: a field marked with `#[hidden]`.
///   It is initialized with `Default::default()` and gets no methods.
///   `update` retains it. A hidden field of type `bool` can also be marked with
///   `#[pseudoclass(active)]`: `Widget::pseudoclasses` then reports the `:active`
///   pseudo-class while the field is `true`.
///
/// Any other field is an error: it must be marked with `#[required]` or `#[hidden]`.
///
/// Documentation comments of a field are copied to its getter,
/// `with_<name>` and `on_<name>` methods.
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
/// For a type that implements `Copy`, `#[required(copy)]` or `#[property(copy)]`
/// makes the getter return `T` (or `Option<U>`) by value.
///
/// # Example
///
/// ```ignore
/// #[derive(Debug, Clone, Widget)]
/// #[derive_extensions(WidgetWithItemStyle, WidgetWithBackground)]
/// pub struct Button {
///     #[required]
///     text: String,
///     icon: Property<Option<String>>,
///     #[property(default = true)]
///     visible: Property<bool>,
///     triggered: EventEmitter<()>,
///     #[hidden]
///     #[pseudoclass(active)]
///     is_active: bool,
///     #[derive_extension]
///     style: Style,
///     #[provide_extension]
///     key_events: KeyEvents,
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
        derive_extensions,
        provide_extensions,
        required,
        hidden,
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
