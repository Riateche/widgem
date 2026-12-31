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
    /// Module of `::widgem` that contains the trait and its state.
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
        trait_name: "MenuItem",
        module: "menu",
        state_type: Some("MenuItemEvents"),
        cast_methods: &[
            CastMethod {
                name: "as_menu_item",
                is_mut: false,
            },
            CastMethod {
                name: "as_menu_item_mut",
                is_mut: true,
            },
        ],
        is_derivable: true,
    },
    ExtensionTrait {
        trait_name: "WidgetWithSizeHint",
        module: "layout",
        state_type: None,
        cast_methods: &[CastMethod {
            name: "as_widget_with_size_hint",
            is_mut: false,
        }],
        is_derivable: false,
    },
    ExtensionTrait {
        trait_name: "WidgetWithLayout",
        module: "layout",
        state_type: None,
        cast_methods: &[CastMethod {
            name: "as_widget_with_layout",
            is_mut: false,
        }],
        is_derivable: false,
    },
    ExtensionTrait {
        trait_name: "WidgetWithScrollRequests",
        module: "layout",
        state_type: None,
        cast_methods: &[CastMethod {
            name: "as_widget_with_scroll_requests_mut",
            is_mut: true,
        }],
        is_derivable: false,
    },
    ExtensionTrait {
        trait_name: "WidgetWithDraw",
        module: "draw",
        state_type: None,
        cast_methods: &[CastMethod {
            name: "as_widget_with_draw",
            is_mut: false,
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
const WIDGET_PSEUDOCLASSES: &[&str] = &["active", "checked", "selected"];

/// Role of a field of a widget struct.
enum FieldKind {
    /// A field of type `Property<T>` or `ObservableProperty<T>`.
    Property {
        /// `T`.
        value_type: Type,
        is_observable: bool,
        args: PropertyArgs,
    },
    /// Internal state of the widget: any field that doesn't have another role.
    Hidden,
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
    docs: Vec<Attribute>,
    kind: FieldKind,
    /// Pseudo-class that the widget has while the field is `true`, or while the value is `true`
    /// if the field is a property.
    pseudoclass: Option<Ident>,
}

/// Arguments of `#[property(..)]`.
#[derive(Default)]
struct PropertyArgs {
    /// Whether the value is an argument of `new`.
    required: bool,
    copy: bool,
    default: Option<Expr>,
    /// Whether the `with_` method is not generated.
    skip_builder: bool,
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
pub(crate) fn expand(input: TokenStream) -> Result<TokenStream> {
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

    let style_computer = parse_path_attribute(&input.attrs, "style_computer")?;
    let custom_update = parse_path_attribute(&input.attrs, "custom_update")?;
    let skip_new = parse_skip_new(&input.attrs)?;
    let mut extensions = parse_extensions(&input.attrs)?;
    let root = quote! { ::widgem };
    let name = &input.ident;
    let (impl_generics, type_generics, where_clause) = input.generics.split_for_impl();

    let mut new_args = Vec::new();
    // Whether `new` binds a property, so it needs the build context.
    let mut new_binds = false;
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
            docs,
            kind,
            pseudoclass,
        } = field;
        let new_value = format_ident!("__new_{}", ident);
        let method_name = method_name(ident);
        match kind {
            FieldKind::Property {
                value_type,
                is_observable,
                args,
            } => {
                if let Some(pseudoclass) = pseudoclass {
                    let constant = pseudoclass_constant(pseudoclass);
                    pseudoclasses.push(quote! {
                        result.set(#root::style::PseudoClasses::#constant, *self.#ident.get());
                    });
                }
                if skip_new && args.default.is_some() {
                    return Err(Error::new_spanned(
                        ident,
                        "`default` has no effect with `#[skip(new)]`: \
                         set the default value in the hand-written `new`",
                    ));
                }
                let shape = Shape::of(value_type);
                let property_type = if *is_observable {
                    quote! { #root::property::ObservableProperty }
                } else {
                    quote! { #root::property::Property }
                };
                if args.required && *is_observable {
                    new_binds = true;
                    new_args.push(quote! { #ident: #root::bind::Bind<__W, #value_type> });
                    new_fields.push(quote! {
                        #ident: #root::property::ObservableProperty::bound(ctx, #ident)
                    });
                } else if args.required {
                    let (arg_type, value) = match shape {
                        Shape::String => (
                            quote! { impl ::core::convert::Into<#value_type> },
                            quote! { ::core::convert::Into::into(#ident) },
                        ),
                        _ => (quote! { #value_type }, quote! { #ident }),
                    };
                    new_args.push(quote! { #ident: #arg_type });
                    new_fields.push(quote! { #ident: #property_type::specified(#value) });
                } else {
                    new_fields.push(match &args.default {
                        Some(default) => quote! {
                            #ident: #property_type::unspecified(#default)
                        },
                        None => quote! { #ident: ::core::default::Default::default() },
                    });
                }
                let (return_type, body) =
                    getter(&shape, value_type, args.copy, quote! { self.#ident.get() });
                methods.push(quote! {
                    #(#docs)*
                    pub fn #ident(&self) -> #return_type {
                        #body
                    }
                });
                if !args.required && !args.skip_builder {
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
                        Shape::Primitive | Shape::Other => {
                            (quote! { #value_type }, quote! { #ident })
                        }
                    };
                    let setter = format_ident!("with_{}", method_name);
                    methods.push(quote! {
                        #(#docs)*
                        pub fn #setter(mut self, #ident: #arg_type) -> Self {
                            self.#ident.specify(#value);
                            self
                        }
                    });
                }
                if *is_observable && !args.required && !args.skip_builder {
                    let bind = format_ident!("bind_{}", method_name);
                    let bind_doc = format!(
                        "Binds `{ident}` to a place in the widget being built (see `bind!`): \
                         sets the widget's property to the current value of the place \
                         and updates the place when the value is edited by the user."
                    );
                    methods.push(quote! {
                        #[doc = #bind_doc]
                        pub fn #bind<__W: #root::widget::Widget>(
                            mut self,
                            ctx: &#root::build_context::BuildContext<'_>,
                            bind: #root::bind::Bind<__W, #value_type>,
                        ) -> Self {
                            self.#ident.bind(ctx, bind);
                            self
                        }
                    });
                }
                if *is_observable {
                    let changed_doc = format!(
                        "Registers a handler of the event emitted when `{ident}` changes, \
                         whatever the reason. It receives the new value."
                    );
                    let change_requested_doc = format!(
                        "Registers a handler of the event emitted when the user wants to change \
                         `{ident}` while it's specified. It receives the requested value. \
                         `{ident}` only changes if the widget is built with another value."
                    );
                    for (event, doc) in [
                        ("changed", changed_doc),
                        ("change_requested", change_requested_doc),
                    ] {
                        let on = format_ident!("on_{}_{}", method_name, event);
                        let add_handler = format_ident!("add_{}_handler", event);
                        methods.push(quote! {
                            #[doc = #doc]
                            pub fn #on<__W: #root::widget::Widget>(
                                mut self,
                                ctx: &#root::build_context::BuildContext<'_>,
                                handler: impl #root::event::Handler<__W, #value_type>,
                            ) -> Self {
                                self.#ident.#add_handler(ctx, handler);
                                self
                            }
                        });
                    }
                }
                update_patterns.push(quote! { #ident: #new_value });
                if pseudoclass.is_some() {
                    // The style depends on the value.
                    updates.push(quote! {
                        {
                            let old_value = *self.#ident.get();
                            let mut flags = self.#ident.update(#new_value);
                            if old_value != *self.#ident.get() {
                                flags |= #root::widget::UpdateFlags::style_modified;
                            }
                            flags
                        }
                    });
                } else {
                    updates.push(quote! { self.#ident.update(#new_value) });
                }
            }
            FieldKind::Hidden => {
                new_fields.push(quote! { #ident: ::core::default::Default::default() });
                update_patterns.push(quote! { #ident: _ });
                if let Some(pseudoclass) = pseudoclass {
                    let constant = pseudoclass_constant(pseudoclass);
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

    let update_body = if let Some(custom_update) = custom_update {
        quote! { #custom_update(self, new, event) }
    } else {
        quote! {
            // Only a custom function uses the event.
            let _ = event;
            let Self { #(#update_patterns),* } = new
                .downcast_ref::<Self>()
                .ok_or(#root::widget::TypeMismatch)?;
            let mut flags = #root::widget::UpdateFlags::empty();
            #(flags |= #updates;)*
            ::core::result::Result::Ok(flags)
        }
    };
    let new_function = if skip_new {
        None
    } else {
        let new_doc = format!("Creates a new `{name}`.");
        if new_binds {
            let bind_doc = "Its observable properties are bound to the widget being built \
                            (see `Bind` and `bind!`).";
            Some(quote! {
                #[doc = #new_doc]
                #[doc = ""]
                #[doc = #bind_doc]
                pub fn new<__W: #root::widget::Widget>(
                    ctx: &#root::build_context::BuildContext<'_>,
                    #(#new_args),*
                ) -> Self {
                    Self { #(#new_fields),* }
                }
            })
        } else {
            Some(quote! {
                #[doc = #new_doc]
                pub fn new(#(#new_args),*) -> Self {
                    Self { #(#new_fields),* }
                }
            })
        }
    };
    Ok(quote! {
        #[allow(dead_code)]
        impl #impl_generics #name #type_generics #where_clause {
            #new_function

            #(#methods)*
        }

        impl #impl_generics #root::widget::Widget for #name #type_generics #where_clause {
            fn update(
                &mut self,
                new: &dyn #root::widget::Widget,
                event: #root::event::Event<'_, ()>,
            ) -> ::core::result::Result<
                #root::widget::UpdateFlags,
                #root::widget::TypeMismatch,
            > {
                #update_body
            }

            fn clone_box(&self) -> #root::widget::WidgetBox {
                #root::widget::Widget::boxed(::core::clone::Clone::clone(self))
            }

            #(#widget_methods)*
        }

        #(#extension_impls)*
    })
}

/// Returns whether the struct has the `#[skip(new)]` attribute.
fn parse_skip_new(attrs: &[Attribute]) -> Result<bool> {
    let mut skip_new = false;
    for attr in attrs {
        if !attr.path().is_ident("skip") {
            continue;
        }
        let name: Ident = attr.parse_args()?;
        if name != "new" {
            return Err(Error::new_spanned(name, "unknown argument: expected `new`"));
        }
        if skip_new {
            return Err(Error::new_spanned(attr, "duplicate `#[skip(new)]`"));
        }
        skip_new = true;
    }
    Ok(skip_new)
}

/// Returns the function specified in the `#[name(..)]` attribute of the struct.
fn parse_path_attribute(attrs: &[Attribute], name: &str) -> Result<Option<Path>> {
    let mut function = None;
    for attr in attrs {
        if !attr.path().is_ident(name) {
            continue;
        }
        if function.is_some() {
            return Err(Error::new_spanned(attr, format!("duplicate `#[{name}]`")));
        }
        function = Some(attr.parse_args()?);
    }
    Ok(function)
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
/// `value` is an expression of type `&T`, where `T` is `ty`.
fn getter(
    shape: &Shape<'_>,
    ty: &Type,
    copy: bool,
    value: TokenStream,
) -> (TokenStream, TokenStream) {
    match shape {
        Shape::String => (quote! { &str }, value),
        Shape::Primitive => (quote! { #ty }, quote! { *#value }),
        Shape::OptionString(_) => (
            quote! { ::core::option::Option<&str> },
            quote! { #value.as_deref() },
        ),
        Shape::Option(inner) => {
            if copy || is_primitive(inner) {
                (quote! { #ty }, quote! { *#value })
            } else {
                (
                    quote! { ::core::option::Option<&#inner> },
                    quote! { #value.as_ref() },
                )
            }
        }
        Shape::Other => {
            if copy {
                (quote! { #ty }, quote! { *#value })
            } else {
                (quote! { &#ty }, value)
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
    let mut property = None;
    let mut pseudoclass = None;
    let mut extension_mode = None;
    let mut docs = Vec::new();
    for attr in &field.attrs {
        let path = attr.path();
        if path.is_ident("doc") {
            docs.push(attr.clone());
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
                    "unknown pseudo-class: a widget can only report `active`, `checked` and `selected`",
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
    let plain_type = generic_argument(&field.ty, "Property");
    let observable_type = generic_argument(&field.ty, "ObservableProperty");
    if let Some((attr, _)) = &pseudoclass {
        let value_type = observable_type.or(plain_type).unwrap_or(&field.ty);
        if !is_named(value_type, "bool") {
            return Err(Error::new_spanned(
                attr,
                "`#[pseudoclass]` can only be used on a field of type `bool`, \
                 `Property<bool>` or `ObservableProperty<bool>`",
            ));
        }
    }
    let data_type = generic_argument(&field.ty, "EventEmitter");
    let state = EXTENSION_TRAITS.iter().find_map(|extension| {
        let state_type = extension.state_type?;
        is_named(&field.ty, state_type).then_some((extension, state_type))
    });
    if let Some((attr, _)) = &extension_mode {
        if state.is_none() {
            return Err(Error::new_spanned(
                attr,
                format!(
                    "`#[derive_extension]` and `#[provide_extension]` can only be used on a field of type {}",
                    state_type_list()
                ),
            ));
        }
    }
    let kind = if let Some(value_type) = observable_type.or(plain_type) {
        let args = property.map(|(_, args)| args).unwrap_or_default();
        check_copy(value_type, args.copy)?;
        FieldKind::Property {
            value_type: value_type.clone(),
            is_observable: observable_type.is_some(),
            args,
        }
    } else if let Some((attr, _)) = property {
        return Err(Error::new_spanned(
            attr,
            "`#[property]` can only be used on a field of type `Property<T>` \
             or `ObservableProperty<T>`",
        ));
    } else if let Some(data_type) = data_type {
        FieldKind::Event {
            data_type: data_type.clone(),
        }
    } else if let Some((extension, state_type)) = state {
        FieldKind::State {
            extension,
            state_type,
            mode: extension_mode.map(|(_, mode)| mode),
        }
    } else if is_named(&field.ty, COMMON_TYPE) {
        FieldKind::Common
    } else {
        FieldKind::Hidden
    };

    Ok(WidgetField {
        ident,
        docs,
        kind,
        pseudoclass: pseudoclass.map(|(_, name)| name),
    })
}

/// Returns the name of the constant of `PseudoClasses` for a pseudo-class.
fn pseudoclass_constant(pseudoclass: &Ident) -> Ident {
    format_ident!("{}", pseudoclass.to_string().to_uppercase())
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

/// Parses `#[property]` or `#[property(required, copy, skip_builder, default = expr)]`.
fn parse_property_args(attr: &Attribute) -> Result<PropertyArgs> {
    let mut args = PropertyArgs::default();
    if let Meta::Path(_) = &attr.meta {
        return Ok(args);
    }
    attr.parse_nested_meta(|meta| {
        if meta.path.is_ident("required") {
            if args.required {
                return Err(meta.error("duplicate `required`"));
            }
            args.required = true;
            Ok(())
        } else if meta.path.is_ident("copy") {
            if args.copy {
                return Err(meta.error("duplicate `copy`"));
            }
            args.copy = true;
            Ok(())
        } else if meta.path.is_ident("skip_builder") {
            if args.skip_builder {
                return Err(meta.error("duplicate `skip_builder`"));
            }
            args.skip_builder = true;
            Ok(())
        } else if meta.path.is_ident("default") {
            if args.default.is_some() {
                return Err(meta.error("duplicate `default`"));
            }
            args.default = Some(meta.value()?.parse()?);
            Ok(())
        } else {
            Err(meta.error(
                "unknown argument: expected `required`, `copy`, `skip_builder` \
                 or `default = <expression>`",
            ))
        }
    })?;
    if args.required {
        if let Some(default) = &args.default {
            return Err(Error::new_spanned(
                default,
                "a required property cannot have a default value",
            ));
        }
        if args.skip_builder {
            return Err(Error::new_spanned(
                attr,
                "a required property doesn't have a builder method",
            ));
        }
    }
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
/// Returns the name of a property as it is used in the names of the generated methods
/// other than the getter: the name of the field without the `is_` prefix.
fn method_name(ident: &Ident) -> Ident {
    let name = ident.to_string();
    match name.strip_prefix("is_") {
        Some(rest) => {
            if rest.is_empty() {
                ident.clone()
            } else {
                Ident::new(rest, ident.span())
            }
        }
        None => ident.clone(),
    }
}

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
