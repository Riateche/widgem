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
            #[property(required)]
            text: Property<String>,
            value: property::ObservableProperty<String>,
            icon: Property<Option<String>>,
            is_checked: ObservableProperty<bool>,
            triggered: EventEmitter<()>,
            pressed: bool,
            common: WidgetCommon,
        }
    });
    assert_eq!(
        names(&signatures),
        [
            "new",
            "text",
            "value",
            "with_value",
            "bind_value",
            "on_value_changed",
            "on_value_change_requested",
            "icon",
            "with_icon",
            "is_checked",
            "with_checked",
            "bind_checked",
            "on_checked_changed",
            "on_checked_change_requested",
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
fn is_prefix_is_only_kept_in_getter() {
    let signatures = signatures(quote! {
        struct Sample {
            is_open: ObservableProperty<bool>,
            #[property(required)]
            is_modal: Property<bool>,
            // Not a prefix.
            island: Property<String>,
            is_: Property<u32>,
            is_done: EventEmitter<()>,
            common: WidgetCommon,
        }
    });
    assert_eq!(
        names(&signatures),
        [
            "new",
            "is_open",
            "with_open",
            "bind_open",
            "on_open_changed",
            "on_open_change_requested",
            "is_modal",
            "island",
            "with_island",
            "is_",
            "with_is_",
            "on_is_done",
            "forward_is_done",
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
            #[property(required)]
            count: Property<u32>,
            state: Vec<u8>,
            #[property(required)]
            title: Property<String>,
            #[property(required)]
            items: Property<Vec<String>>,
            #[property(required)]
            icon: Property<Option<String>>,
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
fn new_binds_required_observable_properties() {
    let input = quote! {
        struct Sample {
            #[property(required)]
            title: Property<String>,
            #[property(required)]
            value: ObservableProperty<String>,
            #[property(required)]
            is_checked: ObservableProperty<bool>,
            size: ObservableProperty<u32>,
            common: WidgetCommon,
        }
    };
    let signatures = signatures(input.clone());
    assert_eq!(
        signature(&signatures, "new").args,
        [
            "& :: widgem :: build_context :: BuildContext < '_ >",
            "impl :: core :: convert :: Into < String >",
            ":: widgem :: bind :: Bind < __W , String >",
            ":: widgem :: bind :: Bind < __W , bool >",
        ]
    );
    let names: Vec<&str> = signatures.iter().map(|s| s.name.as_str()).collect();
    // A required property has neither `with_` nor `bind_`, but it has its events.
    assert!(!names.contains(&"with_value"), "{names:?}");
    assert!(!names.contains(&"bind_value"), "{names:?}");
    assert!(!names.contains(&"bind_checked"), "{names:?}");
    assert!(names.contains(&"on_value_changed"), "{names:?}");
    assert!(names.contains(&"on_checked_change_requested"), "{names:?}");
    assert!(names.contains(&"bind_size"), "{names:?}");

    let code = expand(input).unwrap().to_string();
    assert!(
        code.contains("pub fn new < __W : :: widgem :: widget :: Widget > ("),
        "{code}"
    );
    assert!(
        code.contains("value : :: widgem :: property :: ObservableProperty :: bound (ctx , value)"),
        "{code}"
    );
    assert!(
        code.contains(
            "is_checked : :: widgem :: property :: ObservableProperty :: bound (ctx , is_checked)"
        ),
        "{code}"
    );
}

#[test]
fn getter_types() {
    let signatures = signatures(quote! {
        struct Sample {
            #[property(required)]
            title: Property<String>,
            #[property(required)]
            count: Property<u32>,
            #[property(required)]
            items: Property<Vec<String>>,
            #[property(required, copy)]
            orientation: Property<Orientation>,
            icon: Property<Option<String>>,
            size: Property<Option<u32>>,
            font: Property<Option<Font>>,
            #[property(copy)]
            color: Property<Option<Color>>,
            is_visible: Property<bool>,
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
    assert_eq!(output("is_visible"), "bool");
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
            is_visible: Property<bool>,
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
fn skip_builder_only_skips_methods_that_specify_value() {
    let input = quote! {
        struct Sample {
            #[property(default = 5, skip_builder)]
            size: Property<u32>,
            common: WidgetCommon,
        }
    };
    assert_eq!(
        names(&signatures(input.clone())),
        ["new", "size", "update", "clone_box", "common", "common_mut"]
    );
    let code = text(expand(input).unwrap());
    assert!(code.contains("Property :: unspecified ( 5 )"), "{code}");
    assert!(code.contains("self . size . update"), "{code}");

    let signatures = signatures(quote! {
        struct Sample {
            #[property(skip_builder)]
            size: ObservableProperty<u32>,
            common: WidgetCommon,
        }
    });
    assert_eq!(
        names(&signatures)[..4],
        ["new", "size", "on_size_changed", "on_size_change_requested"]
    );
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
        "& :: widgem :: widget :: WidgetCommon"
    );
    assert_eq!(
        signature(&signatures, "common_mut").output,
        "& mut :: widgem :: widget :: WidgetCommon"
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
        quote! { struct Sample { size: u32 } },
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
}

#[test]
fn pseudoclass_field() {
    let output = expand(quote! {
        struct Sample {
            #[pseudoclass(active)]
            is_active: bool,
            common: WidgetCommon,
        }
    })
    .unwrap();
    let code = text(&output);
    assert!(
        code.contains(
            "fn pseudoclasses ( & self ) -> :: widgem :: style :: PseudoClasses { \
             let mut result = :: widgem :: style :: PseudoClasses :: empty ( ) ; \
             result . set ( :: widgem :: style :: PseudoClasses :: ACTIVE , self . \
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
fn selected_pseudoclass_of_property() {
    let input = quote! {
        struct Sample {
            #[pseudoclass(selected)]
            is_selected: Property<bool>,
            common: WidgetCommon,
        }
    };
    let code = text(expand(input).unwrap());
    assert!(
        code.contains(
            "result . set ( :: widgem :: style :: PseudoClasses :: SELECTED , * self . \
             is_selected . get ( ) ) ;"
        ),
        "{code}"
    );
}

#[test]
fn pseudoclass_of_property() {
    let input = quote! {
        struct Sample {
            #[pseudoclass(checked)]
            is_checked: ObservableProperty<bool>,
            #[pseudoclass(active)]
            is_down: Property<bool>,
            common: WidgetCommon,
        }
    };
    let code = text(expand(input.clone()).unwrap());
    assert!(
        code.contains(
            "fn pseudoclasses ( & self ) -> :: widgem :: style :: PseudoClasses { \
             let mut result = :: widgem :: style :: PseudoClasses :: empty ( ) ; \
             result . set ( :: widgem :: style :: PseudoClasses :: CHECKED , * self . \
             is_checked . get ( ) ) ; \
             result . set ( :: widgem :: style :: PseudoClasses :: ACTIVE , * self . \
             is_down . get ( ) ) ; \
             result }"
        ),
        "{code}"
    );
    // A change of the value is a change of the style.
    assert!(
        code.contains(
            "flags |= { let old_value = * self . is_checked . get ( ) ; \
             let mut flags = self . is_checked . update ( __new_is_checked ) ; \
             if old_value != * self . is_checked . get ( ) { \
             flags |= :: widgem :: widget :: UpdateFlags :: style_modified ; } \
             flags } ;"
        ),
        "{code}"
    );
    // The fields are still properties.
    let signatures = signatures(input);
    let names = names(&signatures);
    for name in [
        "is_checked",
        "with_checked",
        "bind_checked",
        "on_checked_changed",
        "is_down",
        "with_down",
        "pseudoclasses",
    ] {
        assert!(names.contains(&name), "{name}: {names:?}");
    }
}

#[test]
fn checked_pseudoclass_of_hidden_field() {
    let code = text(
        expand(quote! {
            struct Sample {
                #[pseudoclass(checked)]
                is_on: bool,
                common: WidgetCommon,
            }
        })
        .unwrap(),
    );
    assert!(
        code.contains(
            "result . set ( :: widgem :: style :: PseudoClasses :: CHECKED , self . is_on ) ;"
        ),
        "{code}"
    );
}

#[test]
fn pseudoclasses_are_not_generated_by_default() {
    let code = text(
        expand(quote! {
            struct Sample {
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
                is_active: Property<u32>,
            }
        },
        quote! {
            struct Sample {
                #[pseudoclass(checked)]
                is_checked: ObservableProperty<Option<bool>>,
            }
        },
        quote! {
            struct Sample {
                #[pseudoclass(active)]
                is_active: Option<bool>,
            }
        },
        quote! {
            struct Sample {
                #[pseudoclass(active)]
                is_active: u32,
            }
        },
    ] {
        assert_eq!(
            error(input),
            "`#[pseudoclass]` can only be used on a field of type `bool`, \
             `Property<bool>` or `ObservableProperty<bool>`"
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
                    #[pseudoclass(#name)]
                    state: bool,
                }
            }),
            "unknown pseudo-class: a widget can only report `active`, `checked` and `selected`"
        );
    }
    assert_eq!(
        error(quote! {
            struct Sample {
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
                #[property(required)]
                item: Property<T>,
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
            "impl < T : Item > :: widgem :: widget :: Widget for Sample < T > \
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
fn plain_field_is_hidden_state() {
    let input = quote! {
        struct Sample {
            text: String,
            state: Option<Property<u32>>,
            common: WidgetCommon,
        }
    };
    assert_eq!(
        names(&signatures(input.clone())),
        ["new", "update", "clone_box", "common", "common_mut"]
    );
    let code = text(expand(input).unwrap());
    assert!(
        code.contains("text : :: core :: default :: Default :: default ( )"),
        "{code}"
    );
    assert!(code.contains("text : _"), "{code}");
}

#[test]
fn property_types_are_used_in_new() {
    let code = text(
        expand(quote! {
            struct Sample {
                #[property(required)]
                title: Property<String>,
                #[property(default = 5)]
                size: ObservableProperty<u32>,
                common: WidgetCommon,
            }
        })
        .unwrap(),
    );
    let module = ":: widgem :: property ::";
    for field in [
        format!(
            "title : {module} Property :: specified ( :: core :: convert :: Into :: into ( title ) )"
        ),
        format!("size : {module} ObservableProperty :: unspecified ( 5 )"),
    ] {
        assert!(code.contains(&field), "{code}");
    }
}

#[test]
fn event_types_of_observable_property() {
    let signatures = signatures(quote! {
        struct Sample {
            icon: ObservableProperty<Option<String>>,
            common: WidgetCommon,
        }
    });
    for name in ["on_icon_changed", "on_icon_change_requested"] {
        assert_eq!(
            signature(&signatures, name).args[2],
            "impl :: widgem :: event :: Handler < __W , Option < String > >"
        );
    }
    assert_eq!(
        signature(&signatures, "bind_icon").args[2],
        ":: widgem :: bind :: Bind < __W , Option < String > >"
    );
}

#[test]
fn property_attribute_requires_property_type() {
    for ty in [
        quote! { String },
        quote! { EventEmitter<()> },
        quote! { KeyEvents },
        quote! { WidgetCommon },
    ] {
        for args in [quote! { required }, quote! { copy }] {
            assert_eq!(
                error(quote! {
                    struct Sample {
                        #[property(#args)]
                        field: #ty,
                        common: WidgetCommon,
                    }
                }),
                "`#[property]` can only be used on a field of type `Property<T>` \
                 or `ObservableProperty<T>`"
            );
        }
    }
    assert_eq!(
        error(quote! {
            struct Sample {
                #[property(copy)]
                #[property(copy)]
                mode: Property<Mode>,
                common: WidgetCommon,
            }
        }),
        "duplicate `#[property]`"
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
        "unknown argument: expected `required`, `copy`, `skip_builder` or `default = <expression>`"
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
                #[property(skip_builder, skip_builder)]
                size: Property<u32>,
                common: WidgetCommon,
            }
        }),
        "duplicate `skip_builder`"
    );
    assert_eq!(
        error(quote! {
            struct Sample {
                #[property(required, skip_builder)]
                size: Property<u32>,
                common: WidgetCommon,
            }
        }),
        "a required property doesn't have a builder method"
    );
    assert_eq!(
        error(quote! {
            struct Sample {
                #[property(required, default = 1)]
                size: Property<u32>,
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
    assert_eq!(
        error(quote! {
            struct Sample {
                #[property(required, required)]
                size: Property<u32>,
                common: WidgetCommon,
            }
        }),
        "duplicate `required`"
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
fn menu_item_extension() {
    let cast_methods = "fn as_menu_item ( & self ) -> :: core :: option :: Option < & dyn \
         :: widgem :: menu :: MenuItem > \
         { :: core :: option :: Option :: Some ( self ) } \
         fn as_menu_item_mut ( & mut self ) -> :: core :: option :: Option < & mut dyn \
         :: widgem :: menu :: MenuItem > \
         { :: core :: option :: Option :: Some ( self ) }";
    let state_access = "impl :: core :: convert :: AsRef \
         < :: widgem :: menu :: MenuItemEvents > for Sample { \
         fn as_ref ( & self ) -> & :: widgem :: menu :: MenuItemEvents { \
         & self . item } }";
    let trait_impl = "impl :: widgem :: menu :: MenuItem for Sample { }";

    let derived = text(
        expand(quote! {
            struct Sample {
                #[derive_extension]
                item: MenuItemEvents,
                common: WidgetCommon,
            }
        })
        .unwrap(),
    );
    assert!(derived.contains(cast_methods), "{derived}");
    assert!(derived.contains(state_access), "{derived}");
    assert!(derived.contains(trait_impl), "{derived}");
    assert!(
        derived.contains("flags |= self . item . update ( __new_item ) ;"),
        "{derived}"
    );
    assert!(
        derived.contains("item : :: core :: default :: Default :: default ( )"),
        "{derived}"
    );

    // The trait is implemented by hand.
    let provided = text(
        expand(quote! {
            struct Sample {
                #[provide_extension]
                item: MenuItemEvents,
                common: WidgetCommon,
            }
        })
        .unwrap(),
    );
    assert!(provided.contains(cast_methods), "{provided}");
    assert!(provided.contains(state_access), "{provided}");
    assert!(!provided.contains("MenuItem for"), "{provided}");

    // The state is accessed by hand as well.
    let listed = text(
        expand(quote! {
            #[derive_extensions(MenuItem)]
            struct Sample {
                item: MenuItemEvents,
                common: WidgetCommon,
            }
        })
        .unwrap(),
    );
    assert!(listed.contains(cast_methods), "{listed}");
    assert!(listed.contains(trait_impl), "{listed}");
    assert!(!listed.contains("AsRef"), "{listed}");
}

#[test]
fn extension_trait_fields() {
    let output = expand(quote! {
        struct Sample {
            #[derive_extension]
            mouse: MouseEvents,
            #[derive_extension]
            keys: input::KeyEvents,
            common: WidgetCommon,
        }
    })
    .unwrap();
    let code = text(&output);
    assert!(
        code.contains(
            "impl :: core :: convert :: AsRef < :: widgem :: input :: MouseEvents > \
             for Sample { \
             fn as_ref ( & self ) -> & :: widgem :: input :: MouseEvents { \
             & self . mouse } } \
             impl :: core :: convert :: AsMut < :: widgem :: input :: MouseEvents > \
             for Sample { \
             fn as_mut ( & mut self ) -> & mut :: widgem :: input :: MouseEvents { \
             & mut self . mouse } }"
        ),
        "{code}"
    );
    assert!(
        code.contains(
            "impl :: core :: convert :: AsRef < :: widgem :: input :: KeyEvents > \
             for Sample { \
             fn as_ref ( & self ) -> & :: widgem :: input :: KeyEvents { \
             & self . keys } }"
        ),
        "{code}"
    );
    for trait_name in ["WidgetWithMouseEvents", "WidgetWithKeyEvents"] {
        let trait_impl = format!("impl :: widgem :: input :: {trait_name} for Sample {{ }}");
        assert!(code.contains(&trait_impl), "{code}");
    }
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
                ":: core :: option :: Option < & dyn :: widgem :: input :: \
                 WidgetWithMouseEvents >"
                    .to_string()
            ),
            (
                "as_widget_with_mouse_events_mut".to_string(),
                ":: core :: option :: Option < & mut dyn :: widgem :: input :: \
                 WidgetWithMouseEvents >"
                    .to_string()
            ),
            (
                "as_widget_with_key_events".to_string(),
                ":: core :: option :: Option < & dyn :: widgem :: input :: \
                 WidgetWithKeyEvents >"
                    .to_string()
            ),
            (
                "as_widget_with_key_events_mut".to_string(),
                ":: core :: option :: Option < & mut dyn :: widgem :: input :: \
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
            #[derive_extension]
            style: Style,
            common: WidgetCommon,
        }
    })
    .unwrap();
    let code = text(&output);
    assert!(
        code.contains(
            "impl :: core :: convert :: AsRef < :: widgem :: style :: Style > \
             for Sample { \
             fn as_ref ( & self ) -> & :: widgem :: style :: Style { \
             & self . style } }"
        ),
        "{code}"
    );
    assert!(
        code.contains("impl :: widgem :: style :: WidgetWithStyle for Sample { }"),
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
             :: style :: WidgetWithStyle > { \
             :: core :: option :: Option :: Some ( self ) }"
        ),
        "{code}"
    );

    assert_eq!(
        error(quote! {
            struct Sample {
                #[derive_extension]
                first: Style,
                #[derive_extension]
                second: style::Style,
                common: WidgetCommon,
            }
        }),
        "a widget cannot have more than one `Style` field"
    );
}

#[test]
fn extension_trait_field_errors() {
    assert_eq!(
        error(quote! {
            struct Sample {
                #[derive_extension]
                first: MouseEvents,
                #[provide_extension]
                second: MouseEvents,
                common: WidgetCommon,
            }
        }),
        "a widget cannot have more than one `MouseEvents` field"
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
             style :: StyleComputer > { \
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
fn provide_extensions_attribute() {
    let code = text(
        expand(quote! {
            #[provide_extensions(WidgetWithSizeHint)]
            struct Sample {
                common: WidgetCommon,
            }
        })
        .unwrap(),
    );
    assert!(
        code.contains(
            "fn as_widget_with_size_hint ( & self ) -> :: core :: option :: Option < \
             & dyn :: widgem :: layout :: WidgetWithSizeHint > { \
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
fn provide_extensions_with_many_traits() {
    let code = text(
        expand(quote! {
            #[provide_extensions(WidgetWithSizeHint, WidgetWithDraw)]
            struct Sample {
                common: WidgetCommon,
            }
        })
        .unwrap(),
    );
    assert!(code.contains("fn as_widget_with_size_hint"), "{code}");
    assert!(
        code.contains(
            "fn as_widget_with_draw ( & self ) -> :: core :: option :: Option < \
             & dyn :: widgem :: draw :: WidgetWithDraw > { \
             :: core :: option :: Option :: Some ( self ) }"
        ),
        "{code}"
    );
    // The trait itself is implemented by hand.
    assert!(!code.contains("fn draw"), "{code}");
    assert!(!code.contains("WidgetWithDraw for"), "{code}");
}

#[test]
fn provide_scroll_requests_extension() {
    let code = text(
        expand(quote! {
            #[provide_extensions(WidgetWithScrollRequests)]
            struct Sample {
                common: WidgetCommon,
            }
        })
        .unwrap(),
    );
    assert!(
        code.contains(
            "fn as_widget_with_scroll_requests_mut ( & mut self ) -> \
             :: core :: option :: Option < & mut dyn :: widgem :: layout :: \
             WidgetWithScrollRequests > { :: core :: option :: Option :: Some ( self ) }"
        ),
        "{code}"
    );
    // The trait itself is implemented by hand.
    assert!(!code.contains("WidgetWithScrollRequests for"), "{code}");
}

#[test]
fn provide_layout_extension() {
    let code = text(
        expand(quote! {
            #[provide_extensions(WidgetWithLayout)]
            struct Sample {
                common: WidgetCommon,
            }
        })
        .unwrap(),
    );
    assert!(
        code.contains(
            "fn as_widget_with_layout ( & self ) -> :: core :: option :: Option < \
             & dyn :: widgem :: layout :: WidgetWithLayout > { \
             :: core :: option :: Option :: Some ( self ) }"
        ),
        "{code}"
    );
    assert!(!code.contains("as_widget_with_layout_mut"), "{code}");
    // The trait itself is implemented by hand.
    assert!(!code.contains("WidgetWithLayout for"), "{code}");
}

/// Checks which parts of the support of `WidgetWithMouseEvents` are generated.
#[track_caller]
fn check_mouse_events(input: TokenStream, has_accessors: bool, has_trait: bool) {
    let code = text(expand(input).unwrap());
    let state = ":: widgem :: input :: MouseEvents";
    for accessor in ["AsRef", "AsMut"] {
        let accessor_impl = format!("impl :: core :: convert :: {accessor} < {state} > for Sample");
        assert_eq!(code.contains(&accessor_impl), has_accessors, "{code}");
    }
    assert_eq!(
        code.contains("impl :: widgem :: input :: WidgetWithMouseEvents for Sample { }"),
        has_trait,
        "{code}"
    );
    // The rest is always generated.
    assert!(
        code.contains(
            "fn as_widget_with_mouse_events ( & self ) -> :: core :: option :: Option < \
             & dyn :: widgem :: input :: WidgetWithMouseEvents > { \
             :: core :: option :: Option :: Some ( self ) }"
        ),
        "{code}"
    );
    assert!(
        code.contains(
            "fn as_widget_with_mouse_events_mut ( & mut self ) -> :: core :: option :: Option < \
             & mut dyn :: widgem :: input :: WidgetWithMouseEvents > { \
             :: core :: option :: Option :: Some ( self ) }"
        ),
        "{code}"
    );
    assert!(
        code.contains("flags |= self . mouse . update ( __new_mouse ) ;"),
        "{code}"
    );
}

#[test]
fn attributes_select_generated_impls() {
    check_mouse_events(
        quote! {
            struct Sample {
                #[derive_extension]
                mouse: MouseEvents,
                common: WidgetCommon,
            }
        },
        true,
        true,
    );
    check_mouse_events(
        quote! {
            struct Sample {
                #[provide_extension]
                mouse: MouseEvents,
                common: WidgetCommon,
            }
        },
        true,
        false,
    );
    check_mouse_events(
        quote! {
            #[derive_extensions(WidgetWithMouseEvents)]
            struct Sample {
                mouse: MouseEvents,
                common: WidgetCommon,
            }
        },
        false,
        true,
    );
    check_mouse_events(
        quote! {
            #[provide_extensions(WidgetWithMouseEvents)]
            struct Sample {
                mouse: MouseEvents,
                common: WidgetCommon,
            }
        },
        false,
        false,
    );
}

#[test]
fn struct_attributes_do_not_require_state_field() {
    let code = text(
        expand(quote! {
            #[derive_extensions(WidgetWithKeyEvents, WidgetWithMouseEvents)]
            #[provide_extensions(WidgetWithStyle)]
            struct Sample {
                common: WidgetCommon,
            }
        })
        .unwrap(),
    );
    assert!(
        code.contains("WidgetWithKeyEvents for Sample { }"),
        "{code}"
    );
    assert!(
        code.contains("WidgetWithMouseEvents for Sample { }"),
        "{code}"
    );
    assert!(code.contains("fn as_widget_with_style"), "{code}");
    assert!(!code.contains("WidgetWithStyle for"), "{code}");
    assert!(!code.contains("AsRef"), "{code}");
    assert!(!code.contains("AsMut"), "{code}");
}

#[test]
fn builder_only_traits() {
    let names = [
        "WidgetWithItemStyle",
        "WidgetWithBackground",
        "WidgetWithLayoutStyle",
    ];
    let idents = names.map(|name| format_ident!("{name}"));
    let code = text(
        expand(quote! {
            #[derive_extensions(#(#idents),*)]
            struct Sample {
                common: WidgetCommon,
            }
        })
        .unwrap(),
    );
    for name in names {
        let trait_impl = format!("impl :: widgem :: style :: {name} for Sample {{ }}");
        assert!(code.contains(&trait_impl), "{code}");
    }
    assert!(!code.contains("as_widget_with"), "{code}");
    for (name, ident) in names.iter().zip(&idents) {
        assert_eq!(
            error(quote! {
                #[provide_extensions(#ident)]
                struct Sample {
                    common: WidgetCommon,
                }
            }),
            format!(
                "`#[provide_extensions({name})]` has no effect: \
                 use `#[derive_extensions({name})]` or implement the trait by hand \
                 without an attribute"
            )
        );
    }
}

#[test]
fn state_field_must_be_enabled_by_attribute() {
    assert_eq!(
        error(quote! {
            #[derive_extensions(WidgetWithKeyEvents)]
            struct Sample {
                mouse: MouseEvents,
                common: WidgetCommon,
            }
        }),
        "a `MouseEvents` field must be annotated with `#[derive_extension]` or `#[provide_extension]`, \
         or `WidgetWithMouseEvents` must be listed in `#[derive_extensions(..)]` or \
         `#[provide_extensions(..)]` of the struct"
    );
}

#[test]
fn derive_and_provide_field_attribute_errors() {
    for input in [
        quote! {
            struct Sample {
                #[derive_extension]
                #[property(required)]
                text: Property<String>,
                common: WidgetCommon,
            }
        },
        quote! {
            struct Sample {
                #[provide_extension]
                size: Property<u32>,
                common: WidgetCommon,
            }
        },
        quote! {
            struct Sample {
                #[derive_extension]
                common: WidgetCommon,
            }
        },
    ] {
        assert_eq!(
            error(input),
            "`#[derive_extension]` and `#[provide_extension]` can only be used on a field of type `MouseEvents`, \
             `KeyEvents`, `Style`, `Accessibility`, `MenuItemEvents`"
        );
    }
    for attrs in [
        quote! { #[derive_extension] #[derive_extension] },
        quote! { #[derive_extension] #[provide_extension] },
        quote! { #[provide_extension] #[provide_extension] },
    ] {
        assert_eq!(
            error(quote! {
                struct Sample {
                    #attrs
                    style: Style,
                    common: WidgetCommon,
                }
            }),
            "a field can only have one `#[derive_extension]` or `#[provide_extension]` attribute"
        );
    }
    for attr in [
        quote! { #[derive_extension(WidgetWithStyle)] },
        quote! { #[provide_extension(WidgetWithStyle)] },
    ] {
        assert!(
            expand(quote! {
                struct Sample {
                    #attr
                    style: Style,
                    common: WidgetCommon,
                }
            })
            .is_err()
        );
    }
}

#[test]
fn extension_impls_are_generic() {
    let code = text(
        expand(quote! {
            struct Sample<T: Item> where T: Clone {
                #[derive_extension]
                style: Style,
                item: T,
                common: WidgetCommon,
            }
        })
        .unwrap(),
    );
    for trait_name in [
        ":: core :: convert :: AsRef < :: widgem :: style :: Style >",
        ":: core :: convert :: AsMut < :: widgem :: style :: Style >",
        ":: widgem :: style :: WidgetWithStyle",
    ] {
        let header = format!("impl < T : Item > {trait_name} for Sample < T > where T : Clone {{");
        assert!(code.contains(&header), "{code}");
    }
}

#[test]
fn accessibility_field() {
    let code = text(
        expand(quote! {
            struct Sample {
                #[provide_extension]
                accessibility: Accessibility,
                common: WidgetCommon,
            }
        })
        .unwrap(),
    );
    assert!(!code.contains("WidgetWithAccessibility for"), "{code}");
    assert!(code.contains("fn as_widget_with_accessibility ("), "{code}");
    assert!(
        code.contains("fn as_widget_with_accessibility_mut ("),
        "{code}"
    );
    assert!(
        code.contains("flags |= self . accessibility . update ( __new_accessibility ) ;"),
        "{code}"
    );
}

#[test]
fn traits_with_required_functions_cannot_be_derived() {
    for input in [
        quote! {
            struct Sample {
                #[derive_extension]
                accessibility: Accessibility,
                common: WidgetCommon,
            }
        },
        quote! {
            #[derive_extensions(WidgetWithAccessibility)]
            struct Sample {
                accessibility: Accessibility,
                common: WidgetCommon,
            }
        },
    ] {
        assert_eq!(
            error(input),
            "`WidgetWithAccessibility` cannot be derived because it has required functions: \
             use `#[provide_extension]` or `#[provide_extensions(WidgetWithAccessibility)]` \
             and implement the trait by hand"
        );
    }
    for name in [
        "WidgetWithSizeHint",
        "WidgetWithLayout",
        "WidgetWithScrollRequests",
        "WidgetWithDraw",
    ] {
        let ident = format_ident!("{name}");
        assert_eq!(
            error(quote! {
                #[derive_extensions(#ident)]
                struct Sample {
                    common: WidgetCommon,
                }
            }),
            format!(
                "`{name}` cannot be derived because it has required functions: \
                 use `#[provide_extensions({name})]` and implement the trait by hand"
            )
        );
    }
}

#[test]
fn extensions_are_not_generated_by_default() {
    let code = text(
        expand(quote! {
            #[derive_extensions()]
            #[provide_extensions()]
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
            #[provide_extensions(WidgetWithSizeHint, WidgetWithSizeHint)]
            struct Sample {
                common: WidgetCommon,
            }
        }),
        "duplicate extension `WidgetWithSizeHint`"
    );
    assert_eq!(
        error(quote! {
            #[provide_extensions(WidgetWithSizeHint)]
            #[provide_extensions(WidgetWithSizeHint)]
            struct Sample {
                common: WidgetCommon,
            }
        }),
        "duplicate extension `WidgetWithSizeHint`"
    );
    assert_eq!(
        error(quote! {
            #[provide_extensions(WidgetWithMouseEvents, WidgetWithMouseEvents)]
            struct Sample {
                mouse: MouseEvents,
                common: WidgetCommon,
            }
        }),
        "duplicate extension `WidgetWithMouseEvents`"
    );
    assert_eq!(
        error(quote! {
            #[derive_extensions(WidgetWithMouseEvents)]
            #[provide_extensions(WidgetWithMouseEvents)]
            struct Sample {
                mouse: MouseEvents,
                common: WidgetCommon,
            }
        }),
        "duplicate extension `WidgetWithMouseEvents`"
    );
    assert_eq!(
        error(quote! {
            #[provide_extensions(WidgetWithMouseEvents)]
            struct Sample {
                #[derive_extension]
                mouse: MouseEvents,
                common: WidgetCommon,
            }
        }),
        "duplicate extension `WidgetWithMouseEvents`"
    );
    assert_eq!(
        error(quote! {
            #[provide_extensions(WidgetWithFocus)]
            struct Sample {
                common: WidgetCommon,
            }
        }),
        "unknown extension `WidgetWithFocus` (supported: `WidgetWithMouseEvents`, \
         `WidgetWithKeyEvents`, `WidgetWithStyle`, `WidgetWithAccessibility`, `MenuItem`, \
         `WidgetWithSizeHint`, `WidgetWithLayout`, `WidgetWithScrollRequests`, \
         `WidgetWithDraw`, `WidgetWithItemStyle`, `WidgetWithBackground`, \
         `WidgetWithLayoutStyle`)"
    );
    for input in [
        quote! {
            #[provide_extensions]
            struct Sample {
                common: WidgetCommon,
            }
        },
        quote! {
            #[provide_extensions(layout::WidgetWithSizeHint)]
            struct Sample {
                common: WidgetCommon,
            }
        },
    ] {
        assert!(expand(input).is_err());
    }
}

#[test]
fn custom_update_attribute() {
    let code = text(
        expand(quote! {
            #[custom_update(Self::update_fields)]
            struct Sample {
                size: Property<u32>,
                common: WidgetCommon,
            }
        })
        .unwrap(),
    );
    assert!(
        code.contains("{ Self :: update_fields ( self , new , event ) }"),
        "{code}"
    );
    assert!(!code.contains("__new_size"), "{code}");
    assert_eq!(
        error(quote! {
            #[custom_update(Self::update_fields)]
            #[custom_update(Self::update_fields)]
            struct Sample {
                common: WidgetCommon,
            }
        }),
        "duplicate `#[custom_update]`"
    );
}

#[test]
fn skip_new_attribute() {
    let signatures = signatures(quote! {
        #[skip(new)]
        struct Sample {
            #[property(required)]
            size: Property<u32>,
            common: WidgetCommon,
        }
    });
    assert_eq!(
        names(&signatures),
        ["size", "update", "clone_box", "common", "common_mut"]
    );
    assert_eq!(
        error(quote! {
            #[skip(new)]
            #[skip(new)]
            struct Sample {
                common: WidgetCommon,
            }
        }),
        "duplicate `#[skip(new)]`"
    );
    assert_eq!(
        error(quote! {
            #[skip(update)]
            struct Sample {
                common: WidgetCommon,
            }
        }),
        "unknown argument: expected `new`"
    );
    assert_eq!(
        error(quote! {
            #[skip(new)]
            struct Sample {
                #[property(default = 5)]
                size: Property<u32>,
                common: WidgetCommon,
            }
        }),
        "`default` has no effect with `#[skip(new)]`: \
         set the default value in the hand-written `new`"
    );
}

#[test]
fn update_returns_flags() {
    let code = text(
        expand(quote! {
            struct Sample {
                #[property(required)]
                title: Property<String>,
                size: Property<u32>,
                #[derive_extension]
                mouse: MouseEvents,
                #[derive_extension]
                style: Style,
                common: WidgetCommon,
            }
        })
        .unwrap(),
    );
    assert!(
        code.contains(
            "-> :: core :: result :: Result < :: widgem :: widget :: UpdateFlags , \
             :: widgem :: widget :: TypeMismatch"
        ),
        "{code}"
    );
    assert!(
        code.contains(
            "let mut flags = :: widgem :: widget :: UpdateFlags :: empty ( ) ; \
             flags |= self . title . update ( __new_title ) ; \
             flags |= self . size . update ( __new_size ) ; \
             flags |= self . mouse . update ( __new_mouse ) ; \
             flags |= self . style . update ( __new_style ) ; \
             flags |= self . common . update ( __new_common ) ; \
             :: core :: result :: Result :: Ok ( flags )"
        ),
        "{code}"
    );
}
