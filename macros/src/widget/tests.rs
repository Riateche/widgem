use {
    super::*,
    crate::test_utils::text,
    syn::{File, FnArg, ImplItem, Item, ReturnType},
};

/// Signature of a generated function: argument types and return type as text.
#[derive(Debug, PartialEq)]
struct Signature {
    name: String,
    args: Vec<String>,
    output: String,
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
            common: WidgetCommon,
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
            "clone_box",
            "common",
            "common_mut",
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
            common: WidgetCommon,
        }
    });
    assert_eq!(
        signature(&signatures, "new").args,
        [
            "u32",
            "impl :: core :: convert :: Into < String >",
            "Vec < String >",
            "Option < String >",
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
            common: WidgetCommon,
        }
    });
    let output = |name| signature(&signatures, name).output.as_str();
    assert_eq!(output("title"), "& str");
    assert_eq!(output("count"), "u32");
    assert_eq!(output("items"), "& Vec < String >");
    assert_eq!(output("orientation"), "Orientation");
    assert_eq!(output("icon"), ":: core :: option :: Option < & str >");
    assert_eq!(output("size"), "Option < u32 >");
    assert_eq!(output("font"), ":: core :: option :: Option < & Font >");
    assert_eq!(output("color"), "Option < Color >");
    assert_eq!(output("visible"), "bool");
    assert_eq!(output("value"), "& str");
    assert_eq!(output("direction"), "Direction");
    assert_eq!(output("children"), "& Vec < String >");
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
            common: WidgetCommon,
        }
    });
    let arg = |name| signature(&signatures, name).args[1].as_str();
    assert_eq!(
        arg("with_icon"),
        "impl :: core :: convert :: Into < String >"
    );
    assert_eq!(arg("with_size"), "u32");
    assert_eq!(arg("with_visible"), "bool");
    assert_eq!(
        arg("with_value"),
        "impl :: core :: convert :: Into < String >"
    );
    assert_eq!(arg("with_children"), "Vec < String >");
}

#[test]
fn property_default_is_used_in_new() {
    let code = text(
        expand(quote! {
            struct Sample {
                #[property(default = 1 + 2)]
                size: Property<u32>,
                common: WidgetCommon,
            }
        })
        .unwrap(),
    );
    assert!(code.contains("Property :: unspecified ( 1 + 2 )"), "{code}");
}

#[test]
fn struct_with_only_common_field() {
    let signatures = signatures(quote! {
        struct Sample {
            common: widget::WidgetCommon,
        }
    });
    assert_eq!(
        names(&signatures),
        ["new", "update", "clone_box", "common", "common_mut"]
    );
    assert!(signature(&signatures, "new").args.is_empty());
    assert_eq!(
        signature(&signatures, "common").output,
        "& :: widgem :: declarative :: widget :: WidgetCommon"
    );
    assert_eq!(
        signature(&signatures, "common_mut").output,
        "& mut :: widgem :: declarative :: widget :: WidgetCommon"
    );
}

#[test]
fn common_field_is_updated() {
    let code = text(
        expand(quote! {
            struct Sample {
                common: WidgetCommon,
            }
        })
        .unwrap(),
    );
    assert!(
        code.contains("flags |= self . common . update ( __new_common ) ;"),
        "{code}"
    );
}

#[test]
fn common_field_errors() {
    for input in [
        quote! { struct Sample; },
        quote! { struct Sample {} },
        quote! {
            struct Sample {
                #[hidden]
                common: WidgetCommon,
            }
        },
    ] {
        assert_eq!(
            error(input),
            "a widget must have a field of type `WidgetCommon`"
        );
    }
    assert_eq!(
        error(quote! {
            struct Sample {
                first: WidgetCommon,
                second: WidgetCommon,
            }
        }),
        "a widget cannot have more than one `WidgetCommon` field"
    );
    assert_eq!(
        error(quote! {
            struct Sample {
                #[required]
                common: WidgetCommon,
            }
        }),
        "a `WidgetCommon` field cannot be `#[required]`"
    );
}

