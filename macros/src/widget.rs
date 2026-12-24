//! Implementation of `#[derive(Widget)]`.

use {
    proc_macro2::TokenStream,
    quote::{format_ident, quote},
    syn::{
        Attribute, Data, DeriveInput, Error, Expr, Field, Fields, GenericArgument, Ident, Meta,
        Path, PathArguments, Result, Token, Type, punctuated::Punctuated,
    },
};

#[cfg(test)]
mod tests;

/// Types whose values are passed and returned by value.
const PRIMITIVES: &[&str] = &[
    "bool", "char", "u8", "u16", "u32", "u64", "u128", "usize", "i8", "i16", "i32", "i64", "i128",
    "isize", "f32", "f64",
];

/// A widget extension trait.
struct ExtensionTrait {
    /// Name of the trait.
    trait_name: &'static str,
    /// Module of `::widgem::declarative` that contains the trait and its state.
    module: &'static str,
    /// Name of the type of the state required for the trait. The trait accesses the state
    /// with `AsRef` and `AsMut`. `None` if the trait has no required state.
    state_type: Option<&'static str>,
    /// Methods of `Widget` that return the widget as an implementation of the trait.
    /// Empty if the system doesn't need access to the implementation: the trait only
    /// has builder methods.
    cast_methods: &'static [CastMethod],
    /// Whether the implementation of the trait can be generated. It's not possible
    /// if the trait has functions that the widget must provide.
    is_derivable: bool,
}

/// A method of `Widget` that returns the widget as an implementation of an extension trait.
struct CastMethod {
    name: &'static str,
    /// Whether the method takes and returns a mutable reference.
    is_mut: bool,
}

const EXTENSION_TRAITS: &[ExtensionTrait] = &[
    ExtensionTrait {
        trait_name: "WidgetWithMouseEvents",
        module: "input",
        state_type: Some("MouseEvents"),
        cast_methods: &[
            CastMethod {
                name: "as_widget_with_mouse_events",
                is_mut: false,
            },
            CastMethod {
                name: "as_widget_with_mouse_events_mut",
                is_mut: true,
            },
        ],
        is_derivable: true,
    },
    ExtensionTrait {
        trait_name: "WidgetWithKeyEvents",
        module: "input",
        state_type: Some("KeyEvents"),
        cast_methods: &[
            CastMethod {
                name: "as_widget_with_key_events",
                is_mut: false,
            },
            CastMethod {
                name: "as_widget_with_key_events_mut",
                is_mut: true,
            },
        ],
        is_derivable: true,
    },
    ExtensionTrait {
        trait_name: "WidgetWithStyle",
        module: "style",
        state_type: Some("Style"),
        cast_methods: &[CastMethod {
            name: "as_widget_with_style",
            is_mut: false,
        }],
        is_derivable: true,
    },
    ExtensionTrait {
        trait_name: "WidgetWithAccessibility",
        module: "accessibility",
        state_type: Some("Accessibility"),
        cast_methods: &[
            CastMethod {
                name: "as_widget_with_accessibility",
                is_mut: false,
            },
            CastMethod {
                name: "as_widget_with_accessibility_mut",
                is_mut: true,
            },
        ],
        is_derivable: false,
    },
    ExtensionTrait {
        trait_name: "WidgetWithSizeHint",
        module: "layout",
        state_type: None,
        cast_methods: &[CastMethod {
            name: "as_widget_with_size_hint",
            is_mut: true,
        }],
        is_derivable: false,
    },
    ExtensionTrait {
        trait_name: "WidgetWithLayout",
        module: "layout",
        state_type: None,
        cast_methods: &[
            CastMethod {
                name: "as_widget_with_layout",
                is_mut: false,
            },
            CastMethod {
                name: "as_widget_with_layout_mut",
                is_mut: true,
            },
        ],
        is_derivable: false,
    },
    ExtensionTrait {
        trait_name: "WidgetWithDraw",
        module: "draw",
        state_type: None,
        cast_methods: &[CastMethod {
            name: "as_widget_with_draw",
            is_mut: true,
        }],
        is_derivable: false,
    },
    ExtensionTrait {
        trait_name: "WidgetWithItemStyle",
        module: "style",
        state_type: None,
        cast_methods: &[],
        is_derivable: true,
    },
    ExtensionTrait {
        trait_name: "WidgetWithBackground",
        module: "style",
        state_type: None,
        cast_methods: &[],
        is_derivable: true,
    },
    ExtensionTrait {
        trait_name: "WidgetWithLayoutStyle",
        module: "style",
        state_type: None,
        cast_methods: &[],
        is_derivable: true,
    },
];

