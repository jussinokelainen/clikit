//! Derive macro for the `FlagParse` trait of the `clikit` crate.
//!
//! Every field of the struct must be marked with either `#[flag(...)]` or
//! `#[positional]`, and its type decides how the flag is parsed:
//!
//! | field type               | attribute                              | meaning                                                                   |
//! |--------------------------|----------------------------------------|---------------------------------------------------------------------------|
//! | `bool`                   | `#[flag(short, long)]`                 | set to `true` when the flag was used                                      |
//! | `String`                 | `#[flag(short, long)]`                 | the value of the flag, required                                           |
//! | `Option<String>`         | `#[flag(short, long)]`                 | the value of the flag, `None` when unused                                 |
//! | `Option<Option<String>>` | `#[flag(short, long, optional_value)]` | `None` unused, `Some(None)` without a value, `Some(Some(v))` with a value |
//! | `Vec<String>`            | `#[positional]`                        | all plain, non flag arguments                                             |
//!
//! Every field has to have one of the two attributes, and the attribute has
//! to fit the type of the field, otherwise the macro fails with an error.
//! See the `FlagParse` trait of `clikit` for a complete example.
//!
//! A struct that only has `#[positional]` fields declares no flags at all,
//! in that case the parser does not complain about unknown flags.

use proc_macro::TokenStream;
use proc_macro2::Span;
use quote::quote;
use syn::spanned::Spanned;
use syn::{
    Data, DeriveInput, Error, Fields, GenericArgument, Ident, Lit, Meta, PathArguments, Result,
    Token, Type, parse_macro_input,
};

/// How a single field of the derived struct is parsed.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// `bool`, a flag that was either used or not.
    Bool,
    /// `String`, the value of a flag that has to be given.
    RequiredValue,
    /// `Option<String>`, the value of a flag that may be left out.
    Value,
    /// `Option<Option<String>>`, a flag that may be used with or without a value.
    OptionalValue,
    /// `Vec<String>`, the plain arguments that are not flags.
    Positional,
}

/// The `#[flag(...)]` and `#[positional]` attributes of one field.
#[derive(Default)]
struct Attrs {
    flag: Option<Span>,
    positional: Option<Span>,
    short: Option<(char, Span)>,
    long: Option<(String, Span)>,
    optional_value: Option<Span>,
}

/// One field of the struct together with the flags it represents.
struct FieldInfo {
    ident: Ident,
    kind: Kind,
    /// All flag names of the field, the short one first.
    names: Vec<String>,
    /// The name used in error messages, the long one when it exists.
    primary: String,
    span: Span,
}

#[proc_macro_derive(FlagParse, attributes(flag, positional))]
pub fn derive_flag_parse(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    match expand(input) {
        Ok(tokens) => tokens.into(),
        Err(err) => err.to_compile_error().into(),
    }
}