#[test]
fn pseudoclass_field() {
    let output = expand(quote! {
        struct Sample {
            #[hidden]
            #[pseudoclass(active)]
            is_active: bool,
            common: WidgetCommon,
        }
    })
    .unwrap();
    let code = text(&output);
    assert!(
        code.contains(
            "fn pseudoclasses ( & self ) -> :: widgem :: declarative :: style :: PseudoClasses { \
             let mut result = :: widgem :: declarative :: style :: PseudoClasses :: empty ( ) ; \
             result . set ( :: widgem :: declarative :: style :: PseudoClasses :: ACTIVE , self . \
             is_active ) ; \
             result }"
        ),
        "{code}"
    );
    // The field is still hidden state: it's not a property and `update` retains it.
    assert!(code.contains("is_active : _"), "{code}");
    assert_eq!(
        names(&signatures(quote! {
            struct Sample {
                #[hidden]
                #[pseudoclass(active)]
                is_active: bool,
                common: WidgetCommon,
            }
        })),
        [
            "new",
            "update",
            "clone_box",
            "common",
            "common_mut",
            "pseudoclasses"
        ]
    );
}

#[test]
fn pseudoclasses_are_not_generated_by_default() {
    let code = text(
        expand(quote! {
            struct Sample {
                #[hidden]
                is_active: bool,
                common: WidgetCommon,
            }
        })
        .unwrap(),
    );
    assert!(!code.contains("pseudoclasses"), "{code}");
}

#[test]
fn pseudoclass_attribute_errors() {
    for input in [
        quote! {
            struct Sample {
                #[pseudoclass(active)]
                is_active: Property<bool>,
            }
        },
        quote! {
            struct Sample {
                #[required]
                #[pseudoclass(active)]
                is_active: bool,
            }
        },
        quote! {
            struct Sample {
                #[hidden]
                #[pseudoclass(active)]
                is_active: u32,
            }
        },
    ] {
        assert_eq!(
            error(input),
            "`#[pseudoclass]` can only be used on a `#[hidden]` field of type `bool`"
        );
    }
    for name in [
        quote! { hover },
        quote! { focus },
        quote! { disabled },
        quote! { other },
    ] {
        assert_eq!(
            error(quote! {
                struct Sample {
                    #[hidden]
                    #[pseudoclass(#name)]
                    state: bool,
                }
            }),
            "unknown pseudo-class: a widget can only report `active`"
        );
    }
    assert_eq!(
        error(quote! {
            struct Sample {
                #[hidden]
                #[pseudoclass(active)]
                #[pseudoclass(active)]
                state: bool,
            }
        }),
        "duplicate `#[pseudoclass]`"
    );
    assert!(
        expand(quote! {
            struct Sample {
                #[hidden]
                #[pseudoclass]
                state: bool,
            }
        })
        .is_err()
    );
}

