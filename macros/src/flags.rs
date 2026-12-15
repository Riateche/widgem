//! The `#[flags(..)]` attribute of widget structs.

use syn::{Attribute, Error, Ident, Result, Token, punctuated::Punctuated};

#[cfg(test)]
mod tests;

/// Name of the flag of atomic widgets.
pub const ATOMIC: &str = "atomic";

/// Returns the flags listed in the `#[flags(..)]` attributes: names of `WidgetFlags` constants.
pub fn parse_flags(attrs: &[Attribute]) -> Result<Vec<Ident>> {
    let mut flags = Vec::<Ident>::new();
    for attr in attrs {
        if !attr.path().is_ident("flags") {
            continue;
        }
        let list = attr.parse_args_with(Punctuated::<Ident, Token![,]>::parse_terminated)?;
        for flag in list {
            if flags.contains(&flag) {
                return Err(Error::new_spanned(
                    &flag,
                    format!("duplicate flag `{flag}`"),
                ));
            }
            flags.push(flag);
        }
    }
    Ok(flags)
}
