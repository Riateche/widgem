use {
    super::*,
    quote::ToTokens,
    syn::{File, FnArg, ImplItem, Item, ReturnType},
};

/// Signature of a generated function: argument types and return type as text.
#[derive(Debug, PartialEq)]
struct Signature {
    name: String,
    args: Vec<String>,
    output: String,
}

fn text(tokens: impl ToTokens) -> String {
    tokens.to_token_stream().to_string().replace(' ', "")
}

/// Expands the derive and returns the signatures of all functions in the generated impls.
fn signatures(input: TokenStream) -> Vec<Signature> {
    let file: File = syn::parse2(expand(input).unwrap()).unwrap();
    let mut signatures = Vec::new();
    for item in file.items {
        let Item::Impl(item) = item else {
            panic!("unexpected item");
        };
        for item in item.items {
            let ImplItem::Fn(function) = item else {
                panic!("unexpected impl item");
            };
            let args = function
                .sig
                .inputs
                .iter()
                .map(|arg| match arg {
                    FnArg::Receiver(receiver) => text(receiver),
                    FnArg::Typed(arg) => text(&arg.ty),
                })
                .collect();
            let output = match &function.sig.output {
                ReturnType::Default => String::new(),
                ReturnType::Type(_, ty) => text(ty),
            };
            signatures.push(Signature {
                name: function.sig.ident.to_string(),
                args,
                output,
            });
        }
    }
    signatures
}

fn signature<'a>(signatures: &'a [Signature], name: &str) -> &'a Signature {
    signatures
        .iter()
        .find(|signature| signature.name == name)
        .unwrap_or_else(|| panic!("no function {name}"))
}

fn names(signatures: &[Signature]) -> Vec<&str> {
    signatures
        .iter()
        .map(|signature| signature.name.as_str())
        .collect()
}

fn error(input: TokenStream) -> String {
    expand(input).unwrap_err().to_string()
}

#[test]
fn generates_functions_for_each_field_kind() {
    let signatures = signatures(quote! {
        struct Button {
            #[required]
            text: String,
            icon: Property<Option<String>>,
            triggered: EventEmitter<()>,
            #[hidden]
            pressed: bool,
        }
    });
    assert_eq!(
        names(&signatures),
        [
            "new",
            "text",
            "icon",
            "with_icon",
            "on_triggered",
            "forward_triggered",
            "update",
            "flags",
            "clone_box",
        ]
    );
}

#[test]
fn new_takes_required_properties_in_field_order() {
    let signatures = signatures(quote! {
        struct Sample {
            #[required]
            count: u32,
            #[hidden]
            state: Vec<u8>,
            #[required]
            title: String,
            #[required]
            items: Vec<String>,
            #[required]
            icon: Option<String>,
        }
    });
    assert_eq!(
        signature(&signatures, "new").args,
        [
            "u32",
            "impl::core::convert::Into<String>",
            "Vec<String>",
            "Option<String>",
        ]
    );
}

#[test]
fn getter_types() {
    let signatures = signatures(quote! {
        struct Sample {
            #[required]
            title: String,
            #[required]
            count: u32,
            #[required]
            items: Vec<String>,
            #[required(copy)]
            orientation: Orientation,
            icon: Property<Option<String>>,
            size: Property<Option<u32>>,
            font: Property<Option<Font>>,
            #[property(copy)]
            color: Property<Option<Color>>,
            visible: Property<bool>,
            value: Property<std::string::String>,
            #[property(copy)]
            direction: Property<Direction>,
            children: Property<Vec<String>>,
        }
    });
    let output = |name| signature(&signatures, name).output.as_str();
    assert_eq!(output("title"), "&str");
    assert_eq!(output("count"), "u32");
    assert_eq!(output("items"), "&Vec<String>");
    assert_eq!(output("orientation"), "Orientation");
    assert_eq!(output("icon"), "::core::option::Option<&str>");
    assert_eq!(output("size"), "Option<u32>");
    assert_eq!(output("font"), "::core::option::Option<&Font>");
    assert_eq!(output("color"), "Option<Color>");
    assert_eq!(output("visible"), "bool");
    assert_eq!(output("value"), "&str");
    assert_eq!(output("direction"), "Direction");
    assert_eq!(output("children"), "&Vec<String>");
}

