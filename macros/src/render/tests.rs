use {
    super::*,
    crate::test_utils::text,
    syn::{File, Item},
};

#[test]
fn atomic_widget() {
    let output = expand(quote! {
        #[flags(atomic)]
        struct Text {
            text: String,
        }
    })
    .unwrap();
    let file: File = syn::parse2(output.clone()).unwrap();
    assert_eq!(file.items.len(), 1);
    assert!(matches!(file.items[0], Item::Impl(_)));
    let code = text(output);
    assert!(
        code.starts_with("impl :: widgem :: declarative :: widget :: Render for Text {"),
        "{code}"
    );
    assert!(
        code.contains("\"Text is an atomic widget and cannot be rendered\""),
        "{code}"
    );
}

#[test]
fn atomic_among_other_flags() {
    assert!(
        expand(quote! {
            #[flags(other, atomic)]
            struct Sample;
        })
        .is_ok()
    );
}

#[test]
fn generics_are_passed_through() {
    let code = text(
        expand(quote! {
            #[flags(atomic)]
            struct Sample<T: Item>(T) where T: Clone;
        })
        .unwrap(),
    );
    assert!(
        code.starts_with(
            "impl < T : Item > :: widgem :: declarative :: widget :: Render for Sample < T > \
             where T : Clone {"
        ),
        "{code}"
    );
}

#[test]
fn non_atomic_widget_is_rejected() {
    for input in [
        quote! { struct Sample; },
        quote! {
            #[flags()]
            struct Sample;
        },
        quote! {
            #[flags(other)]
            struct Sample;
        },
    ] {
        assert_eq!(
            expand(input).unwrap_err().to_string(),
            "`Render` can only be derived for atomic widgets: \
             add `#[flags(atomic)]` or implement `Render` manually"
        );
    }
}

#[test]
fn invalid_flags_are_rejected() {
    assert_eq!(
        expand(quote! {
            #[flags(atomic, atomic)]
            struct Sample;
        })
        .unwrap_err()
        .to_string(),
        "duplicate flag `atomic`"
    );
}
