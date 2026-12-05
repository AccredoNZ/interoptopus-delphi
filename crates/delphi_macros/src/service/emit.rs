use crate::service::model::{ReceiverKind, ServiceMethod, ServiceModel, ServiceOwnership};
use proc_macro2::TokenStream;
use quote::{format_ident, quote, quote_spanned};
use syn::{Generics, Lifetime, ReturnType, Type};

impl ServiceModel {
    fn emit_panic_ffi_attr(&self, function_name: &syn::Ident, ordinary_name: &syn::Ident) -> TokenStream {
        let export_name = self
            .generate_export_name(&ordinary_name.to_string())
            .map_or_else(|| function_name.to_string(), |name| format!("{name}_panic_boundary"));
        quote! { #[::interoptopus_delphi_types::ffi(export = #export_name)] }
    }

    fn replace_anonymous_lifetimes(ty: &Type, method_generics: &Generics) -> Type {
        use syn::{GenericArgument, PathArguments, Type};

        match ty {
            Type::Reference(type_ref) => {
                let mut new_ref = type_ref.clone();
                if let Some(ref lifetime) = type_ref.lifetime
                    && lifetime.ident == "_"
                {
                    let replacement_lifetime = Self::get_replacement_lifetime(method_generics);
                    new_ref.lifetime = Some(replacement_lifetime);
                }
                // Recursively process the referenced type
                new_ref.elem = Box::new(Self::replace_anonymous_lifetimes(&type_ref.elem, method_generics));
                Type::Reference(new_ref)
            }
            Type::Path(type_path) => {
                let mut new_path = type_path.clone();

                // Process each segment of the path
                for segment in &mut new_path.path.segments {
                    // Recursively process any generic arguments
                    if let PathArguments::AngleBracketed(ref mut args) = segment.arguments {
                        for arg in &mut args.args {
                            match arg {
                                GenericArgument::Type(inner_type) => {
                                    *inner_type = Self::replace_anonymous_lifetimes(inner_type, method_generics);
                                }
                                GenericArgument::Lifetime(lifetime)
                                    // Replace anonymous lifetime with explicit one
                                    if lifetime.ident == "_" => {
                                        *lifetime = Self::get_replacement_lifetime(method_generics);
                                    }
                                _ => {}
                            }
                        }
                    }
                }

                Type::Path(new_path)
            }
            _ => ty.clone(),
        }
    }

    fn get_replacement_lifetime(method_generics: &Generics) -> Lifetime {
        use syn::parse_quote;

        // First, try to find an existing lifetime parameter
        if let Some(first_lifetime) = method_generics.params.iter().find_map(|param| {
            if let syn::GenericParam::Lifetime(lifetime_def) = param {
                Some(&lifetime_def.lifetime)
            } else {
                None
            }
        }) {
            first_lifetime.clone()
        } else {
            // If no lifetime parameters exist, create one that will be added to the generics
            parse_quote!('a)
        }
    }

    fn type_contains_anonymous_lifetimes(ty: &Type) -> bool {
        use syn::{GenericArgument, PathArguments, Type};

        match ty {
            Type::Reference(type_ref) => {
                if let Some(ref lifetime) = type_ref.lifetime
                    && lifetime.ident == "_"
                {
                    return true;
                }
                Self::type_contains_anonymous_lifetimes(&type_ref.elem)
            }
            Type::Path(type_path) => {
                for segment in &type_path.path.segments {
                    if let PathArguments::AngleBracketed(ref args) = segment.arguments {
                        for arg in &args.args {
                            match arg {
                                GenericArgument::Type(inner_type) => {
                                    if Self::type_contains_anonymous_lifetimes(inner_type) {
                                        return true;
                                    }
                                }
                                GenericArgument::Lifetime(lifetime) if lifetime.ident == "_" => {
                                    return true;
                                }
                                _ => {}
                            }
                        }
                    }
                }
                false
            }
            _ => false,
        }
    }

    fn ensure_lifetime_parameter(method_generics: &Generics, return_type: &syn::ReturnType) -> Generics {
        use syn::{GenericParam, ReturnType, parse_quote};

        // Check if the return type contains anonymous lifetimes
        let needs_lifetime = match return_type {
            ReturnType::Type(_, ty) => Self::type_contains_anonymous_lifetimes(ty),
            ReturnType::Default => false,
        };

        if needs_lifetime && method_generics.params.iter().all(|param| !matches!(param, GenericParam::Lifetime(_))) {
            // Add a lifetime parameter 'a
            let mut new_generics = method_generics.clone();
            let lifetime_param: GenericParam = parse_quote!('a);
            new_generics.params.insert(0, lifetime_param);
            new_generics
        } else {
            method_generics.clone()
        }
    }

    fn replace_self_with_service_type(&self, ty: &Type) -> Type {
        use syn::{GenericArgument, PathArguments, Type};

        match ty {
            Type::Path(type_path) => {
                let mut new_path = type_path.clone();

                // Process each segment of the path
                for segment in &mut new_path.path.segments {
                    if segment.ident == "Self" {
                        // Replace Self with the base service type name (no generics for const contexts)
                        segment.ident = self.service_name.clone();
                        // Don't add generic parameters in const contexts
                        segment.arguments = PathArguments::None;
                    } else {
                        // Recursively process any generic arguments
                        if let PathArguments::AngleBracketed(ref mut args) = segment.arguments {
                            for arg in &mut args.args {
                                if let GenericArgument::Type(inner_type) = arg {
                                    *inner_type = self.replace_self_with_service_type(inner_type);
                                }
                            }
                        }
                    }
                }

                Type::Path(new_path)
            }
            _ => ty.clone(),
        }
    }

    pub fn emit_panic_boundary_functions(&self) -> Vec<TokenStream> {
        let mut functions = Vec::new();
        for ctor in &self.constructors {
            functions.push(self.emit_panic_boundary_constructor(ctor));
        }
        functions.push(self.emit_panic_boundary_destructor());
        for method in &self.methods {
            functions.push(self.emit_panic_boundary_method(method));
        }
        functions
    }

    fn emit_panic_boundary_constructor(&self, ctor: &ServiceMethod) -> TokenStream {
        let helper: syn::Path = syn::parse_quote!(::interoptopus_delphi_types);
        let service_name_snake = self.service_name_snake_case();
        let function_name = format_ident!("{}_{}_panic_boundary", service_name_snake, ctor.name);
        let ordinary_name = format_ident!("{}_{}", service_name_snake, ctor.name);
        let ffi_attr = self.emit_panic_ffi_attr(&function_name, &ordinary_name);
        let service_type = &self.service_type;
        let service_name = &self.service_name;
        let generics = &self.generics;
        let params = self.emit_params(&ctor.inputs);
        let param_names = self.emit_param_names(&ctor.inputs);
        let params_with_comma = if ctor.inputs.is_empty() {
            quote! {}
        } else {
            quote! { #params, }
        };
        let names_with_comma = if ctor.inputs.is_empty() {
            quote! {}
        } else {
            quote! { #param_names, }
        };
        let service_call = if self.generics.params.is_empty() {
            let name = &ctor.name;
            quote_spanned! { ctor.name.span() => #service_name::#name }
        } else {
            let name = &ctor.name;
            quote_spanned! { ctor.name.span() => <#service_type>::#name }
        };
        let shared = self.ownership == ServiceOwnership::Shared;
        let ownership = if shared {
            quote! { #helper::service::PointerServiceOwnership::Shared }
        } else {
            quote! { #helper::service::PointerServiceOwnership::Unique }
        };
        let result_type = if self.is_bare_self_ctor(ctor) {
            quote! { *const #service_type }
        } else {
            let error = Self::extract_error_type_from_constructor(ctor);
            quote! {
                <::interoptopus::ffi::Result<(), #error> as ::interoptopus::pattern::result::ResultAs>::AsT<*const #service_type>
            }
        };
        let pending_type = if shared {
            quote! { #helper::service::PendingShared<#service_type> }
        } else {
            quote! { #helper::service::PendingUnique<#service_type> }
        };
        let pending_ctor = if shared {
            quote! { #helper::service::PendingShared::new }
        } else {
            quote! { #helper::service::PendingUnique::new }
        };
        let staged_type = if self.is_bare_self_ctor(ctor) {
            quote! { #pending_type }
        } else {
            let error = Self::extract_error_type_from_constructor(ctor);
            quote! { ::interoptopus::ffi::Result<#pending_type, #error> }
        };
        let stage_body = if self.is_bare_self_ctor(ctor) {
            quote! { #pending_ctor(#service_call(#param_names)) }
        } else {
            quote! {
                match #service_call(#param_names) {
                    ::interoptopus::ffi::Ok(service_instance) => ::interoptopus::ffi::Ok(#pending_ctor(service_instance)),
                    ::interoptopus::ffi::Err(error) => ::interoptopus::ffi::Err(error),
                    ::interoptopus::ffi::Result::Panic => ::interoptopus::ffi::Result::Panic,
                    ::interoptopus::ffi::Result::Null => ::interoptopus::ffi::Result::Null,
                }
            }
        };
        let commit_owner = if self.is_bare_self_ctor(ctor) {
            quote! {
                let pointer = staged.as_ptr();
                if let Err(status) = unsafe { reservation.commit(pointer, #ownership) } {
                    drop(staged);
                    return status;
                }
                let raw = unsafe { staged.into_raw() };
                unsafe { std::ptr::write_unaligned(result_out, raw); }
            }
        } else {
            quote! {
                let output = match staged {
                    ::interoptopus::ffi::Ok(staged) => {
                        let pointer = staged.as_ptr();
                        if let Err(status) = unsafe { reservation.commit(pointer, #ownership) } {
                            drop(staged);
                            return status;
                        }
                        let raw = unsafe { staged.into_raw() };
                        ::interoptopus::ffi::Ok(raw)
                    }
                    ::interoptopus::ffi::Err(error) => {
                        drop(reservation);
                        ::interoptopus::ffi::Err(error)
                    }
                    ::interoptopus::ffi::Result::Panic => {
                        drop(reservation);
                        ::interoptopus::ffi::Result::Panic
                    }
                    ::interoptopus::ffi::Result::Null => {
                        drop(reservation);
                        ::interoptopus::ffi::Result::Null
                    }
                };
                unsafe { std::ptr::write_unaligned(result_out, output); }
            }
        };

        quote_spanned! { ctor.name.span() =>
            #ffi_attr
            unsafe fn #function_name #generics(
                #params_with_comma
                result_out: *mut #result_type,
                buffer: *mut u8,
                capacity: u32,
                written: *mut u32,
                required_out: *mut u64,
            ) -> u32 {
                extern "C" fn panic_boundary_inner #generics(
                    #params_with_comma
                    result_out: *mut #result_type,
                    buffer: *mut u8,
                    capacity: u32,
                    written: *mut u32,
                    required_out: *mut u64,
                ) -> u32 {
                    if result_out.is_null() || !unsafe { #helper::service::prepare_diagnostics(buffer, capacity, written, required_out) } {
                        return #helper::panic::PANIC_BOUNDARY_INVALID;
                    }
                    let reservation = match #helper::service::reserve_pointer_service() {
                        Ok(reservation) => reservation,
                        Err(status) => return status,
                    };
                    let mut pending = ::std::mem::MaybeUninit::<#staged_type>::uninit();
                    let status = unsafe {
                        #helper::panic::contain_value(
                            move || { #stage_body },
                            pending.as_mut_ptr(),
                            buffer,
                            capacity,
                            written,
                            required_out,
                        )
                    };
                    if status != #helper::panic::PANIC_BOUNDARY_NORMAL {
                        return status;
                    }
                    let staged = unsafe { pending.assume_init() };
                    #commit_owner
                    #helper::panic::PANIC_BOUNDARY_NORMAL
                }
                panic_boundary_inner(#names_with_comma result_out, buffer, capacity, written, required_out)
            }
        }
    }

    fn emit_panic_boundary_method(&self, method: &ServiceMethod) -> TokenStream {
        let helper: syn::Path = syn::parse_quote!(::interoptopus_delphi_types);
        let service_name_snake = self.service_name_snake_case();
        let function_name = format_ident!("{}_{}_panic_boundary", service_name_snake, method.name);
        let ordinary_name = format_ident!("{}_{}", service_name_snake, method.name);
        let ffi_attr = self.emit_panic_ffi_attr(&function_name, &ordinary_name);
        let service_type = &self.service_type;
        let method_name = &method.name;
        let enhanced_generics = Self::ensure_lifetime_parameter(&method.generics, &method.output);
        let where_clause = &enhanced_generics.where_clause;
        let is_mutable = matches!(method.receiver_kind, ReceiverKind::Mutable);
        let receiver_type = if is_mutable {
            quote! { *mut #service_type }
        } else {
            quote! { *const #service_type }
        };
        let params = self.emit_params(&method.inputs);
        let param_names = self.emit_param_names(&method.inputs);
        let params_with_comma = if method.inputs.is_empty() {
            quote! {}
        } else {
            quote! { #params, }
        };
        let names_with_comma = if method.inputs.is_empty() {
            quote! {}
        } else {
            quote! { #param_names, }
        };
        let unit_result = match &method.output {
            ReturnType::Default => true,
            ReturnType::Type(_, ty) => {
                matches!(ty.as_ref(), Type::Tuple(tuple) if tuple.elems.is_empty())
            }
        };
        let closure_output_type = match &method.output {
            ReturnType::Default => quote! { () },
            ReturnType::Type(_, ty) => {
                let service_ty = self.replace_self_with_service_type(ty);
                let processed_ty = Self::replace_anonymous_lifetimes(&service_ty, &enhanced_generics);
                quote! { #processed_ty }
            }
        };
        let output_decl = if unit_result {
            quote! {}
        } else {
            quote! { result_out: *mut #closure_output_type, }
        };
        let output_call = if unit_result {
            quote! {}
        } else {
            quote! { result_out, }
        };
        let body = if is_mutable {
            quote! {
                (&mut *instance).#method_name(#param_names)
            }
        } else {
            quote! {
                (&*instance).#method_name(#param_names)
            }
        };
        let call = if unit_result {
            quote! {
                unsafe { #helper::service::contain_pointer_method_unit(instance.cast(), move || -> #closure_output_type { #body }, buffer, capacity, written, required_out) }
            }
        } else {
            quote! {
                unsafe { #helper::service::contain_pointer_method(instance.cast(), move || -> #closure_output_type { #body }, result_out, buffer, capacity, written, required_out) }
            }
        };
        quote_spanned! { method.name.span() =>
            #ffi_attr
            unsafe fn #function_name #enhanced_generics(
                instance: #receiver_type,
                #params_with_comma
                #output_decl
                buffer: *mut u8,
                capacity: u32,
                written: *mut u32,
                required_out: *mut u64,
            ) -> u32 #where_clause {
                extern "C" fn panic_boundary_inner #enhanced_generics(
                    instance: #receiver_type,
                    #params_with_comma
                    #output_decl
                    buffer: *mut u8,
                    capacity: u32,
                    written: *mut u32,
                    required_out: *mut u64,
                ) -> u32 #where_clause {
                    #call
                }
                panic_boundary_inner(instance, #names_with_comma #output_call buffer, capacity, written, required_out)
            }
        }
    }

    fn emit_panic_boundary_destructor(&self) -> TokenStream {
        let helper: syn::Path = syn::parse_quote!(::interoptopus_delphi_types);
        let service_name_snake = self.service_name_snake_case();
        let function_name = format_ident!("{}_destroy_panic_boundary", service_name_snake);
        let ordinary_name = format_ident!("{}_destroy", service_name_snake);
        let ffi_attr = self.emit_panic_ffi_attr(&function_name, &ordinary_name);
        let service_type = &self.service_type;
        let shared = self.ownership == ServiceOwnership::Shared;
        let ownership = if shared {
            quote! { #helper::service::PointerServiceOwnership::Shared }
        } else {
            quote! { #helper::service::PointerServiceOwnership::Unique }
        };
        let generics = &self.generics;
        quote_spanned! { self.service_name.span() =>
            #[allow(clippy::ptr_cast_constness)]
            #ffi_attr
            unsafe fn #function_name #generics(
                instance: *const #service_type,
                buffer: *mut u8,
                capacity: u32,
                written: *mut u32,
                required_out: *mut u64,
            ) -> u32 {
                extern "C" fn panic_boundary_inner #generics(
                    instance: *const #service_type,
                    buffer: *mut u8,
                    capacity: u32,
                    written: *mut u32,
                    required_out: *mut u64,
                ) -> u32 {
                    unsafe {
                        #helper::service::contain_pointer_drop(
                            instance.cast(),
                            #ownership,
                            move || {
                                #helper::service::drop_pointer_owner::<#service_type>(instance, #ownership)
                            },
                            buffer,
                            capacity,
                            written,
                            required_out,
                        )
                    }
                }
                panic_boundary_inner(instance, buffer, capacity, written, required_out)
            }
        }
    }

    fn emit_params(&self, inputs: &[crate::service::model::ServiceParameter]) -> TokenStream {
        if inputs.is_empty() {
            quote_spanned! { self.service_name.span() => }
        } else {
            let params = inputs.iter().map(|param| {
                let name = &param.name;
                let ty = &param.ty;
                quote_spanned! { name.span() => #name: #ty }
            });

            quote_spanned! { self.service_name.span() =>
                #(#params),*
            }
        }
    }

    fn emit_param_names(&self, inputs: &[crate::service::model::ServiceParameter]) -> TokenStream {
        if inputs.is_empty() {
            quote_spanned! { self.service_name.span() => }
        } else {
            let names = inputs.iter().map(|param| &param.name);
            quote_spanned! { self.service_name.span() =>
                #(#names),*
            }
        }
    }

    fn extract_error_type_from_constructor(ctor: &ServiceMethod) -> TokenStream {
        match &ctor.output {
            ReturnType::Type(_, ty) => {
                // Try to extract E from ffi::Result<T, E>
                if let Type::Path(path) = ty.as_ref()
                    && let Some(segment) = path.path.segments.last()
                    && segment.ident == "Result"
                    && let syn::PathArguments::AngleBracketed(args) = &segment.arguments
                    && let Some(syn::GenericArgument::Type(_)) = args.args.first()
                    && let Some(syn::GenericArgument::Type(error_type)) = args.args.iter().nth(1)
                {
                    return quote_spanned! { ctor.name.span() => #error_type };
                }
                // Fallback - if we can't extract it, just use the Error type that should be in scope
                quote_spanned! { ctor.name.span() => Error }
            }
            ReturnType::Default => quote_spanned! { ctor.name.span() => Error },
        }
    }

    fn is_bare_self_ctor(&self, ctor: &ServiceMethod) -> bool {
        let ReturnType::Type(_, ty) = &ctor.output else { return false };
        let Type::Path(p) = ty.as_ref() else { return false };
        // Single-segment path matching `Self` or the service name.
        if p.path.segments.len() != 1 {
            return false;
        }
        let Some(seg) = p.path.segments.last() else { return false };
        seg.ident == "Self" || seg.ident == self.service_name
    }
}
