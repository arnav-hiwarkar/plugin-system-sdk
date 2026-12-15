use crate::{Result, SDK};
use craft_ext_core::id::ExtensionId;
use craft_plugin_review::glow::Package;
use proc_macro2::{Spacing, Span, TokenStream, TokenTree};
use serde::{Deserialize, Serialize};
use std::{path::Path, str::FromStr};

pub const SOURCE: &str = include_str!("../../craft-plugin/tests/fixtures/dependent/src/lib.rs");
pub const HARNESS: &str = include_str!("glow-a.sha256");

pub fn manifest(id: &str) -> Result<String> {
    let owner = ExtensionId::new(id).map_err(|_| "Invalid ID. Use a reverse-domain name you own.")?;
    if owner.in_first_party_namespace() {
        return Err("Reserved ID. Choose a namespace you own.".into());
    }
    Ok(format!("id = \"{id}\"\nversion = \"0.1.0\"\nsdk = \"{SDK}\"\n"))
}

#[derive(Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Inputs {
    manifest: String,
    source: String,
    harness: String,
}

impl Inputs {
    pub fn capture() -> Result<Self> {
        if !Path::new("src").symlink_metadata()?.is_dir() {
            return Err("Missing source directory. Restore src/.".into());
        }
        Ok(Self {
            manifest: String::from_utf8(crate::bounded(Path::new("Craft.toml"), 1024)?)?,
            source: String::from_utf8(crate::bounded(Path::new("src/lib.rs"), 16 * 1024)?)?,
            harness: String::from_utf8(crate::bounded(Path::new("glow-a.sha256"), 4096)?)?,
        })
    }
    pub fn lower(&self) -> Result<Package> {
        let id = self
            .manifest
            .lines()
            .next()
            .and_then(|l| l.strip_prefix("id = \""))
            .and_then(|s| s.strip_suffix('"'))
            .ok_or("Invalid Craft.toml. Restore the generated manifest.")?;
        if self.manifest != manifest(id)? || self.harness != HARNESS {
            return Err("Wrong template, SDK or reference data. Restore the generated files.".into());
        }
        let actual = TokenStream::from_str(&self.source).map_err(|e| diagnostic(e.span(), "Invalid source"))?;
        let template = TokenStream::from_str(SOURCE).map_err(|_| "SDK template unavailable. Restore this kit.")?;
        compare(template, actual)?;
        Ok(Package::encode(id, [0, 1, 0], SDK, &["exact", "EC255", "PC255"])?)
    }
}

fn diagnostic(span: Span, reason: &str) -> String {
    let start = span.start();
    format!("{reason}. Build and test the intended recipe.\nsrc/lib.rs:{}:{}", start.line, start.column + 1)
}

fn compare(expected: TokenStream, actual: TokenStream) -> Result<()> {
    let mut tokens = actual.into_iter();
    let mut expected = expected.into_iter().peekable();
    while let Some(goal) = expected.next() {
        let Some(token) = tokens.next() else {
            return Err(diagnostic(Span::call_site(), "Incomplete Glow recipe").into());
        };
        let same = match (&goal, &token) {
            (TokenTree::Group(a), TokenTree::Group(b)) if a.delimiter() == b.delimiter() => {
                compare(a.stream(), b.stream())?;
                true
            }
            (TokenTree::Ident(a), TokenTree::Ident(b)) => a == b,
            (TokenTree::Literal(a), TokenTree::Literal(b)) => a.to_string() == b.to_string(),
            (TokenTree::Punct(a), TokenTree::Punct(b)) => {
                // Keep compound operators intact, but allow spaces around them (even in ":: *").
                let joint = match expected.peek() {
                    Some(TokenTree::Punct(next)) => {
                        matches!((a.as_char(), next.as_char()), (':', ':') | ('.', '.' | '=') | ('-' | '=', '>'))
                    }
                    _ => false,
                };
                a.as_char() == b.as_char() && (!joint || b.spacing() == Spacing::Joint)
            }
            _ => false,
        };
        if !same {
            let reason = match goal.to_string().as_str() {
                "0.8" => "Expected bright threshold 0.8",
                "24.0" => "Expected blur sigma 24 px",
                _ => "Expected the fixed Glow recipe",
            };
            return Err(diagnostic(token.span(), reason).into());
        }
    }
    if let Some(extra) = tokens.next() {
        return Err(diagnostic(extra.span(), "Unexpected extra source").into());
    }
    Ok(())
}
