//! The rules read in one parsed file. What a macro produces is not seen.

use proc_macro2::{Ident, TokenStream, TokenTree};
use syn::punctuated::Punctuated;
use syn::visit::{self, Visit};
use syn::{Attribute, ItemEnum, ItemMod, Meta, Path, Token, Type};

use crate::rules::Rule;

#[derive(Debug, PartialEq, Eq)]
pub struct Found {
    pub rule: Rule,
    pub line: usize,
    pub what: String,
}

pub fn check(text: &str) -> syn::Result<Vec<Found>> {
    let file = syn::parse_file(text)?;
    let mut visitor = Visitor::default();
    visitor.visit_file(&file);
    Ok(visitor.found)
}

#[derive(Default)]
struct Visitor {
    found: Vec<Found>,
}

impl Visitor {
    fn push(&mut self, rule: Rule, at: &Ident, what: String) {
        self.found.push(Found {
            rule,
            line: at.span().start().line,
            what,
        });
    }
}

impl<'ast> Visit<'ast> for Visitor {
    fn visit_item_mod(&mut self, item: &'ast ItemMod) {
        if item.content.is_some() && item.attrs.iter().any(only_in_tests) {
            self.push(
                Rule::UnitTestsInTheirOwnFile,
                &item.ident,
                format!(
                    "`mod {0}` has its body here; declare `mod {0};` and move it to its own file",
                    item.ident
                ),
            );
        }
        visit::visit_item_mod(self, item);
    }

    fn visit_attribute(&mut self, attribute: &'ast Attribute) {
        for meta in applied(&attribute.meta) {
            if let Some(name) = last(meta.path())
                && name == "instrument"
                && !skips_all(&meta)
            {
                self.push(
                    Rule::InstrumentSkipsAll,
                    name,
                    "`#[instrument]` without `skip_all` logs the arguments".to_owned(),
                );
            }
        }
    }

    fn visit_item_enum(&mut self, item: &'ast ItemEnum) {
        if item.ident.to_string().ends_with("Error") || item.attrs.iter().any(derives_error) {
            for variant in &item.variants {
                let mut fields = variant.fields.iter();
                if variant.ident == "Other"
                    && let (Some(field), None) = (fields.next(), fields.next())
                    && is_text(&field.ty)
                {
                    self.push(
                        Rule::NoCatchAllError,
                        &variant.ident,
                        format!("`{}::Other` holds only text; name what failed", item.ident),
                    );
                }
            }
        }
        visit::visit_item_enum(self, item);
    }
}

fn last(path: &Path) -> Option<&Ident> {
    path.segments.last().map(|s| &s.ident)
}

/// The metas inside `name(a, b(..), c = d)`; none when they do not read as such.
fn nested(meta: &Meta) -> Vec<Meta> {
    let Meta::List(list) = meta else {
        return Vec::new();
    };
    list.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)
        .map(|metas| metas.into_iter().collect())
        .unwrap_or_default()
}

/// The attribute itself, or what `cfg_attr(<condition>, ..)` applies.
fn applied(meta: &Meta) -> Vec<Meta> {
    if meta.path().is_ident("cfg_attr") {
        nested(meta).iter().skip(1).flat_map(applied).collect()
    } else {
        vec![meta.clone()]
    }
}

fn only_in_tests(attribute: &Attribute) -> bool {
    attribute.path().is_ident("cfg") && nested(&attribute.meta).iter().any(names_test)
}

/// `test`, alone or in an `all` or `any`. `not(test)` is production code.
fn names_test(condition: &Meta) -> bool {
    let path = condition.path();
    match condition {
        Meta::Path(_) => path.is_ident("test"),
        Meta::List(_) if path.is_ident("all") || path.is_ident("any") => {
            nested(condition).iter().any(names_test)
        }
        Meta::List(_) | Meta::NameValue(_) => false,
    }
}

/// Read as tokens: `fields(user = %id)` is not a list of metas.
fn skips_all(meta: &Meta) -> bool {
    let has = |tokens: &TokenStream| {
        tokens
            .clone()
            .into_iter()
            .any(|t| matches!(t, TokenTree::Ident(name) if name == "skip_all"))
    };
    match meta {
        Meta::List(list) => has(&list.tokens),
        Meta::Path(_) | Meta::NameValue(_) => false,
    }
}

fn derives_error(attribute: &Attribute) -> bool {
    applied(&attribute.meta)
        .iter()
        .filter(|meta| meta.path().is_ident("derive"))
        .flat_map(nested)
        .any(|derived| last(derived.path()).is_some_and(|name| name == "Error"))
}

/// `String`, `&str`, or a `Box`, `Arc`, `Rc` or `Cow` of one.
fn is_text(ty: &Type) -> bool {
    match ty {
        Type::Reference(reference) => is_text(&reference.elem),
        Type::Path(path) => path.path.segments.last().is_some_and(|segment| {
            let name = segment.ident.to_string();
            match name.as_str() {
                "String" | "str" => true,
                "Box" | "Arc" | "Rc" | "Cow" => match &segment.arguments {
                    syn::PathArguments::AngleBracketed(args) => args
                        .args
                        .iter()
                        .any(|a| matches!(a, syn::GenericArgument::Type(t) if is_text(t))),
                    syn::PathArguments::None | syn::PathArguments::Parenthesized(_) => false,
                },
                _ => false,
            }
        }),
        _ => false,
    }
}

#[cfg(test)]
mod tests;
