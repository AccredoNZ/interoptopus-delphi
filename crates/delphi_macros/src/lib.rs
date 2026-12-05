//! Delphi-owned export and service panic boundaries.
mod service;
mod skip;

use proc_macro::TokenStream;
use quote::quote;
use syn::visit_mut::VisitMut;

/// Preserve docs and consistent registration identifiers around upstream expansion.
#[proc_macro_attribute]
pub fn ffi(attr: TokenStream, input: TokenStream) -> TokenStream {
    let original = syn::parse::<syn::ItemFn>(input.clone());
    let expanded = interoptopus_proc_impl::ffi(attr.into(), input.into());
    let Ok(original) = original else { return expanded.into() };
    let Ok(mut file) = syn::parse2::<syn::File>(expanded.clone()) else {
        return expanded.into();
    };
    struct InventorySpan(proc_macro2::Span);
    impl VisitMut for InventorySpan {
        fn visit_ident_mut(&mut self, ident: &mut syn::Ident) {
            if ident == "inventory" {
                ident.set_span(self.0);
            }
        }
    }
    for item in &mut file.items {
        if let syn::Item::Impl(implementation) = item {
            for item in &mut implementation.items {
                if let syn::ImplItem::Fn(method) = item
                    && method.sig.ident == "register"
                {
                    InventorySpan(original.sig.ident.span()).visit_impl_item_fn_mut(method);
                }
            }
        }
    }
    for item in &mut file.items {
        if let syn::Item::Fn(function) = item
            && function.sig.ident == original.sig.ident
        {
            function.attrs.extend(original.attrs.iter().filter(|attr| attr.path().is_ident("doc")).cloned());
        }
    }
    quote!(#file).into()
}

/// Generate ordinary upstream service exports plus Delphi panic companions.
#[proc_macro_attribute]
pub fn service(attr: TokenStream, input: TokenStream) -> TokenStream {
    match expand_service(attr.into(), input.into()) {
        Ok(tokens) => tokens.into(),
        Err(error) => error.to_compile_error().into(),
    }
}

fn expand_service(attr: proc_macro2::TokenStream, input: proc_macro2::TokenStream) -> syn::Result<proc_macro2::TokenStream> {
    let args: service::args::FfiServiceArgs = syn::parse2(attr.clone())?;
    let model = service::model::ServiceModel::from_impl_item(syn::parse2(input.clone())?, args)?;
    let companions = model.emit_panic_boundary_functions();
    let names = companions
        .iter()
        .map(|tokens| syn::parse2::<syn::ItemFn>(tokens.clone()).map(|f| f.sig.ident))
        .collect::<syn::Result<Vec<_>>>()?;
    let mut expanded: syn::File = syn::parse2(interoptopus_proc_impl::ffi(attr, input))?;
    if expanded
        .items
        .iter()
        .any(|item| matches!(item, syn::Item::Macro(m) if m.mac.path.segments.last().is_some_and(|s| s.ident == "compile_error")))
    {
        return Ok(quote!(#expanded));
    }
    let mut registered = false;
    for item in &mut expanded.items {
        let syn::Item::Impl(implementation) = item else { continue };
        if !implementation
            .trait_
            .as_ref()
            .is_some_and(|(_, path, _)| path.segments.last().is_some_and(|s| s.ident == "ServiceInfo"))
        {
            continue;
        }
        for item in &mut implementation.items {
            let syn::ImplItem::Fn(method) = item else { continue };
            if method.sig.ident != "register" {
                continue;
            }
            for name in &names {
                method
                    .block
                    .stmts
                    .push(syn::parse_quote!(<#name as ::interoptopus::lang::function::FunctionInfo>::register(inventory);));
            }
            registered = true;
        }
    }
    if !registered {
        return Err(syn::Error::new_spanned(&model.service_type, "Upstream service expansion has no inventory registration"));
    }
    Ok(quote!(#expanded #(#companions)*))
}

#[cfg(test)]
mod tests {
    use super::expand_service;
    use quote::quote;

    #[test]
    fn registers_companions_with_ordinary_service() {
        let tokens = expand_service(
            quote!(),
            quote! {
                impl Counter {
                    pub fn create() -> Self { Self }
                    pub fn increment(&mut self, delta: u32) -> u32 { delta }
                }
            },
        )
        .expect("service expands");
        let file: syn::File = syn::parse2(tokens).expect("valid Rust output");
        let names: Vec<_> = file
            .items
            .iter()
            .filter_map(|item| match item {
                syn::Item::Fn(f) => Some(f.sig.ident.to_string()),
                _ => None,
            })
            .collect();
        for name in [
            "counter_create",
            "counter_destroy",
            "counter_increment",
            "counter_create_panic_boundary",
            "counter_destroy_panic_boundary",
            "counter_increment_panic_boundary",
        ] {
            assert!(names.iter().any(|n| n == name), "missing {name}");
        }
        let registration = file
            .items
            .iter()
            .filter_map(|item| match item {
                syn::Item::Impl(i) if i.trait_.as_ref().is_some_and(|(_, p, _)| p.segments.last().unwrap().ident == "ServiceInfo") => Some(quote!(#i).to_string()),
                _ => None,
            })
            .next()
            .expect("upstream service metadata retained");
        assert_eq!(registration.matches("counter_increment_panic_boundary").count(), 1);
    }

    #[test]
    fn rejects_async_only_in_delphi_service_attribute() {
        let result = expand_service(
            quote!(),
            quote! {
                impl Counter {
                    pub fn create() -> Self { Self }
                    pub async fn read(this: Async<Self>) -> u32 { 1 }
                }
            },
        );
        assert!(result.unwrap_err().to_string().contains("do not support async"));
    }

    #[test]
    fn retains_unique_export_names() {
        let result = expand_service(
            quote!(export = unique),
            quote! {
                impl Counter { pub fn create() -> Self { Self } }
            },
        )
        .expect("unique service expands")
        .to_string();
        assert!(result.contains("_panic_boundary"));
        assert!(result.contains("counter_create_"));
    }
}
