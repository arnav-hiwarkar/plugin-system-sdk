use proc_macro::TokenStream;
use quote::quote;
use syn::parse::{Parse, ParseStream};
use syn::{Ident, LitFloat, Result, Token, braced, bracketed, parenthesized, parse_macro_input};

/// Derive the fixed strength control for the Glow recipe.
#[proc_macro_derive(Inputs, attributes(param))]
pub fn derive_inputs(input: TokenStream) -> TokenStream {
    let Strength { default, min, max } = parse_macro_input!(input as Strength);
    quote! {
        impl Glow {
            const __STRENGTH: (&'static str, f32, f32, f32) = ("strength", #default, #min, #max);
        }
    }
    .into()
}

struct Strength {
    default: LitFloat,
    min: LitFloat,
    max: LitFloat,
}

fn name(input: ParseStream, expected: &str) -> Result<()> {
    let ident: Ident = input.parse()?;
    if ident != expected {
        return Err(syn::Error::new(ident.span(), format!("expected {expected}")));
    }
    Ok(())
}

fn value(input: ParseStream, expected: &str) -> Result<LitFloat> {
    let literal: LitFloat = input.parse()?;
    if literal.base10_digits() != expected || !literal.suffix().is_empty() {
        return Err(syn::Error::new(literal.span(), format!("expected {expected}")));
    }
    Ok(literal)
}

impl Parse for Strength {
    fn parse(input: ParseStream) -> Result<Self> {
        input.parse::<Token![struct]>()?;
        name(input, "Glow")?;
        let fields;
        braced!(fields in input);
        fields.parse::<Token![#]>()?;
        let attribute;
        bracketed!(attribute in fields);
        name(&attribute, "param")?;
        let arguments;
        parenthesized!(arguments in attribute);
        name(&arguments, "default")?;
        arguments.parse::<Token![=]>()?;
        let default = value(&arguments, "1.0")?;
        arguments.parse::<Token![,]>()?;
        name(&arguments, "range")?;
        arguments.parse::<Token![=]>()?;
        let min = value(&arguments, "0.0")?;
        arguments.parse::<Token![..=]>()?;
        let max = value(&arguments, "1.0")?;
        name(&fields, "strength")?;
        fields.parse::<Token![:]>()?;
        name(&fields, "f32")?;
        fields.parse::<Token![,]>()?;
        Ok(Self { default, min, max })
    }
}
