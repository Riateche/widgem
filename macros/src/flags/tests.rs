use {
    super::*,
    quote::quote,
    syn::{DeriveInput, parse_quote},
};

fn flags(input: DeriveInput) -> Result<Vec<String>> {
    let flags = parse_flags(&input.attrs)?;
    Ok(flags.iter().map(|flag| flag.to_string()).collect())
}

#[test]
fn no_flags() {
    let input = parse_quote! {
        #[derive(Debug)]
        struct Sample;
    };
    assert!(flags(input).unwrap().is_empty());
}

#[test]
fn flags_are_collected_from_all_attributes() {
    let input = parse_quote! {
        #[flags(atomic, other,)]
        #[flags()]
        #[flags(third)]
        struct Sample;
    };
    assert_eq!(flags(input).unwrap(), ["atomic", "other", "third"]);
}

#[test]
fn duplicate_flag() {
    let input = parse_quote! {
        #[flags(atomic)]
        #[flags(atomic)]
        struct Sample;
    };
    assert_eq!(
        flags(input).unwrap_err().to_string(),
        "duplicate flag `atomic`"
    );
}

#[test]
fn invalid_syntax() {
    for attr in [
        quote! { #[flags] },
        quote! { #[flags = atomic] },
        quote! { #[flags(atomic = true)] },
        quote! { #[flags("atomic")] },
    ] {
        let input = parse_quote! {
            #attr
            struct Sample;
        };
        assert!(flags(input).is_err(), "{attr}");
    }
}
