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
/// property getters and setters, event methods, the implementation of the `Widget` trait
/// (`update`, `clone_box`, `common` and `common_mut`) and the implementations
/// of widget extension traits.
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
/// `#[extensions(..)]` on the struct lists the widget extension traits without
/// required state that are implemented for the widget by hand,
/// e.g. `#[extensions(WidgetWithSizeHint)]`. The corresponding method of `Widget`
/// (`as_widget_with_size_hint`) returns the widget. `WidgetWithSizeHint`
/// and `WidgetWithDraw` are such traits.
///
/// An extension trait with required state (described below) can be listed too,
/// e.g. `#[extensions(WidgetWithMouseEvents)]`. Then the trait is implemented
/// for the widget by hand, which allows to override its provided functions,
/// and everything else is still generated.
/// `WidgetWithAccessibility` has functions that the widget must provide,
/// so it's always listed and implemented by hand.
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
///   `KeyEvents` or `Style`. The widget implements the corresponding extension trait
///   (`WidgetWithMouseEvents`, `WidgetWithKeyEvents` or `WidgetWithStyle`),
///   which provides builder methods (`on_mouse_input`; `on_keyboard_input` and
///   `with_focusable`; or `with_class`, `with_style` and the methods that set
///   inherited CSS properties, like `with_color`). The corresponding method of `Widget`
///   (`as_widget_with_mouse_events`, `as_widget_with_key_events` or `as_widget_with_style`)
///   returns the widget. `update` replaces the handlers, the focusable setting
///   of `KeyEvents` and the content of `Style`;
///   a change of `Style` is reported as `UpdateFlags::style_modified`.
///   A widget with a `KeyEvents` field supports the keyboard focus
///   (see `WidgetWithKeyEvents`).
///   A widget cannot have more than one field of each of these types.
///   The traits that set other CSS properties (`WidgetWithItemStyle`,
///   `WidgetWithBackground`, `WidgetWithLayoutStyle`) are implemented by hand
///   for the widgets that support these properties.
/// - **State required for `WidgetWithAccessibility`**: a field of type `Accessibility`.
///   The struct must also have `#[extensions(WidgetWithAccessibility)]`, and the trait
///   is implemented by hand. `Widget::as_widget_with_accessibility` and
///   `Widget::as_widget_with_accessibility_mut` return the widget. `update` replaces
///   the field; a change is reported as `UpdateFlags::accessibility_modified`.
///   The field also holds the label slots of the widget (see `LabelSlot`), so the widget
///   gets `WidgetWithAccessibility::with_label`.
///   A widget cannot have more than one such field.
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
///     common: WidgetCommon,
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
    attributes(style_computer, extensions, required, hidden, property, pseudoclass)
)]
pub fn derive_widget(input: TokenStream) -> TokenStream {
    widget::expand(input.into())
        .unwrap_or_else(Error::into_compile_error)
        .into()
}