#[test]
fn setter_types() {
    let signatures = signatures(quote! {
        struct Sample {
            icon: Property<Option<String>>,
            size: Property<Option<u32>>,
            visible: Property<bool>,
            value: Property<String>,
            children: Property<Vec<String>>,
        }
    });
    let arg = |name| signature(&signatures, name).args[1].as_str();
    assert_eq!(arg("with_icon"), "impl::core::convert::Into<String>");
    assert_eq!(arg("with_size"), "u32");
    assert_eq!(arg("with_visible"), "bool");
    assert_eq!(arg("with_value"), "impl::core::convert::Into<String>");
    assert_eq!(arg("with_children"), "Vec<String>");
}

#[test]
fn property_default_is_used_in_new() {
    let code = text(
        expand(quote! {
            struct Sample {
                #[property(default = 1 + 2)]
                size: Property<u32>,
            }
        })
        .unwrap(),
    );
    assert!(code.contains("Property::unspecified(1+2)"), "{code}");
}

#[test]
fn unit_struct_and_struct_without_fields() {
    for input in [quote! { struct Sample; }, quote! { struct Sample {} }] {
        let signatures = signatures(input);
        assert_eq!(names(&signatures), ["new", "update", "flags", "clone_box"]);
        assert!(signature(&signatures, "new").args.is_empty());
    }
}

#[test]
fn generics_are_passed_through() {
    let code = text(
        expand(quote! {
            struct Sample<T: Item> where T: Clone {
                #[required]
                item: T,
            }
        })
        .unwrap(),
    );
    assert!(
        code.contains("impl<T:Item>Sample<T>whereT:Clone{"),
        "{code}"
    );
    assert!(
        code.contains("impl<T:Item>::widgem::declarative::widget::WidgetforSample<T>whereT:Clone{"),
        "{code}"
    );
}

#[test]
fn field_docs_are_copied() {
    let code = text(
        expand(quote! {
            struct Sample {
                /// Sample docs.
                size: Property<u32>,
            }
        })
        .unwrap(),
    );
    assert_eq!(code.matches("Sampledocs.").count(), 2, "{code}");
}

#[test]
fn plain_field_must_be_annotated() {
    let error = error(quote! {
        struct Sample {
            text: String,
        }
    });
    assert!(
        error.contains("annotate it with `#[required]` or `#[hidden]`"),
        "{error}"
    );
}

#[test]
fn conflicting_attributes() {
    assert_eq!(
        error(quote! {
            struct Sample {
                #[required]
                #[hidden]
                text: String,
            }
        }),
        "a field cannot be both `#[required]` and `#[hidden]`"
    );
    assert_eq!(
        error(quote! {
            struct Sample {
                #[required]
                #[required]
                text: String,
            }
        }),
        "duplicate `#[required]`"
    );
    assert_eq!(
        error(quote! {
            struct Sample {
                #[required]
                text: Property<String>,
            }
        }),
        "a `Property` field is an optional property and cannot be `#[required]`"
    );
    assert_eq!(
        error(quote! {
            struct Sample {
                #[required]
                clicked: EventEmitter<()>,
            }
        }),
        "an `EventEmitter` field is an event and cannot be `#[required]`"
    );
}

#[test]
fn property_attribute_requires_property_type() {
    for input in [
        quote! {
            struct Sample {
                #[property(copy)]
                text: String,
            }
        },
        quote! {
            struct Sample {
                #[required]
                #[property(copy)]
                text: String,
            }
        },
        quote! {
            struct Sample {
                #[property(copy)]
                clicked: EventEmitter<()>,
            }
        },
    ] {
        assert_eq!(
            error(input),
            "`#[property]` can only be used on a field of type `Property<T>`"
        );
    }
    assert_eq!(
        error(quote! {
            struct Sample {
                #[hidden]
                #[property(copy)]
                text: Property<String>,
            }
        }),
        "`#[property]` cannot be used on a `#[hidden]` field"
    );
}

#[test]
fn invalid_attribute_arguments() {
    assert_eq!(
        error(quote! {
            struct Sample {
                #[property(other)]
                size: Property<u32>,
            }
        }),
        "unknown argument: expected `copy` or `default = <expression>`"
    );
    assert_eq!(
        error(quote! {
            struct Sample {
                #[property(copy, copy)]
                size: Property<u32>,
            }
        }),
        "duplicate `copy`"
    );
    assert_eq!(
        error(quote! {
            struct Sample {
                #[required(default = 1)]
                size: u32,
            }
        }),
        "a required property cannot have a default value"
    );
    assert_eq!(
        error(quote! {
            struct Sample {
                #[property(copy)]
                text: Property<Option<String>>,
            }
        }),
        "`copy` cannot be used with `String`"
    );
    assert!(
        expand(quote! {
            struct Sample {
                #[hidden(copy)]
                size: u32,
            }
        })
        .is_err()
    );
}

