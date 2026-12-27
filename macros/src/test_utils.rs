//! Helpers for tests of the macros.

use {
    proc_macro2::{Delimiter, Spacing, TokenStream, TokenTree},
    quote::ToTokens,
};

/// Converts tokens to text with a single space between all tokens,
/// e.g. `fn common ( & self ) -> & :: widgem :: Common { & self . common }`.
///
/// Characters of a multi-character operator (`::`, `->`, `|=`) and of a lifetime
/// are not separated.
pub(crate) fn text(tokens: impl ToTokens) -> String {
    let mut output = String::new();
    write_tokens(tokens.to_token_stream(), &mut output);
    output.truncate(output.trim_end().len());
    output
}

fn write_tokens(tokens: TokenStream, output: &mut String) {
    for token in tokens {
        match token {
            TokenTree::Group(group) => {
                let (open, close) = match group.delimiter() {
                    Delimiter::Parenthesis => ("( ", ") "),
                    Delimiter::Brace => ("{ ", "} "),
                    Delimiter::Bracket => ("[ ", "] "),
                    Delimiter::None => ("", ""),
                };
                output.push_str(open);
                write_tokens(group.stream(), output);
                output.push_str(close);
            }
            TokenTree::Punct(punct) => {
                output.push(punct.as_char());
                if punct.spacing() == Spacing::Alone {
                    output.push(' ');
                }
            }
            TokenTree::Ident(ident) => {
                output.push_str(&ident.to_string());
                output.push(' ');
            }
            TokenTree::Literal(literal) => {
                output.push_str(&literal.to_string());
                output.push(' ');
            }
        }
    }
}