#[test]
fn generics_are_passed_through() {
    let code = text(
        expand(quote! {
            struct Sample<T: Item> where T: Clone {
                #[required]
                item: T,
                common: WidgetCommon,
            }
        })
        .unwrap(),
    );
    assert!(
        code.contains("impl < T : Item > Sample < T > where T : Clone {"),
        "{code}"
    );
    assert!(
        code.contains(
            "impl < T : Item > :: widgem :: declarative :: widget :: Widget for Sample < T > \
             where T : Clone {"
        ),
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
                common: WidgetCommon,
            }
        })
        .unwrap(),
    );
    assert_eq!(code.matches(r#"" Sample docs.""#).count(), 2, "{code}");
}

#[test]
fn plain_field_must_be_annotated() {
    let error = error(quote! {
        struct Sample {
            text: String,
            common: WidgetCommon,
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
                common: WidgetCommon,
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
                common: WidgetCommon,
            }
        }),
        "duplicate `#[required]`"
    );
    assert_eq!(
        error(quote! {
            struct Sample {
                #[required]
                text: Property<String>,
                common: WidgetCommon,
            }
        }),
        "a `Property` field is an optional property and cannot be `#[required]`"
    );
    assert_eq!(
        error(quote! {
            struct Sample {
                #[required]
                clicked: EventEmitter<()>,
                common: WidgetCommon,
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
                common: WidgetCommon,
            }
        },
        quote! {
            struct Sample {
                #[required]
                #[property(copy)]
                text: String,
                common: WidgetCommon,
            }
        },
        quote! {
            struct Sample {
                #[property(copy)]
                clicked: EventEmitter<()>,
                common: WidgetCommon,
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
                common: WidgetCommon,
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
                common: WidgetCommon,
            }
        }),
        "unknown argument: expected `copy` or `default = <expression>`"
    );
    assert_eq!(
        error(quote! {
            struct Sample {
                #[property(copy, copy)]
                size: Property<u32>,
                common: WidgetCommon,
            }
        }),
        "duplicate `copy`"
    );
    assert_eq!(
        error(quote! {
            struct Sample {
                #[required(default = 1)]
                size: u32,
                common: WidgetCommon,
            }
        }),
        "a required property cannot have a default value"
    );
    assert_eq!(
        error(quote! {
            struct Sample {
                #[property(copy)]
                text: Property<Option<String>>,
                common: WidgetCommon,
            }
        }),
        "`copy` cannot be used with `String`"
    );
    assert!(
        expand(quote! {
            struct Sample {
                #[hidden(copy)]
                size: u32,
                common: WidgetCommon,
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
            common: WidgetCommon,
        }
    });
    assert_eq!(
        names(&signatures),
        ["new", "update", "clone_box", "common", "common_mut"]
    );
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
fn extension_trait_fields() {
    let output = expand(quote! {
        struct Sample {
            mouse: MouseEvents,
            keys: input::KeyEvents,
            common: WidgetCommon,
        }
    })
    .unwrap();
    let code = text(&output);
    assert!(
        code.contains(
            "impl :: widgem :: declarative :: input :: WidgetWithMouseEvents for Sample { \
             fn mouse_events ( & self ) -> & :: widgem :: declarative :: input :: MouseEvents { \
             & self . mouse } \
             fn mouse_events_mut ( & mut self ) -> & mut :: widgem :: declarative :: input :: \
             MouseEvents { \
             & mut self . mouse } }"
        ),
        "{code}"
    );
    assert!(
        code.contains(
            "impl :: widgem :: declarative :: input :: WidgetWithKeyEvents for Sample { \
             fn key_events ( & self ) -> & :: widgem :: declarative :: input :: KeyEvents { \
             & self . keys } \
             fn key_events_mut ( & mut self ) -> & mut :: widgem :: declarative :: input :: \
             KeyEvents { \
             & mut self . keys } }"
        ),
        "{code}"
    );
    assert!(
        code.contains("flags |= self . mouse . update ( __new_mouse ) ;"),
        "{code}"
    );
    assert!(
        code.contains("flags |= self . keys . update ( __new_keys ) ;"),
        "{code}"
    );

    let file: File = syn::parse2(output).unwrap();
    let Item::Impl(widget_impl) = &file.items[1] else {
        panic!("unexpected item");
    };
    let cast_methods: Vec<(String, String)> = widget_impl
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
        .filter(|(name, _)| name.starts_with("as_"))
        .collect();
    assert_eq!(
        cast_methods,
        [
            (
                "as_widget_with_mouse_events".to_string(),
                ":: core :: option :: Option < & dyn :: widgem :: declarative :: input :: \
                 WidgetWithMouseEvents >"
                    .to_string()
            ),
            (
                "as_widget_with_mouse_events_mut".to_string(),
                ":: core :: option :: Option < & mut dyn :: widgem :: declarative :: input :: \
                 WidgetWithMouseEvents >"
                    .to_string()
            ),
            (
                "as_widget_with_key_events".to_string(),
                ":: core :: option :: Option < & dyn :: widgem :: declarative :: input :: \
                 WidgetWithKeyEvents >"
                    .to_string()
            ),
            (
                "as_widget_with_key_events_mut".to_string(),
                ":: core :: option :: Option < & mut dyn :: widgem :: declarative :: input :: \
                 WidgetWithKeyEvents >"
                    .to_string()
            ),
        ]
    );
}

#[test]
fn style_field() {
    let output = expand(quote! {
        struct Sample {
            style: Style,
            common: WidgetCommon,
        }
    })
    .unwrap();
    let code = text(&output);
    assert!(
        code.contains(
            "impl :: widgem :: declarative :: style :: WidgetWithStyle for Sample { \
             fn style ( & self ) -> & :: widgem :: declarative :: style :: Style { \
             & self . style } \
             fn style_mut ( & mut self ) -> & mut :: widgem :: declarative :: style :: Style { \
             & mut self . style } }"
        ),
        "{code}"
    );
    assert!(
        code.contains(
            "flags |= self . style . update ( __new_style ) ; \
             flags |= self . common . update ( __new_common ) ;"
        ),
        "{code}"
    );
    assert!(
        code.contains(
            "fn as_widget_with_style ( & self ) -> :: core :: option :: Option < & dyn :: widgem \
             :: declarative :: style :: WidgetWithStyle > { \
             :: core :: option :: Option :: Some ( self ) }"
        ),
        "{code}"
    );

    assert_eq!(
        error(quote! {
            struct Sample {
                first: Style,
                second: style::Style,
                common: WidgetCommon,
            }
        }),
        "a widget cannot have more than one `Style` field"
    );
    assert_eq!(
        error(quote! {
            struct Sample {
                #[required]
                style: Style,
                common: WidgetCommon,
            }
        }),
        "a `Style` field cannot be `#[required]`"
    );
}

#[test]
fn extension_trait_field_errors() {
    assert_eq!(
        error(quote! {
            struct Sample {
                first: MouseEvents,
                second: MouseEvents,
                common: WidgetCommon,
            }
        }),
        "a widget cannot have more than one `MouseEvents` field"
    );
    assert_eq!(
        error(quote! {
            struct Sample {
                #[required]
                keys: KeyEvents,
                common: WidgetCommon,
            }
        }),
        "a `KeyEvents` field cannot be `#[required]`"
    );
    assert_eq!(
        error(quote! {
            struct Sample {
                #[property(copy)]
                keys: KeyEvents,
                common: WidgetCommon,
            }
        }),
        "`#[property]` can only be used on a field of type `Property<T>`"
    );
}

#[test]
fn hidden_extension_trait_field_is_plain_state() {
    let signatures = signatures(quote! {
        struct Sample {
            #[hidden]
            first: MouseEvents,
            #[hidden]
            second: MouseEvents,
            common: WidgetCommon,
        }
    });
    assert_eq!(
        names(&signatures),
        ["new", "update", "clone_box", "common", "common_mut"]
    );
}

#[test]
fn style_computer_attribute() {
    let code = text(
        expand(quote! {
            #[style_computer(style::TextStyle::compute)]
            struct Sample {
                common: WidgetCommon,
            }
        })
        .unwrap(),
    );
    assert!(
        code.contains(
            "fn style_computer ( & self ) -> :: core :: option :: Option < :: widgem :: \
             declarative :: style :: StyleComputer > { \
             :: core :: option :: Option :: Some ( style :: TextStyle :: compute ) }"
        ),
        "{code}"
    );
}

#[test]
fn style_computer_is_not_generated_by_default() {
    let code = text(
        expand(quote! {
            struct Sample {
                common: WidgetCommon,
            }
        })
        .unwrap(),
    );
    assert!(!code.contains("style_computer"), "{code}");
}

#[test]
fn style_computer_attribute_errors() {
    assert_eq!(
        error(quote! {
            #[style_computer(TextStyle::compute)]
            #[style_computer(TextStyle::compute)]
            struct Sample {
                common: WidgetCommon,
            }
        }),
        "duplicate `#[style_computer]`"
    );
    for input in [
        quote! {
            #[style_computer]
            struct Sample {
                common: WidgetCommon,
            }
        },
        quote! {
            #[style_computer(1 + 2)]
            struct Sample {
                common: WidgetCommon,
            }
        },
    ] {
        assert!(expand(input).is_err());
    }
}

#[test]
fn extensions_attribute() {
    let code = text(
        expand(quote! {
            #[extensions(WidgetWithSizeHint)]
            struct Sample {
                common: WidgetCommon,
            }
        })
        .unwrap(),
    );
    assert!(
        code.contains(
            "fn as_widget_with_size_hint ( & mut self ) -> :: core :: option :: Option < \
             & mut dyn :: widgem :: declarative :: layout :: WidgetWithSizeHint > { \
             :: core :: option :: Option :: Some ( self ) }"
        ),
        "{code}"
    );
    // The trait itself is implemented by hand.
    assert!(!code.contains("fn size_hint"), "{code}");
    assert!(!code.contains("WidgetWithSizeHint for"), "{code}");
    assert!(!code.contains("as_widget_with_draw"), "{code}");
}

#[test]
fn extensions_attribute_with_many_traits() {
    let code = text(
        expand(quote! {
            #[extensions(WidgetWithSizeHint, WidgetWithDraw)]
            struct Sample {
                common: WidgetCommon,
            }
        })
        .unwrap(),
    );
    assert!(code.contains("fn as_widget_with_size_hint"), "{code}");
    assert!(
        code.contains(
            "fn as_widget_with_draw ( & mut self ) -> :: core :: option :: Option < \
             & mut dyn :: widgem :: declarative :: draw :: WidgetWithDraw > { \
             :: core :: option :: Option :: Some ( self ) }"
        ),
        "{code}"
    );
    // The trait itself is implemented by hand.
    assert!(!code.contains("fn draw"), "{code}");
    assert!(!code.contains("WidgetWithDraw for"), "{code}");
}

#[test]
fn extensions_attribute_with_trait_with_state() {
    let code = text(
        expand(quote! {
            #[extensions(WidgetWithMouseEvents)]
            struct Sample {
                mouse: MouseEvents,
                keys: KeyEvents,
                common: WidgetCommon,
            }
        })
        .unwrap(),
    );
    // The trait itself is implemented by hand.
    assert!(!code.contains("WidgetWithMouseEvents for"), "{code}");
    assert!(!code.contains("fn mouse_events"), "{code}");
    // Everything else is still generated.
    assert!(
        code.contains(
            "fn as_widget_with_mouse_events ( & self ) -> :: core :: option :: Option < \
             & dyn :: widgem :: declarative :: input :: WidgetWithMouseEvents > { \
             :: core :: option :: Option :: Some ( self ) }"
        ),
        "{code}"
    );
    assert!(
        code.contains(
            "fn as_widget_with_mouse_events_mut ( & mut self ) -> :: core :: option :: Option < \
             & mut dyn :: widgem :: declarative :: input :: WidgetWithMouseEvents > { \
             :: core :: option :: Option :: Some ( self ) }"
        ),
        "{code}"
    );
    assert!(
        code.contains("flags |= self . mouse . update ( __new_mouse ) ;"),
        "{code}"
    );
    assert!(code.contains("WidgetWithKeyEvents for Sample"), "{code}");
}

#[test]
fn accessibility_field() {
    let code = text(
        expand(quote! {
            #[extensions(WidgetWithAccessibility)]
            struct Sample {
                accessibility: Accessibility,
                common: WidgetCommon,
            }
        })
        .unwrap(),
    );
    // The trait has required functions, so it's always implemented by hand.
    assert!(!code.contains("WidgetWithAccessibility for"), "{code}");
    assert!(
        code.contains(
            "fn as_widget_with_accessibility ( & self ) -> :: core :: option :: Option < \
             & dyn :: widgem :: declarative :: accessibility :: WidgetWithAccessibility > { \
             :: core :: option :: Option :: Some ( self ) }"
        ),
        "{code}"
    );
    assert!(
        code.contains(
            "fn as_widget_with_accessibility_mut ( & mut self ) -> :: core :: option :: \
             Option < & mut dyn :: widgem :: declarative :: accessibility :: \
             WidgetWithAccessibility > { :: core :: option :: Option :: Some ( self ) }"
        ),
        "{code}"
    );
    assert!(
        code.contains("flags |= self . accessibility . update ( __new_accessibility ) ;"),
        "{code}"
    );
}

#[test]
fn accessibility_field_requires_manual_implementation() {
    assert_eq!(
        error(quote! {
            struct Sample {
                accessibility: Accessibility,
                common: WidgetCommon,
            }
        }),
        "a `Accessibility` field requires `#[extensions(WidgetWithAccessibility)]`: \
         the widget implements the trait by hand"
    );
    assert_eq!(
        error(quote! {
            #[extensions(WidgetWithAccessibility)]
            struct Sample {
                common: WidgetCommon,
            }
        }),
        "extension `WidgetWithAccessibility` requires a field of type `Accessibility`"
    );
}

#[test]
fn extensions_are_not_generated_by_default() {
    let code = text(
        expand(quote! {
            #[extensions()]
            struct Sample {
                common: WidgetCommon,
            }
        })
        .unwrap(),
    );
    assert!(!code.contains("as_widget_with_size_hint"), "{code}");
    assert!(!code.contains("as_widget_with_draw"), "{code}");
    assert!(!code.contains("as_widget_with_accessibility"), "{code}");
}

#[test]
fn extensions_attribute_errors() {
    assert_eq!(
        error(quote! {
            #[extensions(WidgetWithSizeHint, WidgetWithSizeHint)]
            struct Sample {
                common: WidgetCommon,
            }
        }),
        "duplicate extension `WidgetWithSizeHint`"
    );
    assert_eq!(
        error(quote! {
            #[extensions(WidgetWithSizeHint)]
            #[extensions(WidgetWithSizeHint)]
            struct Sample {
                common: WidgetCommon,
            }
        }),
        "duplicate extension `WidgetWithSizeHint`"
    );
    assert_eq!(
        error(quote! {
            #[extensions(WidgetWithMouseEvents, WidgetWithMouseEvents)]
            struct Sample {
                mouse: MouseEvents,
                common: WidgetCommon,
            }
        }),
        "duplicate extension `WidgetWithMouseEvents`"
    );
    // Traits with required state are enabled by a field.
    assert_eq!(
        error(quote! {
            #[extensions(WidgetWithStyle)]
            struct Sample {
                common: WidgetCommon,
            }
        }),
        "extension `WidgetWithStyle` requires a field of type `Style`"
    );
    assert_eq!(
        error(quote! {
            #[extensions(WidgetWithFocus)]
            struct Sample {
                common: WidgetCommon,
            }
        }),
        "unknown extension `WidgetWithFocus` (supported: `WidgetWithSizeHint`, \
         `WidgetWithDraw`, `WidgetWithMouseEvents`, `WidgetWithKeyEvents`, `WidgetWithStyle`, \
         `WidgetWithAccessibility`)"
    );
    for input in [
        quote! {
            #[extensions]
            struct Sample {
                common: WidgetCommon,
            }
        },
        quote! {
            #[extensions(layout::WidgetWithSizeHint)]
            struct Sample {
                common: WidgetCommon,
            }
        },
    ] {
        assert!(expand(input).is_err());
    }
}

#[test]
fn update_returns_flags() {
    let code = text(
        expand(quote! {
            struct Sample {
                #[required]
                title: String,
                size: Property<u32>,
                mouse: MouseEvents,
                style: Style,
                common: WidgetCommon,
            }
        })
        .unwrap(),
    );
    assert!(
        code.contains(
            "-> :: core :: result :: Result < :: widgem :: declarative :: widget :: UpdateFlags , \
             :: widgem :: declarative :: widget :: TypeMismatch"
        ),
        "{code}"
    );
    assert!(
        code.contains(
            "let mut flags = :: widgem :: declarative :: widget :: UpdateFlags :: empty ( ) ; \
             flags |= :: widgem :: declarative :: widget :: update_field ( & mut self . title , \
             __new_title ) ; \
             flags |= self . size . reconcile ( :: core :: clone :: Clone :: clone ( __new_size ) \
             ) ; \
             flags |= self . mouse . update ( __new_mouse ) ; \
             flags |= self . style . update ( __new_style ) ; \
             flags |= self . common . update ( __new_common ) ; \
             :: core :: result :: Result :: Ok ( flags )"
        ),
        "{code}"
    );
}