#[test]
fn hidden_overrides_type_detection() {
    let signatures = signatures(quote! {
        struct Sample {
            #[hidden]
            size: Property<u32>,
            #[hidden]
            clicked: EventEmitter<()>,
        }
    });
    assert_eq!(names(&signatures), ["new", "update", "flags", "clone_box"]);
}

#[test]
fn unsupported_items() {
    assert_eq!(
        error(quote! { struct Sample(u32); }),
        "`Widget` cannot be derived for tuple structs"
    );
    assert_eq!(
        error(quote! { enum Sample { A } }),
        "`Widget` can only be derived for structs"
    );
}

#[test]
fn flags_are_empty_by_default() {
    let code = text(expand(quote! { struct Sample; }).unwrap());
    assert!(
        code.contains("{::widgem::declarative::widget::WidgetFlags::empty()}"),
        "{code}"
    );
}

#[test]
fn flags_attribute_sets_flags() {
    let code = text(
        expand(quote! {
            #[flags(atomic)]
            struct Sample;
        })
        .unwrap(),
    );
    assert!(
        code.contains(
            "WidgetFlags::empty().union(::widgem::declarative::widget::WidgetFlags::atomic)}"
        ),
        "{code}"
    );
    assert_eq!(
        error(quote! {
            #[flags(atomic, atomic)]
            struct Sample;
        }),
        "duplicate flag `atomic`"
    );
}

#[test]
fn widget_trait_fields() {
    let output = expand(quote! {
        struct Sample {
            mouse: MouseEvents,
            keys: input::KeyEvents,
        }
    })
    .unwrap();
    let code = text(&output);
    assert!(
        code.contains("::widgem::declarative::input::mouse_events_methods!(mouse);"),
        "{code}"
    );
    assert!(
        code.contains("::widgem::declarative::input::key_events_methods!(keys);"),
        "{code}"
    );
    assert!(code.contains("self.mouse.update(__new_mouse);"), "{code}");
    assert!(code.contains("self.keys.update(__new_keys);"), "{code}");
    assert!(code.contains("letmodified=false;"), "{code}");

    let file: File = syn::parse2(output).unwrap();
    let Item::Impl(widget_impl) = &file.items[1] else {
        panic!("unexpected item");
    };
    let accessors: Vec<(String, String)> = widget_impl
        .items
        .iter()
        .filter_map(|item| {
            let ImplItem::Fn(function) = item else {
                return None;
            };
            let ReturnType::Type(_, ty) = &function.sig.output else {
                return None;
            };
            Some((function.sig.ident.to_string(), text(ty)))
        })
        .filter(|(name, _)| name.ends_with("_events"))
        .collect();
    assert_eq!(
        accessors,
        [
            (
                "mouse_events".to_string(),
                "::core::option::Option<&::widgem::declarative::input::MouseEvents>".to_string()
            ),
            (
                "key_events".to_string(),
                "::core::option::Option<&::widgem::declarative::input::KeyEvents>".to_string()
            ),
        ]
    );
}

#[test]
fn widget_trait_field_errors() {
    assert_eq!(
        error(quote! {
            struct Sample {
                first: MouseEvents,
                second: MouseEvents,
            }
        }),
        "a widget cannot have more than one `MouseEvents` field"
    );
    assert_eq!(
        error(quote! {
            struct Sample {
                #[required]
                keys: KeyEvents,
            }
        }),
        "a `KeyEvents` field cannot be `#[required]`"
    );
    assert_eq!(
        error(quote! {
            struct Sample {
                #[property(copy)]
                keys: KeyEvents,
            }
        }),
        "`#[property]` can only be used on a field of type `Property<T>`"
    );
}

#[test]
fn hidden_widget_trait_field_is_plain_state() {
    let signatures = signatures(quote! {
        struct Sample {
            #[hidden]
            first: MouseEvents,
            #[hidden]
            second: MouseEvents,
        }
    });
    assert_eq!(names(&signatures), ["new", "update", "flags", "clone_box"]);
}