/// Who implements an extension trait that is enabled by an attribute.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ExtensionMode {
    /// The implementation is generated (`#[derive_extensions(..)]`, `#[derive_extension]`).
    Derive,
    /// The implementation is written by hand (`#[provide_extensions(..)]`, `#[provide_extension]`).
    Provide,
}

/// An extension trait enabled by an attribute of the struct or of a field.
struct EnabledExtension {
    extension: &'static ExtensionTrait,
    mode: ExtensionMode,
}

/// Type of the state required for the `Widget` trait. Every widget must have a field
/// of this type.
const COMMON_TYPE: &str = "WidgetCommon";

/// Pseudo-classes that a widget can report with `#[pseudoclass(..)]`.
/// The other ones are determined by the system.
const WIDGET_PSEUDOCLASSES: &[&str] = &["active"];

/// Role of a field of a widget struct.
enum FieldKind {
    Required {
        copy: bool,
    },
    Optional {
        /// `T` in `Property<T>`.
        value_type: Type,
        default: Option<Expr>,
        copy: bool,
    },
    Hidden {
        /// Pseudo-class that the widget has while the field is `true`.
        pseudoclass: Option<Ident>,
    },
    Event {
        /// `E` in `EventEmitter<E>`.
        data_type: Type,
    },
    /// State required for a widget extension trait.
    State {
        extension: &'static ExtensionTrait,
        state_type: &'static str,
        /// Specified by `#[derive_extension]` or `#[provide_extension]`. `None` if the field has neither.
        mode: Option<ExtensionMode>,
    },
    /// State required for the `Widget` trait: the field of type `WidgetCommon`.
    Common,
}

struct WidgetField {
    ident: Ident,
    ty: Type,
    docs: Vec<Attribute>,
    kind: FieldKind,
}

/// Arguments of `#[required(..)]` and `#[property(..)]`.
#[derive(Default)]
struct PropertyArgs {
    copy: bool,
    default: Option<Expr>,
}