fn expand(input: DeriveInput) -> Result<proc_macro2::TokenStream> {
    let fields = match &input.data {
        Data::Struct(data) => match &data.fields {
            Fields::Named(named) => &named.named,
            _ => {
                return Err(Error::new_spanned(
                    &input.ident,
                    "FlagParse can only be derived for structs with named fields, \
                     for example `struct Args { #[flag(long = \"help\")] help: bool }`",
                ));
            }
        },
        _ => {
            return Err(Error::new_spanned(
                &input.ident,
                "FlagParse can only be derived for structs with named fields",
            ));
        }
    };

    let mut field_infos = Vec::with_capacity(fields.len());
    for field in fields {
        let ident = field
            .ident
            .as_ref()
            .expect("struct with named fields always has an ident");
        let attrs = parse_attrs(field)?;
        let kind = classify(&field.ty).ok_or_else(|| {
            Error::new_spanned(
                &field.ty,
                "FlagParse fields must be `bool`, `String`, `Option<String>`, \
                 `Option<Option<String>>` or `Vec<String>`",
            )
        })?;
        field_infos.push(build_field(ident, &field.ty, kind, &attrs)?);
    }

    check_duplicates(&field_infos)?;

    let crate_path = crate_path();
    let ident = &input.ident;
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();

    let mut bool_names: Vec<&str> = Vec::new();
    let mut value_names: Vec<&str> = Vec::new();
    let mut opt_names: Vec<&str> = Vec::new();
    for info in &field_infos {
        match info.kind {
            Kind::Bool => bool_names.extend(info.names.iter().map(String::as_str)),
            Kind::RequiredValue | Kind::Value => {
                value_names.extend(info.names.iter().map(String::as_str))
            }
            Kind::OptionalValue => opt_names.extend(info.names.iter().map(String::as_str)),
            Kind::Positional => {}
        }
    }

    let mut add_calls = Vec::new();
    if !bool_names.is_empty() {
        add_calls.push(quote!(set.add_flags(&[#(#bool_names),*]);));
    }
    if !value_names.is_empty() {
        add_calls.push(quote!(set.add_value_flags(&[#(#value_names),*]);));
    }
    if !opt_names.is_empty() {
        add_calls.push(quote!(set.add_opt_flags(&[#(#opt_names),*]);));
    }

    let field_inits: Vec<proc_macro2::TokenStream> = field_infos
        .iter()
        .map(|info| {
            let field_ident = &info.ident;
            let names = &info.names;
            let primary = &info.primary;
            let value = match info.kind {
                Kind::Bool => {
                    quote!(#crate_path::flagger::Arguments::flag_used(args, &[#(#names),*]))
                }
                Kind::Value => {
                    quote!(#crate_path::flagger::Arguments::flag_value(args, &[#(#names),*]))
                }
                Kind::RequiredValue => {
                    quote!(match #crate_path::flagger::Arguments::flag_value(args, &[#(#names),*]) {
                        ::core::option::Option::Some(value) => value,
                        ::core::option::Option::None => {
                            return ::core::result::Result::Err(
                                #crate_path::flagger::FlaggerError::MissingFlag(
                                    ::std::string::ToString::to_string(#primary),
                                ),
                            )
                        }
                    })
                }
                Kind::OptionalValue => {
                    quote!(#crate_path::flagger::Arguments::flag_opt_value(args, &[#(#names),*]))
                }
                Kind::Positional => quote!(#crate_path::flagger::Arguments::positionals(args)),
            };
            quote!(#field_ident: #value)
        })
        .collect();

    Ok(quote! {
        #[automatically_derived]
        impl #impl_generics #crate_path::FlagParse for #ident #ty_generics #where_clause {
            fn flagset() -> #crate_path::flagger::Flagset {
                let mut set = #crate_path::flagger::Flagset::new_empty();
                #(#add_calls)*
                set
            }

            fn from_args(
                args: &#crate_path::flagger::Arguments,
            ) -> ::core::result::Result<Self, #crate_path::flagger::FlaggerError> {
                ::core::result::Result::Ok(Self { #(#field_inits),* })
            }
        }
    })
}

/// Reads the `#[flag(...)]` and `#[positional]` attributes of a field.
fn parse_attrs(field: &syn::Field) -> Result<Attrs> {
    let mut attrs = Attrs::default();

    for attr in &field.attrs {
        if attr.path().is_ident("flag") {
            if attrs.flag.is_some() {
                return Err(Error::new_spanned(attr, "duplicate `#[flag]` attribute"));
            }
            attrs.flag = Some(attr.span());
            attr.parse_nested_meta(|meta| {
                if meta.path.is_ident("short") {
                    if attrs.short.is_some() {
                        return Err(Error::new_spanned(&meta.path, "duplicate `short` option"));
                    }
                    let lit: Lit = meta.value()?.parse()?;
                    let short = match &lit {
                        Lit::Char(c) => c.value(),
                        Lit::Str(s) => {
                            let value = s.value();
                            let mut chars = value.chars();
                            match (chars.next(), chars.next()) {
                                (Some(c), None) => c,
                                _ => {
                                    return Err(Error::new_spanned(
                                        &lit,
                                        "`short` must be a single character like 'h'",
                                    ));
                                }
                            }
                        }
                        _ => {
                            return Err(Error::new_spanned(
                                &lit,
                                "`short` must be a character like 'h'",
                            ));
                        }
                    };
                    attrs.short = Some((short, meta.path.span()));
                    Ok(())
                } else if meta.path.is_ident("long") {
                    if attrs.long.is_some() {
                        return Err(Error::new_spanned(&meta.path, "duplicate `long` option"));
                    }
                    let lit: Lit = meta.value()?.parse()?;
                    let long = match &lit {
                        Lit::Str(s) => s.value(),
                        _ => {
                            return Err(Error::new_spanned(
                                &lit,
                                "`long` must be a string like \"help\"",
                            ));
                        }
                    };
                    if long.is_empty() {
                        return Err(Error::new_spanned(&lit, "`long` must not be empty"));
                    }
                    attrs.long = Some((long, meta.path.span()));
                    Ok(())
                } else if meta.path.is_ident("optional_value") {
                    if meta.input.peek(Token![=]) {
                        return Err(Error::new_spanned(
                            &meta.path,
                            "`optional_value` does not take a value",
                        ));
                    }
                    if attrs.optional_value.is_some() {
                        return Err(Error::new_spanned(
                            &meta.path,
                            "duplicate `optional_value` option",
                        ));
                    }
                    attrs.optional_value = Some(meta.path.span());
                    Ok(())
                } else {
                    Err(Error::new_spanned(
                        &meta.path,
                        "unknown `#[flag]` option; expected `short`, `long` or `optional_value`",
                    ))
                }
            })?;
        } else if attr.path().is_ident("positional") {
            if attrs.positional.is_some() {
                return Err(Error::new_spanned(
                    attr,
                    "duplicate `#[positional]` attribute",
                ));
            }
            if !matches!(attr.meta, Meta::Path(_)) {
                return Err(Error::new_spanned(
                    attr,
                    "`#[positional]` does not take any arguments",
                ));
            }
            attrs.positional = Some(attr.span());
        }
    }

    Ok(attrs)
}

/// Checks that the attribute and the type of a field fit together.
fn build_field(ident: &Ident, ty: &Type, kind: Kind, attrs: &Attrs) -> Result<FieldInfo> {
    let has_flag = attrs.flag.is_some();
    let has_positional = attrs.positional.is_some();

    if !has_flag && !has_positional {
        return Err(Error::new(
            ident.span(),
            format!("field `{ident}` needs a `#[flag(...)]` or a `#[positional]` attribute"),
        ));
    }
    if has_flag && has_positional {
        return Err(Error::new(
            ident.span(),
            format!("field `{ident}` cannot have both `#[flag]` and `#[positional]`"),
        ));
    }

    if has_positional {
        if kind != Kind::Positional {
            return Err(Error::new_spanned(
                ty,
                format!("`#[positional]` on field `{ident}` requires a `Vec<String>` field"),
            ));
        }
        return Ok(FieldInfo {
            ident: ident.clone(),
            kind,
            names: Vec::new(),
            primary: String::new(),
            span: ident.span(),
        });
    }

    if kind == Kind::Positional {
        return Err(Error::new_spanned(
            ty,
            format!("field `{ident}` is a `Vec<String>`, use `#[positional]` instead of `#[flag]`"),
        ));
    }
    if attrs.optional_value.is_some() && kind != Kind::OptionalValue {
        return Err(Error::new_spanned(
            ty,
            format!(
                "`optional_value` on field `{ident}` requires the type `Option<Option<String>>`"
            ),
        ));
    }
    if kind == Kind::OptionalValue && attrs.optional_value.is_none() {
        return Err(Error::new_spanned(
            ty,
            format!(
                "field `{ident}` has the type `Option<Option<String>>`, \
                 add `optional_value` to its `#[flag]` attribute"
            ),
        ));
    }

    let short = attrs.short;
    let long = attrs.long.clone();
    if short.is_none() && long.is_none() {
        return Err(Error::new(
            ident.span(),
            format!(
                "flag field `{ident}` needs at least one of `short = 'x'` or `long = \"name\"`"
            ),
        ));
    }

    let mut names = Vec::new();
    if let Some((c, _)) = short {
        names.push(c.to_string());
    }
    if let Some((name, _)) = &long {
        names.push(name.clone());
    }
    let primary = long
        .map(|(name, _)| name)
        .unwrap_or_else(|| short.map(|(c, _)| c.to_string()).unwrap_or_default());

    Ok(FieldInfo {
        ident: ident.clone(),
        kind,
        names,
        primary,
        span: ident.span(),
    })
}

/// Makes sure that no flag name is declared by two fields.
fn check_duplicates(fields: &[FieldInfo]) -> Result<()> {
    let mut seen: Vec<(&str, Span)> = Vec::new();

    for field in fields {
        for name in &field.names {
            if let Some((_, first)) = seen.iter().find(|(other, _)| other == name) {
                let mut err = Error::new(
                    field.span,
                    format!("the flag `{name}` is declared more than once"),
                );
                err.combine(Error::new(
                    *first,
                    format!("`{name}` was first declared here"),
                ));
                return Err(err);
            }
            seen.push((name.as_str(), field.span));
        }
    }

    Ok(())
}

/// The path to the `clikit` crate, taking a possible rename of the
/// dependency in the `Cargo.toml` of the user into account.
fn crate_path() -> syn::Path {
    use proc_macro_crate::FoundCrate;

    // `clikit` aliases itself with `extern crate self as clikit;`, so the
    // plain name also works inside the crate itself.
    let name = match proc_macro_crate::crate_name("clikit") {
        Ok(FoundCrate::Name(name)) => name,
        Ok(FoundCrate::Itself) | Err(_) => "clikit".to_string(),
    };

    syn::parse_str(&format!("::{name}")).expect("the crate name is a valid path")
}

/// The path of a type when it is a plain path like `Option<String>`.
fn path_of(ty: &Type) -> Option<&syn::Path> {
    match ty {
        Type::Path(type_path) if type_path.qself.is_none() => Some(&type_path.path),
        _ => None,
    }
}

/// Whether the type ends with the given name, for example `String` or `std::string::String`.
fn is_named(ty: &Type, name: &str) -> bool {
    path_of(ty).is_some_and(|path| {
        path.segments
            .last()
            .is_some_and(|segment| segment.ident == name)
    })
}

/// The single generic argument of a type like `Option<String>`.
fn single_arg(ty: &Type) -> Option<&Type> {
    let args = match &path_of(ty)?.segments.last()?.arguments {
        PathArguments::AngleBracketed(args) if args.args.len() == 1 => &args.args,
        _ => return None,
    };
    match args.first()? {
        GenericArgument::Type(ty) => Some(ty),
        _ => None,
    }
}

/// Decides what a field type means for the parser.
fn classify(ty: &Type) -> Option<Kind> {
    if is_named(ty, "bool") {
        return Some(Kind::Bool);
    }
    if is_named(ty, "String") {
        return Some(Kind::RequiredValue);
    }

    let last = path_of(ty)?.segments.last()?;
    if last.ident == "Option" {
        let inner = single_arg(ty)?;
        if is_named(inner, "String") {
            return Some(Kind::Value);
        }
        if is_named(inner, "Option") && single_arg(inner).is_some_and(|t| is_named(t, "String")) {
            return Some(Kind::OptionalValue);
        }
        return None;
    }
    if last.ident == "Vec" && single_arg(ty).is_some_and(|t| is_named(t, "String")) {
        return Some(Kind::Positional);
    }

    None
}
