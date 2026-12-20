//! Implementation of `#[derive(Render)]`.

use {
    crate::flags::{ATOMIC, parse_flags},
    proc_macro2::TokenStream,
    quote::quote,
    syn::{DeriveInput, Error, Result},
};

#[cfg(test)]
mod tests;

/// Generates the code for `#[derive(Render)]`.
pub fn expand(input: TokenStream) -> Result<TokenStream> {
    let input: DeriveInput = syn::parse2(input)?;
    let flags = parse_flags(&input.attrs)?;
    if !flags.iter().any(|flag| flag == ATOMIC) {
        return Err(Error::new_spanned(
            &input.ident,
            "`Render` can only be derived for atomic widgets: \
             add `#[flags(atomic)]` or implement `Render` manually",
        ));
    }

    let name = &input.ident;
    let (impl_generics, type_generics, where_clause) = input.generics.split_for_impl();
    let message = format!("{name} is an atomic widget and cannot be rendered");
    Ok(quote! {
        impl #impl_generics ::widgem::declarative::widget::Render
            for #name #type_generics #where_clause
        {
            fn render(
                &self,
                _ctx: &mut ::widgem::declarative::render_context::RenderContext<'_>,
            ) -> ::widgem::__anyhow::Result<::widgem::declarative::render_output::RenderOutput> {
                ::core::result::Result::Err(::widgem::__anyhow::Error::msg(#message))
            }
        }
    })
}