/// Shape of a property type that determines the signatures of the generated functions.
enum Shape<'a> {
    String,
    Primitive,
    /// `Option<String>`; contains the `String` type.
    OptionString(&'a Type),
    /// `Option<U>`; contains `U`.
    Option(&'a Type),
    Other,
}

/// Generates the code for `#[derive(Widget)]`.
pub fn expand(input: TokenStream) -> Result<TokenStream> {
    let input: DeriveInput = syn::parse2(input)?;
    let fields = match &input.data {
        Data::Struct(data) => match &data.fields {
            Fields::Named(fields) => fields
                .named
                .iter()
                .map(parse_field)
                .collect::<Result<Vec<_>>>()?,
            Fields::Unit => {
                return Err(Error::new_spanned(
                    &input.ident,
                    format!("a widget must have a field of type `{COMMON_TYPE}`"),
                ));
            }
            Fields::Unnamed(_) => {
                return Err(Error::new_spanned(
                    &input.ident,
                    "`Widget` cannot be derived for tuple structs",
                ));
            }
        },
        Data::Enum(_) | Data::Union(_) => {
            return Err(Error::new_spanned(
                &input.ident,
                "`Widget` can only be derived for structs",
            ));
        }
    };

    let style_computer = parse_style_computer(&input.attrs)?;
    let mut extensions = parse_extensions(&input.attrs)?;
    let root = quote! { ::widgem::declarative };
    let name = &input.ident;
    let (impl_generics, type_generics, where_clause) = input.generics.split_for_impl();

    let mut new_args = Vec::new();
    let mut new_fields = Vec::new();
    let mut methods = Vec::new();
    let mut update_patterns = Vec::new();
    // Expressions that update a field and return `UpdateFlags`.
    let mut updates = Vec::new();
    let mut widget_methods = Vec::new();
    let mut state_types = Vec::new();
    let mut extension_impls = Vec::new();
    let mut pseudoclasses = Vec::new();
    let mut has_common = false;

    for field in &fields {
        let WidgetField {
            ident,
            ty,
            docs,
            kind,
        } = field;
        let new_value = format_ident!("__new_{}", ident);
        match kind {
            FieldKind::Required { copy } => {
                let shape = Shape::of(ty);
                if let Shape::String = shape {
                    new_args.push(quote! { #ident: impl ::core::convert::Into<#ty> });
                    new_fields.push(quote! { #ident: ::core::convert::Into::into(#ident) });
                } else {
                    new_args.push(quote! { #ident: #ty });
                    new_fields.push(quote! { #ident });
                }
                let (return_type, body) = getter(
                    &shape,
                    ty,
                    *copy,
                    quote! { &self.#ident },
                    quote! { self.#ident },
                    quote! { self.#ident },
                );
                methods.push(quote! {
                    #(#docs)*
                    pub fn #ident(&self) -> #return_type {
                        #body
                    }
                });
                update_patterns.push(quote! { #ident: #new_value });
                updates.push(quote! {
                    #root::widget::update_field(&mut self.#ident, #new_value)
                });
            }
            FieldKind::Optional {
                value_type,
                default,
                copy,
            } => {
                let shape = Shape::of(value_type);
                new_fields.push(match default {
                    Some(default) => quote! {
                        #ident: #root::property::Property::unspecified(#default)
                    },
                    None => quote! { #ident: ::core::default::Default::default() },
                });
                let (return_type, body) = getter(
                    &shape,
                    value_type,
                    *copy,
                    quote! { self.#ident.get() },
                    quote! { *self.#ident.get() },
                    quote! { self.#ident.get() },
                );
                let (arg_type, value) = match &shape {
                    Shape::String => (
                        quote! { impl ::core::convert::Into<#value_type> },
                        quote! { ::core::convert::Into::into(#ident) },
                    ),
                    Shape::OptionString(string) => (
                        quote! { impl ::core::convert::Into<#string> },
                        quote! {
                            ::core::option::Option::Some(::core::convert::Into::into(#ident))
                        },
                    ),
                    Shape::Option(inner) => (
                        quote! { #inner },
                        quote! { ::core::option::Option::Some(#ident) },
                    ),
                    Shape::Primitive | Shape::Other => (quote! { #value_type }, quote! { #ident }),
                };
                let setter = format_ident!("with_{}", ident);
                methods.push(quote! {
                    #(#docs)*
                    pub fn #ident(&self) -> #return_type {
                        #body
                    }

                    #(#docs)*
                    pub fn #setter(mut self, #ident: #arg_type) -> Self {
                        self.#ident = #root::property::Property::specified(#value);
                        self
                    }
                });
                update_patterns.push(quote! { #ident: #new_value });
                updates.push(quote! {
                    self.#ident.reconcile(::core::clone::Clone::clone(#new_value))
                });
            }
            FieldKind::Hidden { pseudoclass } => {
                new_fields.push(quote! { #ident: ::core::default::Default::default() });
                update_patterns.push(quote! { #ident: _ });
                if let Some(pseudoclass) = pseudoclass {
                    let constant = format_ident!("{}", pseudoclass.to_string().to_uppercase());
                    pseudoclasses.push(quote! {
                        result.set(#root::style::PseudoClasses::#constant, self.#ident);
                    });
                }
            }
            FieldKind::Event { data_type } => {
                new_fields.push(quote! { #ident: #root::event::EventEmitter::new() });
                let on = format_ident!("on_{}", ident);
                let forward = format_ident!("forward_{}", ident);
                let forward_doc = format!(
                    "Returns a handler that emits `{ident}` of this widget with the same data."
                );
                methods.push(quote! {
                    #(#docs)*
                    pub fn #on<__W: #root::widget::Widget>(
                        mut self,
                        ctx: &#root::build_context::BuildContext<'_>,
                        handler: impl #root::event::Handler<__W, #data_type>,
                    ) -> Self {
                        self.#ident.add_handler(ctx, handler);
                        self
                    }

                    #[doc = #forward_doc]
                    pub fn #forward() -> impl #root::event::Handler<Self, #data_type> {
                        |this: &mut Self, event: #root::event::Event<'_, #data_type>| {
                            this.#ident.emit(event.into_data());
                            ::core::result::Result::Ok(())
                        }
                    }
                });
                update_patterns.push(quote! { #ident: #new_value });
                updates.push(quote! { self.#ident.update(#new_value) });
            }
            FieldKind::State {
                extension,
                state_type,
                mode,
            } => {
                if state_types.contains(state_type) {
                    return Err(Error::new_spanned(
                        ident,
                        format!("a widget cannot have more than one `{state_type}` field"),
                    ));
                }
                state_types.push(*state_type);
                if let Some(mode) = mode {
                    enable_extension(&mut extensions, extension, *mode, ident)?;
                    let module = format_ident!("{}", extension.module);
                    let state_type = format_ident!("{}", state_type);
                    extension_impls.push(quote! {
                        impl #impl_generics ::core::convert::AsRef<#root::#module::#state_type>
                            for #name #type_generics #where_clause
                        {
                            fn as_ref(&self) -> &#root::#module::#state_type {
                                &self.#ident
                            }
                        }

                        impl #impl_generics ::core::convert::AsMut<#root::#module::#state_type>
                            for #name #type_generics #where_clause
                        {
                            fn as_mut(&mut self) -> &mut #root::#module::#state_type {
                                &mut self.#ident
                            }
                        }
                    });
                } else if !is_enabled(&extensions, extension) {
                    let trait_name = extension.trait_name;
                    return Err(Error::new_spanned(
                        ident,
                        format!(
                            "a `{state_type}` field must be annotated with `#[derive_extension]` or \
                             `#[provide_extension]`, or `{trait_name}` must be listed in \
                             `#[derive_extensions(..)]` or `#[provide_extensions(..)]` \
                             of the struct"
                        ),
                    ));
                }
                new_fields.push(quote! { #ident: ::core::default::Default::default() });
                update_patterns.push(quote! { #ident: #new_value });
                updates.push(quote! { self.#ident.update(#new_value) });
            }
            FieldKind::Common => {
                if has_common {
                    return Err(Error::new_spanned(
                        ident,
                        format!("a widget cannot have more than one `{COMMON_TYPE}` field"),
                    ));
                }
                has_common = true;
                new_fields.push(quote! { #ident: ::core::default::Default::default() });
                widget_methods.push(quote! {
                    fn common(&self) -> &#root::widget::WidgetCommon {
                        &self.#ident
                    }

                    fn common_mut(&mut self) -> &mut #root::widget::WidgetCommon {
                        &mut self.#ident
                    }
                });
                update_patterns.push(quote! { #ident: #new_value });
                updates.push(quote! { self.#ident.update(#new_value) });
            }
        }
    }

    if !has_common {
        return Err(Error::new_spanned(
            &input.ident,
            format!("a widget must have a field of type `{COMMON_TYPE}`"),
        ));
    }
    if let Some(style_computer) = style_computer {
        widget_methods.push(quote! {
            fn style_computer(&self) -> ::core::option::Option<#root::style::StyleComputer> {
                ::core::option::Option::Some(#style_computer)
            }
        });
    }
    for EnabledExtension { extension, mode } in &extensions {
        let module = format_ident!("{}", extension.module);
        let trait_name = format_ident!("{}", extension.trait_name);
        for method in extension.cast_methods {
            let method_name = format_ident!("{}", method.name);
            let reference = if method.is_mut {
                quote! { &mut }
            } else {
                quote! { & }
            };
            widget_methods.push(quote! {
                fn #method_name(#reference self)
                    -> ::core::option::Option<#reference dyn #root::#module::#trait_name>
                {
                    ::core::option::Option::Some(self)
                }
            });
        }
        if *mode == ExtensionMode::Derive {
            extension_impls.push(quote! {
                impl #impl_generics #root::#module::#trait_name
                    for #name #type_generics #where_clause {}
            });
        }
    }
    if !pseudoclasses.is_empty() {
        widget_methods.push(quote! {
            fn pseudoclasses(&self) -> #root::style::PseudoClasses {
                let mut result = #root::style::PseudoClasses::empty();
                #(#pseudoclasses)*
                result
            }
        });
    }

    let new_doc = format!("Creates a new `{name}`.");
    Ok(quote! {
        #[allow(dead_code)]
        impl #impl_generics #name #type_generics #where_clause {
            #[doc = #new_doc]
            pub fn new(#(#new_args),*) -> Self {
                Self { #(#new_fields),* }
            }

            #(#methods)*
        }

        impl #impl_generics #root::widget::Widget for #name #type_generics #where_clause {
            fn update(
                &mut self,
                new: &dyn #root::widget::Widget,
                _event: #root::event::Event<'_, ()>,
            ) -> ::core::result::Result<
                #root::widget::UpdateFlags,
                #root::widget::TypeMismatch,
            > {
                let Self { #(#update_patterns),* } = new
                    .downcast_ref::<Self>()
                    .ok_or(#root::widget::TypeMismatch)?;
                let mut flags = #root::widget::UpdateFlags::empty();
                #(flags |= #updates;)*
                ::core::result::Result::Ok(flags)
            }

            fn clone_box(&self) -> #root::widget::WidgetBox {
                #root::widget::Widget::boxed(::core::clone::Clone::clone(self))
            }

            #(#widget_methods)*
        }

        #(#extension_impls)*
    })
}

/// Returns the function specified in the `#[style_computer(..)]` attribute of the struct.
fn parse_style_computer(attrs: &[Attribute]) -> Result<Option<Path>> {
    let mut style_computer = None;
    for attr in attrs {
        if !attr.path().is_ident("style_computer") {
            continue;
        }
        if style_computer.is_some() {
            return Err(Error::new_spanned(attr, "duplicate `#[style_computer]`"));
        }
        style_computer = Some(attr.parse_args()?);
    }
    Ok(style_computer)
}

/// Returns the traits listed in the `#[derive_extensions(..)]` and
/// `#[provide_extensions(..)]` attributes of the struct.
fn parse_extensions(attrs: &[Attribute]) -> Result<Vec<EnabledExtension>> {
    let mut extensions = Vec::new();
    for attr in attrs {
        let mode = if attr.path().is_ident("derive_extensions") {
            ExtensionMode::Derive
        } else if attr.path().is_ident("provide_extensions") {
            ExtensionMode::Provide
        } else {
            continue;
        };
        let names = attr.parse_args_with(Punctuated::<Ident, Token![,]>::parse_terminated)?;
        for name in names {
            let extension = EXTENSION_TRAITS
                .iter()
                .find(|extension| name == extension.trait_name);
            let Some(extension) = extension else {
                let supported: Vec<&str> = EXTENSION_TRAITS
                    .iter()
                    .map(|extension| extension.trait_name)
                    .collect();
                return Err(Error::new_spanned(
                    &name,
                    format!(
                        "unknown extension `{name}` (supported: `{}`)",
                        supported.join("`, `")
                    ),
                ));
            };
            enable_extension(&mut extensions, extension, mode, &name)?;
        }
    }
    Ok(extensions)
}

/// Adds an extension trait to `extensions`. `source` is the part of the input
/// that enables the trait; errors refer to it.
fn enable_extension(
    extensions: &mut Vec<EnabledExtension>,
    extension: &'static ExtensionTrait,
    mode: ExtensionMode,
    source: &Ident,
) -> Result<()> {
    let trait_name = extension.trait_name;
    if is_enabled(extensions, extension) {
        return Err(Error::new_spanned(
            source,
            format!("duplicate extension `{trait_name}`"),
        ));
    }
    if mode == ExtensionMode::Derive && !extension.is_derivable {
        let alternative = if extension.state_type.is_some() {
            format!("`#[provide_extension]` or `#[provide_extensions({trait_name})]`")
        } else {
            format!("`#[provide_extensions({trait_name})]`")
        };
        return Err(Error::new_spanned(
            source,
            format!(
                "`{trait_name}` cannot be derived because it has required functions: \
                 use {alternative} and implement the trait by hand"
            ),
        ));
    }
    if mode == ExtensionMode::Provide && extension.cast_methods.is_empty() {
        return Err(Error::new_spanned(
            source,
            format!(
                "`#[provide_extensions({trait_name})]` has no effect: \
                 use `#[derive_extensions({trait_name})]` or implement the trait by hand \
                 without an attribute"
            ),
        ));
    }
    extensions.push(EnabledExtension { extension, mode });
    Ok(())
}

fn is_enabled(extensions: &[EnabledExtension], extension: &ExtensionTrait) -> bool {
    extensions
        .iter()
        .any(|enabled| enabled.extension.trait_name == extension.trait_name)
}

/// Returns the return type and the body of a property getter.
///
/// `by_ref` is an expression of type `&T`, `by_value` is a place expression of type `T`,
/// `receiver` is an expression that can be used to call a `&self` method of `T`.
fn getter(
    shape: &Shape<'_>,
    ty: &Type,
    copy: bool,
    by_ref: TokenStream,
    by_value: TokenStream,
    receiver: TokenStream,
) -> (TokenStream, TokenStream) {
    match shape {
        Shape::String => (quote! { &str }, by_ref),
        Shape::Primitive => (quote! { #ty }, by_value),
        Shape::OptionString(_) => (
            quote! { ::core::option::Option<&str> },
            quote! { #receiver.as_deref() },
        ),
        Shape::Option(inner) => {
            if copy || is_primitive(inner) {
                (quote! { #ty }, by_value)
            } else {
                (
                    quote! { ::core::option::Option<&#inner> },
                    quote! { #receiver.as_ref() },
                )
            }
        }
        Shape::Other => {
            if copy {
                (quote! { #ty }, by_value)
            } else {
                (quote! { &#ty }, by_ref)
            }
        }
    }
}

impl<'a> Shape<'a> {
    fn of(ty: &'a Type) -> Self {
        if is_named(ty, "String") {
            Self::String
        } else if is_primitive(ty) {
            Self::Primitive
        } else if let Some(inner) = generic_argument(ty, "Option") {
            if is_named(inner, "String") {
                Self::OptionString(inner)
            } else {
                Self::Option(inner)
            }
        } else {
            Self::Other
        }
    }
}

fn parse_field(field: &Field) -> Result<WidgetField> {
    let ident = field.ident.clone().expect("named field has an ident");
    let mut required = None;
    let mut hidden = false;
    let mut property = None;
    let mut pseudoclass = None;
    let mut extension_mode = None;
    let mut docs = Vec::new();
    for attr in &field.attrs {
        let path = attr.path();
        if path.is_ident("doc") {
            docs.push(attr.clone());
        } else if path.is_ident("required") {
            if required.is_some() {
                return Err(Error::new_spanned(attr, "duplicate `#[required]`"));
            }
            let args = parse_property_args(attr)?;
            if let Some(default) = &args.default {
                return Err(Error::new_spanned(
                    default,
                    "a required property cannot have a default value",
                ));
            }
            required = Some(args);
        } else if path.is_ident("hidden") {
            if hidden {
                return Err(Error::new_spanned(attr, "duplicate `#[hidden]`"));
            }
            attr.meta.require_path_only()?;
            hidden = true;
        } else if path.is_ident("property") {
            if property.is_some() {
                return Err(Error::new_spanned(attr, "duplicate `#[property]`"));
            }
            property = Some((attr, parse_property_args(attr)?));
        } else if path.is_ident("pseudoclass") {
            if pseudoclass.is_some() {
                return Err(Error::new_spanned(attr, "duplicate `#[pseudoclass]`"));
            }
            let name: Ident = attr.parse_args()?;
            if !WIDGET_PSEUDOCLASSES.iter().any(|item| name == item) {
                return Err(Error::new_spanned(
                    &name,
                    "unknown pseudo-class: a widget can only report `active`",
                ));
            }
            pseudoclass = Some((attr, name));
        } else if path.is_ident("derive_extension") || path.is_ident("provide_extension") {
            if extension_mode.is_some() {
                return Err(Error::new_spanned(
                    attr,
                    "a field can only have one `#[derive_extension]` or `#[provide_extension]` attribute",
                ));
            }
            attr.meta.require_path_only()?;
            let mode = if path.is_ident("derive_extension") {
                ExtensionMode::Derive
            } else {
                ExtensionMode::Provide
            };
            extension_mode = Some((attr, mode));
        }
    }
    if let Some((attr, _)) = &pseudoclass {
        if !hidden || !is_named(&field.ty, "bool") {
            return Err(Error::new_spanned(
                attr,
                "`#[pseudoclass]` can only be used on a `#[hidden]` field of type `bool`",
            ));
        }
    }

    let value_type = generic_argument(&field.ty, "Property");
    let data_type = generic_argument(&field.ty, "EventEmitter");
    let state = EXTENSION_TRAITS.iter().find_map(|extension| {
        let state_type = extension.state_type?;
        is_named(&field.ty, state_type).then_some((extension, state_type))
    });
    if let Some((attr, _)) = &extension_mode {
        if hidden || state.is_none() {
            return Err(Error::new_spanned(
                attr,
                format!(
                    "`#[derive_extension]` and `#[provide_extension]` can only be used on a field of type {} \
                     that is not `#[hidden]`",
                    state_type_list()
                ),
            ));
        }
    }
    let is_common = is_named(&field.ty, COMMON_TYPE);
    let kind = if hidden {
        if required.is_some() {
            return Err(Error::new_spanned(
                &ident,
                "a field cannot be both `#[required]` and `#[hidden]`",
            ));
        }
        if let Some((attr, _)) = property {
            return Err(Error::new_spanned(
                attr,
                "`#[property]` cannot be used on a `#[hidden]` field",
            ));
        }
        FieldKind::Hidden {
            pseudoclass: pseudoclass.map(|(_, name)| name),
        }
    } else if let Some(args) = required {
        if value_type.is_some() {
            return Err(Error::new_spanned(
                &field.ty,
                "a `Property` field is an optional property and cannot be `#[required]`",
            ));
        }
        if data_type.is_some() {
            return Err(Error::new_spanned(
                &field.ty,
                "an `EventEmitter` field is an event and cannot be `#[required]`",
            ));
        }
        if let Some((_, state_type)) = state {
            return Err(Error::new_spanned(
                &field.ty,
                format!("a `{state_type}` field cannot be `#[required]`"),
            ));
        }
        if is_common {
            return Err(Error::new_spanned(
                &field.ty,
                format!("a `{COMMON_TYPE}` field cannot be `#[required]`"),
            ));
        }
        if let Some((attr, _)) = property {
            return Err(Error::new_spanned(
                attr,
                "`#[property]` can only be used on a field of type `Property<T>`",
            ));
        }
        check_copy(&field.ty, args.copy)?;
        FieldKind::Required { copy: args.copy }
    } else if let Some(value_type) = value_type {
        let args = property.map(|(_, args)| args).unwrap_or_default();
        check_copy(value_type, args.copy)?;
        FieldKind::Optional {
            value_type: value_type.clone(),
            default: args.default,
            copy: args.copy,
        }
    } else {
        if let Some((attr, _)) = property {
            return Err(Error::new_spanned(
                attr,
                "`#[property]` can only be used on a field of type `Property<T>`",
            ));
        }
        if let Some(data_type) = data_type {
            FieldKind::Event {
                data_type: data_type.clone(),
            }
        } else if let Some((extension, state_type)) = state {
            FieldKind::State {
                extension,
                state_type,
                mode: extension_mode.map(|(_, mode)| mode),
            }
        } else if is_common {
            FieldKind::Common
        } else {
            return Err(Error::new_spanned(
                &ident,
                "cannot determine the kind of the field: \
                 annotate it with `#[required]` or `#[hidden]`, \
                 or use `Property<T>`, `EventEmitter<E>`, `MouseEvents`, \
                 `KeyEvents`, `Style`, `Accessibility` or `WidgetCommon` as its type",
            ));
        }
    };

    Ok(WidgetField {
        ident,
        ty: field.ty.clone(),
        docs,
        kind,
    })
}

/// Returns the types of the state required for extension traits, for an error message.
fn state_type_list() -> String {
    let types: Vec<String> = EXTENSION_TRAITS
        .iter()
        .filter_map(|extension| extension.state_type)
        .map(|state_type| format!("`{state_type}`"))
        .collect();
    types.join(", ")
}

/// Parses `#[name]` or `#[name(copy, default = expr)]`.
fn parse_property_args(attr: &Attribute) -> Result<PropertyArgs> {
    let mut args = PropertyArgs::default();
    if let Meta::Path(_) = &attr.meta {
        return Ok(args);
    }
    attr.parse_nested_meta(|meta| {
        if meta.path.is_ident("copy") {
            if args.copy {
                return Err(meta.error("duplicate `copy`"));
            }
            args.copy = true;
            Ok(())
        } else if meta.path.is_ident("default") {
            if args.default.is_some() {
                return Err(meta.error("duplicate `default`"));
            }
            args.default = Some(meta.value()?.parse()?);
            Ok(())
        } else {
            Err(meta.error("unknown argument: expected `copy` or `default = <expression>`"))
        }
    })?;
    Ok(args)
}

/// Rejects `copy` for types whose getter never returns the value itself.
fn check_copy(ty: &Type, copy: bool) -> Result<()> {
    if !copy {
        return Ok(());
    }
    match Shape::of(ty) {
        Shape::String | Shape::OptionString(_) => Err(Error::new_spanned(
            ty,
            "`copy` cannot be used with `String`",
        )),
        Shape::Primitive | Shape::Option(_) | Shape::Other => Ok(()),
    }
}

/// Returns the last segment of a path type without a qualified self.
fn last_segment(ty: &Type) -> Option<&syn::PathSegment> {
    let Type::Path(path) = ty else {
        return None;
    };
    if path.qself.is_some() {
        return None;
    }
    path.path.segments.last()
}

/// Checks if `ty` is a path ending with `name` without generic arguments.
fn is_named(ty: &Type, name: &str) -> bool {
    last_segment(ty).is_some_and(|segment| segment.ident == name && segment.arguments.is_none())
}

fn is_primitive(ty: &Type) -> bool {
    PRIMITIVES.iter().any(|name| is_named(ty, name))
}

/// If `ty` is a path ending with `name<T>`, returns `T`.
fn generic_argument<'a>(ty: &'a Type, name: &str) -> Option<&'a Type> {
    let segment = last_segment(ty)?;
    if segment.ident != name {
        return None;
    }
    let PathArguments::AngleBracketed(arguments) = &segment.arguments else {
        return None;
    };
    if arguments.args.len() != 1 {
        return None;
    }
    match arguments.args.first()? {
        GenericArgument::Type(ty) => Some(ty),
        _ => None,
    }
}
