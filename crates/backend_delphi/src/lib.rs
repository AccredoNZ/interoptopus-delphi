//! Delphi declaration generation for Interoptopus 0.16.7.
//!
//! The backend deliberately emits static `cdecl` declarations. Rust owns all
//! allocations and the generated unit owns the link, runtime startup, and API
//! guard check. Managed wrappers are layered on these declarations in the
//! later generator phase. ABI-copy wrappers are emitted with the raw declarations.

use interoptopus::inventory::{FunctionId, RustInventory, TypeId};
use interoptopus::lang::function::{Argument, Function};
use interoptopus::lang::service::Service;
use interoptopus::lang::types::{Enum, Layout, Primitive, PrimitiveValue, Struct, TypeKind, TypePattern, VariantKind};
use interoptopus::pattern::guard::Hash;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

/// Target architecture used for pointer sizes, symbol spelling, and manifests.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Target {
    #[default]
    X86,
    X64,
}

impl Target {
    fn pointer_size(self) -> usize {
        if matches!(self, Self::X64) { 8 } else { 4 }
    }
    fn external_symbol(self, name: &str) -> String {
        if matches!(self, Self::X86) { format!("_{name}") } else { name.to_string() }
    }
}

/// Options for a generated Delphi unit.
#[derive(Clone, Debug)]
pub struct DelphiConfig {
    pub unit_name: String,
    pub rust_object: String,
    pub bindings_include: String,
    pub runtime_include: String,
    /// Win32 inventory guard for a combined unit generated on Win64.
    /// Without it, the unit is restricted to the generator's architecture.
    pub x86_guard: Option<u64>,
    pub target: Target,
    /// Optional command to record in the generated file header.
    pub regeneration_command: Option<String>,
    /// Explicit names of functions exposed through the panic-boundary ABI.
    pub panic_boundary_functions: Vec<String>,
    /// Exact service type names whose native pointer lifecycle uses panic-boundary exports.
    pub panic_boundary_services: Vec<String>,
    /// Optional, explicitly bounded token service lifecycle to expose as a Delphi class.
    pub token_service: Option<TokenService>,
}

/// Names the three panic-boundary exports used by a generated integer-token service.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TokenService {
    /// Delphi class identifier generated for the lifecycle adapter.
    pub class_name: String,
    /// Export that creates one positive token from one integer mode.
    pub create_function: String,
    /// Export that calls the service with one token and one integer mode.
    pub call_function: String,
    /// Export that consumes and disposes one token.
    pub dispose_function: String,
}

impl Default for DelphiConfig {
    fn default() -> Self {
        Self {
            unit_name: "RustBindings".to_string(),
            rust_object: "rust.obj".to_string(),
            bindings_include: "bindings.inc".to_string(),
            runtime_include: "runtime.inc".to_string(),
            x86_guard: None,
            target: if cfg!(target_arch = "x86") { Target::X86 } else { Target::X64 },
            regeneration_command: None,
            panic_boundary_functions: Vec::new(),
            panic_boundary_services: Vec::new(),
            token_service: None,
        }
    }
}

impl DelphiConfig {
    pub fn for_target(target: Target) -> Self {
        Self { target, ..Self::default() }
    }
}

/// A generated unit and its target-specific layout evidence.
#[derive(Clone, Debug)]
pub struct GeneratedBindings {
    /// Pascal unit text with CRLF line endings, ready to write to a file.
    pub unit: String,
    pub guard: u64,
    pub layout_x86: LayoutManifest,
    pub layout_x64: LayoutManifest,
    pub layout_check_program: String,
}

impl GeneratedBindings {
    /// Write the Pascal unit and both manifests to an output directory.
    pub fn write_to(&self, directory: &Path) -> Result<(), DelphiError> {
        fs::create_dir_all(directory).map_err(DelphiError::io)?;
        fs::write(directory.join(format!("{}.pas", self.unit_name())), &self.unit).map_err(DelphiError::io)?;
        fs::write(directory.join("layout-win32.json"), self.layout_x86.to_json()).map_err(DelphiError::io)?;
        fs::write(directory.join("layout-win64.json"), self.layout_x64.to_json()).map_err(DelphiError::io)?;
        fs::write(directory.join("layout-check.dpr"), &self.layout_check_program).map_err(DelphiError::io)?;
        Ok(())
    }

    fn unit_name(&self) -> &str {
        self.unit
            .lines()
            .find_map(|line| line.strip_prefix("unit "))
            .and_then(|x| x.strip_suffix(';'))
            .unwrap_or("RustBindings")
    }
}

#[derive(Debug)]
pub enum DelphiError {
    UnsupportedType(String),
    MissingType(String),
    MissingFunction(String),
    InvalidInventory(String),
    Io(std::io::Error),
}

impl DelphiError {
    fn io(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

impl std::fmt::Display for DelphiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnsupportedType(name) => write!(f, "unsupported Interoptopus type: {name}"),
            Self::MissingType(id) => write!(f, "inventory is missing type {id}"),
            Self::MissingFunction(id) => write!(f, "inventory is missing function {id}"),
            Self::InvalidInventory(message) => f.write_str(message),
            Self::Io(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for DelphiError {}

/// Backend facade mirroring the shape of the Interoptopus C# library pipeline.
pub struct DelphiBackend {
    config: DelphiConfig,
    extra_native_declarations: Option<String>,
}

impl DelphiBackend {
    pub fn new(config: DelphiConfig) -> Self {
        Self { config, extra_native_declarations: None }
    }

    /// Add Delphi interface declarations needed by a statically linked native library.
    pub fn with_native_declarations(mut self, declarations: impl Into<String>) -> Self {
        self.extra_native_declarations = Some(declarations.into());
        self
    }

    pub fn generate(&self, inventory: &RustInventory) -> Result<GeneratedBindings, DelphiError> {
        let compiled_target = if cfg!(target_arch = "x86") { Target::X86 } else { Target::X64 };
        if self.config.target != compiled_target {
            return Err(DelphiError::InvalidInventory("backend target does not match the compiled architecture".to_string()));
        }
        validate_inventory(inventory)?;
        validate_panic_boundary_functions(inventory, &self.config)?;
        validate_panic_boundary_services(inventory, &self.config)?;
        validate_token_service(inventory, &self.config)?;
        validate_names(inventory, &self.config)?;
        let guard = Hash::from_rust(inventory).hash();
        let mut x86 = LayoutBuilder::new(inventory, Target::X86);
        let mut x64 = LayoutBuilder::new(inventory, Target::X64);
        let layout_x86 = x86.build()?;
        let layout_x64 = x64.build()?;
        let mut writer = UnitWriter::new(&self.config, inventory, guard);
        writer.extra_native_declarations = self.extra_native_declarations.as_deref();
        let unit = delphi_line_endings(&writer.write()?);
        let layout_check_program = generate_layout_check_program(&self.config.unit_name, &layout_x86, &layout_x64);
        Ok(GeneratedBindings { unit, guard, layout_x86, layout_x64, layout_check_program })
    }

    pub fn write_buffers_to(&self, inventory: &RustInventory, directory: &Path) -> Result<(), DelphiError> {
        self.generate(inventory)?.write_to(directory)
    }
}

pub fn generate_unit(inventory: &RustInventory, config: DelphiConfig) -> Result<GeneratedBindings, DelphiError> {
    DelphiBackend::new(config).generate(inventory)
}

/// Compare normalized object exports with the registered inventory.
///
/// The object reader supplies the exact exclusion set for kit/runtime exports;
/// this function intentionally does not guess exclusions from prefixes.
pub fn check_registration(inventory: &RustInventory, exports: &[String], exclusions: &BTreeSet<String>, target: Target) -> Result<(), DelphiError> {
    let expected: BTreeSet<String> = inventory.functions.values().map(|function| function.name.clone()).collect();
    let actual: BTreeSet<String> = exports
        .iter()
        .map(|name| normalize_export(name, target))
        .filter(|name| !exclusions.contains(name))
        .collect();
    if let Some(name) = actual.difference(&expected).next() {
        return Err(DelphiError::InvalidInventory(format!("unregistered export: {name}")));
    }
    if let Some(name) = expected.difference(&actual).next() {
        return Err(DelphiError::InvalidInventory(format!("registered function is absent from object: {name}")));
    }
    Ok(())
}

fn normalize_export(name: &str, target: Target) -> String {
    let mut value = name.trim().to_string();
    if matches!(target, Target::X86) {
        value = value.strip_prefix('_').unwrap_or(&value).to_string();
    }
    if let Some((head, _)) = value
        .rsplit_once('@')
        .filter(|(head, suffix)| !head.is_empty() && suffix.chars().all(|ch| ch.is_ascii_digit()))
    {
        value = head.to_string();
    }
    value
}

fn validate_inventory(inventory: &RustInventory) -> Result<(), DelphiError> {
    for ty in inventory.types.values() {
        if let TypeKind::Enum(def) = &ty.kind
            && (def.repr.alignment.is_some()
                || !matches!(
                    def.repr.layout,
                    Layout::C
                        | Layout::Primitive(
                            Primitive::U8 | Primitive::I8 | Primitive::U16 | Primitive::I16 | Primitive::U32 | Primitive::I32 | Primitive::U64 | Primitive::I64
                        )
                ))
        {
            return Err(DelphiError::UnsupportedType(ty.name.clone()));
        }
        if let TypeKind::TypePattern(pattern) = &ty.kind
            && matches!(pattern, TypePattern::AsyncCallback(_) | TypePattern::TaskHandle)
        {
            return Err(DelphiError::UnsupportedType(ty.name.clone()));
        }
    }
    validate_managed_collection_elements(inventory)?;
    validate_wire_map_keys(inventory)?;
    if inventory.functions.values().any(|f| f.name.is_empty()) {
        return Err(DelphiError::InvalidInventory("an exported function has an empty name".to_string()));
    }
    if !inventory.functions.values().any(|f| f.name == "__api_guard") {
        return Err(DelphiError::InvalidInventory("inventory must register __api_guard for stale binding detection".to_string()));
    }
    Ok(())
}

fn validate_panic_boundary_functions(inventory: &RustInventory, config: &DelphiConfig) -> Result<(), DelphiError> {
    let mut seen = BTreeSet::new();
    for name in &config.panic_boundary_functions {
        if !seen.insert(name) {
            return Err(DelphiError::InvalidInventory(format!("duplicate panic-boundary opt-in: {name}")));
        }
        let (id, function) = inventory
            .functions
            .iter()
            .find(|(_, function)| &function.name == name)
            .ok_or_else(|| DelphiError::MissingFunction(name.clone()))?;
        if inventory
            .services
            .values()
            .any(|service| service.ctors.contains(id) || service.methods.contains(id) || service.destructor == *id)
        {
            return Err(DelphiError::InvalidInventory(format!("panic-boundary function {name} cannot be a service member")));
        }
        let args = &function.signature.arguments;
        let Some(suffix_len) = panic_boundary_suffix_len(inventory, function) else {
            return Err(DelphiError::InvalidInventory(format!(
                "panic-boundary function {name} must use supported inputs and a canonical typed-result or unit diagnostic suffix returning u32"
            )));
        };
        let prefix_len = args.len() - suffix_len;
        for argument in &args[..prefix_len] {
            if !is_supported_panic_value_type(inventory, argument.ty) {
                return Err(DelphiError::UnsupportedType(format!("panic-boundary input {} has an unsupported by-value type", argument.name)));
            }
        }
        if suffix_len == 5 {
            let result = panic_boundary_result_type(inventory, function)
                .ok_or_else(|| DelphiError::InvalidInventory(format!("panic-boundary result type is missing for {name}")))?;
            if !is_supported_panic_value_type(inventory, result) {
                return Err(DelphiError::UnsupportedType(format!("panic-boundary function {name} has an unsupported by-value result type")));
            }
        }
        let reserved_inputs = ["result_out", "buffer", "capacity", "written", "required_out", "required", "panic_boundary_inner"];
        for argument in &args[..prefix_len] {
            let identifier = pascal_identifier(&argument.name).trim_start_matches('&').to_ascii_lowercase();
            if reserved_inputs.contains(&identifier.as_str()) {
                return Err(DelphiError::InvalidInventory(format!("panic-boundary input identifier is reserved in {name}: {}", argument.name)));
            }
        }
        let mut raw_argument_names = BTreeSet::new();
        for argument in args {
            let identifier = pascal_identifier(&argument.name).trim_start_matches('&').to_ascii_lowercase();
            if !raw_argument_names.insert(identifier) {
                return Err(DelphiError::InvalidInventory(format!("panic-boundary argument identifier collision in {name}: {}", argument.name)));
            }
        }
    }
    Ok(())
}

fn validate_token_service(inventory: &RustInventory, config: &DelphiConfig) -> Result<(), DelphiError> {
    let Some(service) = &config.token_service else {
        return Ok(());
    };
    if !is_delphi_identifier(&service.class_name) || pascal_identifier(&service.class_name) != service.class_name {
        return Err(DelphiError::InvalidInventory(format!("token service class name is not a Delphi identifier: {}", service.class_name)));
    }
    let functions = [
        (&service.create_function, 1usize, "create"),
        (&service.call_function, 2usize, "call"),
        (&service.dispose_function, 1usize, "dispose"),
    ];
    let mut seen = BTreeSet::new();
    for (name, input_count, role) in functions {
        if !seen.insert(name) {
            return Err(DelphiError::InvalidInventory(format!("token service {role} function duplicates another lifecycle function: {name}")));
        }
        let matches: Vec<_> = inventory.functions.iter().filter(|(_, function)| &function.name == name).collect();
        let [(id, function)] = matches.as_slice() else {
            return Err(if matches.is_empty() {
                DelphiError::MissingFunction(name.clone())
            } else {
                DelphiError::InvalidInventory(format!("token service {role} function has ambiguous exports: {name}"))
            });
        };
        if !config.panic_boundary_functions.contains(name) {
            return Err(DelphiError::InvalidInventory(format!("token service {role} function must be explicitly opted into the panic boundary: {name}")));
        }
        if inventory
            .services
            .values()
            .any(|registered| registered.ctors.contains(id) || registered.methods.contains(id) || registered.destructor == **id)
        {
            return Err(DelphiError::InvalidInventory(format!("token service function {name} cannot be a native service member")));
        }
        if panic_boundary_suffix_len(inventory, function) != Some(5)
            || !matches!(panic_boundary_result_type(inventory, function), Some(result) if is_primitive_type(inventory, result, Primitive::I32))
            || function.signature.arguments.len() != input_count + 5
            || function.signature.arguments[..input_count]
                .iter()
                .any(|argument| !is_primitive_type(inventory, argument.ty, Primitive::I32))
        {
            return Err(DelphiError::InvalidInventory(format!(
                "token service {role} function {name} must have exactly {input_count} i32 input(s) and an i32 panic-boundary result"
            )));
        }
    }
    Ok(())
}

fn is_primitive_type(inventory: &RustInventory, id: TypeId, expected: Primitive) -> bool {
    matches!(inventory.types.get(&id).map(|ty| &ty.kind), Some(TypeKind::Primitive(actual)) if *actual == expected)
}

fn is_supported_panic_value_type(inventory: &RustInventory, id: TypeId) -> bool {
    let Some(ty) = inventory.types.get(&id) else {
        return false;
    };
    match &ty.kind {
        TypeKind::Primitive(Primitive::Void) | TypeKind::Opaque | TypeKind::Service | TypeKind::WireOnly(_) => false,
        TypeKind::Struct(def) if matches!(def.repr.layout, Layout::Opaque) => false,
        TypeKind::TypePattern(TypePattern::AsyncCallback(_) | TypePattern::TaskHandle) => false,
        _ => true,
    }
}

fn is_delphi_identifier(value: &str) -> bool {
    let mut chars = value.chars();
    matches!(chars.next(), Some(first) if first.is_ascii_alphabetic() || first == '_') && chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}

fn panic_boundary_system_type(name: &str, inputs: &[Argument]) -> String {
    let system_name = [
        "Boolean",
        "Byte",
        "Cardinal",
        "Double",
        "Exception",
        "Int64",
        "Integer",
        "NativeInt",
        "NativeUInt",
        "PAnsiChar",
        "ShortInt",
        "Single",
        "SmallInt",
        "TObject",
        "UInt64",
        "UTF8String",
        "UnicodeString",
        "Word",
    ]
    .iter()
    .find(|candidate| candidate.eq_ignore_ascii_case(name));
    if let Some(system_name) = system_name.filter(|system_name| inputs.iter().any(|argument| pascal_identifier(&argument.name).eq_ignore_ascii_case(system_name))) {
        let unit = if system_name.eq_ignore_ascii_case("Exception") { "SysUtils" } else { "System" };
        format!("{unit}.{system_name}")
    } else {
        name.to_string()
    }
}

fn qualify_shadowed_panic_symbols(output: &mut String, start: usize, inputs: &[Argument]) {
    let mut wrapper = output.split_off(start);
    let Some(body_start) = wrapper.find("begin\n") else {
        output.push_str(&wrapper);
        return;
    };
    let mut body = wrapper.split_off(body_start + "begin\n".len());
    for symbol in ["FillChar", "High", "Integer", "PAnsiChar", "SetString", "SizeOf", "UnicodeString"] {
        if inputs.iter().any(|argument| pascal_identifier(&argument.name).eq_ignore_ascii_case(symbol)) {
            body = body.replace(&format!("{symbol}("), &format!("System.{symbol}("));
        }
    }
    wrapper.push_str(&body);
    output.push_str(&wrapper);
}

fn panic_boundary_suffix_len(inventory: &RustInventory, function: &Function) -> Option<usize> {
    let is_primitive = |id: TypeId, expected: Primitive| matches!(inventory.types.get(&id).map(|ty| &ty.kind), Some(TypeKind::Primitive(actual)) if *actual == expected);
    let is_mut_pointer = |id: TypeId, expected: Primitive| matches!(inventory.types.get(&id).map(|ty| &ty.kind), Some(TypeKind::ReadWritePointer(inner)) if is_primitive(*inner, expected));
    let names_match = |start: usize, expected: &[&str]| {
        function.signature.arguments[start..]
            .iter()
            .zip(expected.iter())
            .all(|(argument, expected)| argument.name.eq_ignore_ascii_case(expected))
    };
    let args = &function.signature.arguments;
    if !is_primitive(function.signature.rval, Primitive::U32) {
        return None;
    }

    let is_mut_value_pointer =
        |id: TypeId| matches!(inventory.types.get(&id).map(|ty| &ty.kind), Some(TypeKind::ReadWritePointer(inner)) if is_supported_panic_value_type(inventory, *inner));
    if let Some(value_prefix_len) = args.len().checked_sub(5)
        && args[..value_prefix_len].iter().all(|argument| is_supported_panic_value_type(inventory, argument.ty))
        && names_match(value_prefix_len, &["result_out", "buffer", "capacity", "written", "required_out"])
        && is_mut_value_pointer(args[value_prefix_len].ty)
        && is_mut_pointer(args[value_prefix_len + 1].ty, Primitive::U8)
        && is_primitive(args[value_prefix_len + 2].ty, Primitive::U32)
        && is_mut_pointer(args[value_prefix_len + 3].ty, Primitive::U32)
        && is_mut_pointer(args[value_prefix_len + 4].ty, Primitive::U64)
    {
        return Some(5);
    }

    let unit_prefix_len = args.len().checked_sub(4)?;
    if args[..unit_prefix_len].iter().all(|argument| is_supported_panic_value_type(inventory, argument.ty))
        && names_match(unit_prefix_len, &["buffer", "capacity", "written", "required_out"])
        && is_mut_pointer(args[unit_prefix_len].ty, Primitive::U8)
        && is_primitive(args[unit_prefix_len + 1].ty, Primitive::U32)
        && is_mut_pointer(args[unit_prefix_len + 2].ty, Primitive::U32)
        && is_mut_pointer(args[unit_prefix_len + 3].ty, Primitive::U64)
    {
        return Some(4);
    }
    None
}

fn panic_boundary_result_type(inventory: &RustInventory, function: &Function) -> Option<TypeId> {
    if panic_boundary_suffix_len(inventory, function) != Some(5) {
        return None;
    }
    let result_pointer = function.signature.arguments[function.signature.arguments.len() - 5].ty;
    match inventory.types.get(&result_pointer).map(|ty| &ty.kind) {
        Some(TypeKind::ReadWritePointer(result)) => Some(*result),
        _ => None,
    }
}

fn service_name(inventory: &RustInventory, service: &Service) -> Result<String, DelphiError> {
    inventory
        .types
        .get(&service.ty)
        .map(|ty| ty.name.clone())
        .ok_or_else(|| DelphiError::MissingType(service.ty.to_string()))
}

fn service_panic_boundary_name(function: &Function) -> String {
    format!("{}_panic_boundary", function.name)
}

fn validate_panic_boundary_services(inventory: &RustInventory, config: &DelphiConfig) -> Result<(), DelphiError> {
    let mut seen = BTreeSet::new();
    for requested_name in &config.panic_boundary_services {
        if !seen.insert(requested_name) {
            return Err(DelphiError::InvalidInventory(format!("duplicate panic-boundary service opt-in: {requested_name}")));
        }
        let matches = inventory
            .services
            .values()
            .filter_map(|service| service_name(inventory, service).ok().filter(|name| name == requested_name).map(|_| service))
            .collect::<Vec<_>>();
        let [service] = matches.as_slice() else {
            return Err(DelphiError::InvalidInventory(format!("panic-boundary service {requested_name} must identify exactly one registered native service")));
        };
        if service.ctors.is_empty() {
            return Err(DelphiError::InvalidInventory(format!("panic-boundary service {requested_name} has no constructor")));
        }
        let mut members = service.ctors.to_vec();
        members.extend(service.methods.iter().copied());
        members.push(service.destructor);
        for member_id in members {
            let ordinary = inventory
                .functions
                .get(&member_id)
                .ok_or_else(|| DelphiError::MissingFunction(member_id.to_string()))?;
            let companion_name = service_panic_boundary_name(ordinary);
            let companions: Vec<_> = inventory.functions.values().filter(|function| function.name == companion_name).collect();
            let [companion] = companions.as_slice() else {
                return Err(DelphiError::InvalidInventory(format!("panic-boundary service {requested_name} requires exactly one companion export {companion_name}")));
            };
            if config.panic_boundary_functions.contains(&companion_name) {
                return Err(DelphiError::InvalidInventory(format!("service companion {companion_name} must be selected through panic_boundary_services")));
            }
            let unit_result = is_primitive_type(inventory, ordinary.signature.rval, Primitive::Void);
            let expected_suffix = if unit_result { 4 } else { 5 };
            let suffix = panic_boundary_suffix_len(inventory, companion);
            let prefix_len = companion.signature.arguments.len().checked_sub(expected_suffix);
            let prefix_matches = prefix_len.is_some_and(|prefix_len| {
                prefix_len == ordinary.signature.arguments.len()
                    && companion.signature.arguments[..prefix_len]
                        .iter()
                        .zip(&ordinary.signature.arguments)
                        .all(|(actual, expected)| actual.name == expected.name && actual.ty == expected.ty)
            });
            if prefix_matches {
                let prefix_len = prefix_len.unwrap_or_default();
                let reserved_inputs = ["result_out", "buffer", "capacity", "written", "required_out", "required", "panic_boundary_inner"];
                let mut argument_names = BTreeSet::new();
                for (index, argument) in companion.signature.arguments.iter().enumerate() {
                    let identifier = pascal_identifier(&argument.name).trim_start_matches('&').to_ascii_lowercase();
                    if !argument_names.insert(identifier.clone()) {
                        return Err(DelphiError::InvalidInventory(format!(
                            "panic-boundary service companion {companion_name} has colliding argument identifier {}",
                            argument.name
                        )));
                    }
                    if index < prefix_len && reserved_inputs.contains(&identifier.as_str()) {
                        return Err(DelphiError::InvalidInventory(format!(
                            "panic-boundary service companion {companion_name} has reserved input identifier {}",
                            argument.name
                        )));
                    }
                }
            }
            let result_matches = unit_result || (suffix == Some(5) && panic_boundary_result_type(inventory, companion) == Some(ordinary.signature.rval));
            if suffix != Some(expected_suffix) || !prefix_matches || !result_matches || !is_primitive_type(inventory, companion.signature.rval, Primitive::U32) {
                return Err(DelphiError::InvalidInventory(format!(
                    "panic-boundary service companion {companion_name} does not match its ordinary native service member"
                )));
            }
        }
    }
    Ok(())
}

fn validate_wire_map_keys(inventory: &RustInventory) -> Result<(), DelphiError> {
    fn tuple_enum(inventory: &RustInventory, id: TypeId, active: &mut HashSet<TypeId>) -> Result<Option<String>, DelphiError> {
        if !active.insert(id) {
            return Ok(None);
        }
        let ty = inventory.types.get(&id).ok_or_else(|| DelphiError::MissingType(id.to_string()))?;
        let result = match &ty.kind {
            TypeKind::Enum(def) if def.variants.iter().any(|v| matches!(v.kind, VariantKind::Tuple(_))) => Some(ty.name.clone()),
            TypeKind::Struct(def) => {
                let mut found = None;
                for field in &def.fields {
                    if let Some(name) = tuple_enum(inventory, field.ty, active)? {
                        found = Some(name);
                        break;
                    }
                }
                found
            }
            TypeKind::Array(array) => tuple_enum(inventory, array.ty, active)?,
            TypeKind::TypePattern(TypePattern::Option(value))
            | TypeKind::TypePattern(TypePattern::Vec(value))
            | TypeKind::TypePattern(TypePattern::Slice(value))
            | TypeKind::TypePattern(TypePattern::SliceMut(value))
            | TypeKind::TypePattern(TypePattern::Wire(value)) => tuple_enum(inventory, *value, active)?,
            TypeKind::TypePattern(TypePattern::Result(ok, error)) => tuple_enum(inventory, *ok, active)?.or(tuple_enum(inventory, *error, active)?),
            TypeKind::WireOnly(interoptopus::lang::types::WireOnly::Option(value)) | TypeKind::WireOnly(interoptopus::lang::types::WireOnly::Vec(value)) => {
                tuple_enum(inventory, *value, active)?
            }
            TypeKind::WireOnly(interoptopus::lang::types::WireOnly::Map(key, value)) => tuple_enum(inventory, *key, active)?.or(tuple_enum(inventory, *value, active)?),
            _ => None,
        };
        active.remove(&id);
        Ok(result)
    }

    for ty in inventory.types.values() {
        if let TypeKind::WireOnly(interoptopus::lang::types::WireOnly::Map(key, _)) = &ty.kind {
            if matches!(
                inventory.types.get(key).map(|item| &item.kind),
                Some(TypeKind::WireOnly(
                    interoptopus::lang::types::WireOnly::Option(_) | interoptopus::lang::types::WireOnly::Vec(_) | interoptopus::lang::types::WireOnly::Map(_, _)
                )) | Some(TypeKind::TypePattern(TypePattern::Option(_) | TypePattern::Result(_, _)))
            ) {
                return Err(DelphiError::UnsupportedType(format!("wire map key {} uses an unsupported wrapped key", ty.name)));
            }
            if let Some(enum_name) = tuple_enum(inventory, *key, &mut HashSet::new())? {
                return Err(DelphiError::UnsupportedType(format!("wire map key {} contains tuple enum {enum_name}", ty.name)));
            }
        }
    }
    Ok(())
}

fn type_contains_managed_value(inventory: &RustInventory, id: TypeId, active: &mut HashSet<TypeId>) -> Result<bool, DelphiError> {
    if !active.insert(id) {
        return Ok(false);
    }
    let kind = inventory.types.get(&id).ok_or_else(|| DelphiError::MissingType(id.to_string()))?.kind.clone();
    let result = match kind {
        TypeKind::TypePattern(
            TypePattern::CStrPointer
            | TypePattern::Utf8String
            | TypePattern::Vec(_)
            | TypePattern::Slice(_)
            | TypePattern::SliceMut(_)
            | TypePattern::Wire(_)
            | TypePattern::NamedCallback(_),
        )
        | TypeKind::WireOnly(_) => true,
        TypeKind::TypePattern(TypePattern::Option(value)) => type_contains_managed_value(inventory, value, active)?,
        TypeKind::TypePattern(TypePattern::Result(ok, error)) => {
            type_contains_managed_value(inventory, ok, active)? || type_contains_managed_value(inventory, error, active)?
        }
        TypeKind::Struct(def) => def
            .fields
            .iter()
            .map(|field| type_contains_managed_value(inventory, field.ty, active))
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .any(|found| found),
        TypeKind::Array(array) => type_contains_managed_value(inventory, array.ty, active)?,
        TypeKind::Enum(def) => def.variants.iter().try_fold(false, |found, variant| {
            let payload = match variant.kind {
                VariantKind::Tuple(payload) => type_contains_managed_value(inventory, payload, active)?,
                VariantKind::Unit(_) => false,
            };
            Ok::<bool, DelphiError>(found || payload)
        })?,
        TypeKind::Primitive(_)
        | TypeKind::FnPointer(_)
        | TypeKind::ReadPointer(_)
        | TypeKind::ReadWritePointer(_)
        | TypeKind::Service
        | TypeKind::Opaque
        | TypeKind::TypePattern(
            TypePattern::Version | TypePattern::Bool | TypePattern::CChar | TypePattern::CVoid | TypePattern::AsyncCallback(_) | TypePattern::TaskHandle,
        ) => false,
    };
    active.remove(&id);
    Ok(result)
}

fn validate_managed_collection_elements(inventory: &RustInventory) -> Result<(), DelphiError> {
    for ty in inventory.types.values() {
        let element = match ty.kind {
            TypeKind::TypePattern(TypePattern::Vec(element) | TypePattern::Slice(element) | TypePattern::SliceMut(element)) => element,
            _ => continue,
        };
        if type_contains_managed_value(inventory, element, &mut HashSet::new())? {
            return Err(DelphiError::UnsupportedType(format!("managed collection element in {} contains an owned or managed FFI value", ty.name)));
        }
    }
    Ok(())
}
fn insert_name(scope: &mut BTreeMap<String, String>, identifier: &str, original: String) -> Result<(), DelphiError> {
    let key = identifier.trim_start_matches('&').to_ascii_lowercase();
    if let Some(first) = scope.get(&key) {
        if first != &original {
            return Err(DelphiError::InvalidInventory(format!("Pascal identifier collision for {identifier}: {first} and {original}")));
        }
    } else {
        scope.insert(key, original);
    }
    Ok(())
}

fn wire_helper_ids(inventory: &RustInventory) -> Result<BTreeSet<TypeId>, DelphiError> {
    let mut ids = BTreeSet::new();
    let mut pending: Vec<TypeId> = inventory
        .types
        .values()
        .filter_map(|ty| match ty.kind {
            TypeKind::TypePattern(TypePattern::Wire(inner)) => Some(inner),
            _ => None,
        })
        .collect();
    while let Some(id) = pending.pop() {
        if !ids.insert(id) {
            continue;
        }
        let ty = inventory.types.get(&id).ok_or_else(|| DelphiError::MissingType(id.to_string()))?;
        match &ty.kind {
            TypeKind::Struct(def) => pending.extend(def.fields.iter().map(|field| field.ty)),
            TypeKind::WireOnly(interoptopus::lang::types::WireOnly::Vec(element)) | TypeKind::WireOnly(interoptopus::lang::types::WireOnly::Option(element)) => {
                pending.push(*element)
            }
            TypeKind::WireOnly(interoptopus::lang::types::WireOnly::Map(key, value)) => {
                pending.push(*key);
                pending.push(*value);
            }
            _ => {}
        }
    }
    Ok(ids)
}

fn validate_names(inventory: &RustInventory, config: &DelphiConfig) -> Result<(), DelphiError> {
    let writer = UnitWriter::new(config, inventory, 0);
    let mut globals = BTreeMap::new();
    let wire_ids = wire_helper_ids(inventory)?;
    if inventory
        .types
        .values()
        .any(|ty| matches!(ty.kind, TypeKind::TypePattern(TypePattern::NamedCallback(_))))
    {
        insert_name(&mut globals, "TInteroptopusCallbackErrorState", "generated callback error state".into())?;
        insert_name(&mut globals, "PInteroptopusCallbackErrorState", "generated callback error state pointer".into())?;
    }
    for builtin in [
        "Byte",
        "ShortInt",
        "Word",
        "SmallInt",
        "Cardinal",
        "Integer",
        "UInt64",
        "Int64",
        "NativeUInt",
        "NativeInt",
        "Single",
        "Double",
        "Boolean",
        "ByteBool",
        "WordBool",
        "LongBool",
        "Currency",
        "TDateTime",
        "Pointer",
        "PAnsiChar",
        "UTF8String",
        "TObject",
        "Exception",
    ] {
        insert_name(&mut globals, builtin, format!("Delphi builtin {builtin}"))?;
    }
    for generated in [
        "RustAllocationCount",
        "RustDeallocationCount",
        "RustReallocationCount",
        "RustApiGuardCheck",
        "RustExpectedApiGuard",
        "RustUnwindStart",
        "RustUnwindEnd",
        "RustUnwindStartAddress",
        "RustUnwindEndAddress",
        "RustUnwindRecordCount",
    ] {
        insert_name(&mut globals, generated, format!("generated runtime identifier {generated}"))?;
    }
    if !config.panic_boundary_functions.is_empty() || !config.panic_boundary_services.is_empty() {
        insert_name(&mut globals, "EDelphiRustPanic", "generated Rust panic exception".into())?;
        insert_name(&mut globals, "EDelphiRustPanicProtocol", "generated Rust panic protocol exception".into())?;
    }
    if config.token_service.is_some() || !config.panic_boundary_services.is_empty() {
        insert_name(&mut globals, "EDelphiRustService", "generated Rust service lifecycle exception".into())?;
    }
    for (id, ty) in &inventory.types {
        let original = format!("type {} [{id}]", ty.name);
        let identifier = writer.type_name(*id)?;
        let emits = match &ty.kind {
            TypeKind::Primitive(_) | TypeKind::WireOnly(_) => false,
            TypeKind::TypePattern(p) => !matches!(p, TypePattern::Bool | TypePattern::CChar | TypePattern::CVoid | TypePattern::CStrPointer | TypePattern::Version),
            TypeKind::ReadPointer(inner) | TypeKind::ReadWritePointer(inner) => {
                if identifier.starts_with("PRust_") {
                    insert_name(&mut globals, &identifier, format!("pointer to type {inner}"))?;
                }
                false
            }
            _ => true,
        };
        if emits {
            insert_name(&mut globals, &identifier, original.clone())?;
        }
        match &ty.kind {
            TypeKind::Struct(def) => {
                let mut fields = BTreeMap::new();
                if def.repr.alignment.is_some() {
                    insert_name(&mut fields, "RustAlignmentAnchor", "generated alignment anchor".into())?;
                }
                for field in &def.fields {
                    insert_name(&mut fields, &pascal_identifier(&field.name), format!("{}.{}", ty.name, field.name))?;
                }
            }
            TypeKind::Enum(def) => {
                let mut variants = BTreeMap::new();
                for v in &def.variants {
                    insert_name(&mut variants, &pascal_identifier(&v.name), format!("{}::{}", ty.name, v.name))?;
                }
            }
            TypeKind::FnPointer(signature) => validate_arguments(&signature.arguments, &ty.name, &mut BTreeMap::new())?,
            TypeKind::TypePattern(TypePattern::NamedCallback(signature)) => {
                let callback_identifier = pattern_identifier(&ty.name, &TypePattern::NamedCallback(signature.clone()));
                for suffix in ["Method", "Function", "Destructor"] {
                    insert_name(&mut globals, &format!("{}{}", callback_identifier, suffix), format!("generated callback {} for {}", suffix, original))?;
                }
                insert_name(&mut globals, &format!("T{}Context", callback_identifier), format!("generated callback context for {}", original))?;
                insert_name(&mut globals, &format!("P{}Context", callback_identifier), format!("generated callback context pointer for {}", original))?;
                insert_name(&mut globals, &format!("{}Trampoline", callback_identifier), format!("generated callback trampoline for {}", original))?;
                let mut args = BTreeMap::new();
                insert_name(&mut args, "RustContext", "generated callback context".into())?;
                validate_arguments(&signature.arguments, &ty.name, &mut args)?;
            }
            TypeKind::TypePattern(TypePattern::Slice(inner) | TypePattern::SliceMut(inner)) => {
                let alias = format!("PRust_{}", writer.type_name(*inner)?.trim_start_matches('&'));
                insert_name(&mut globals, &alias, format!("pointer to type {inner}"))?;
            }
            _ => {}
        }
        if matches!(
            &ty.kind,
            TypeKind::Struct(def)
                if !matches!(def.repr.layout, Layout::Transparent | Layout::Opaque)
                    && wire_ids.contains(id)
        ) {
            insert_name(&mut globals, &format!("TWire_{}", pascal_identifier(&ty.name)), format!("generated wire type for {}", original))?;
        }
        if wire_ids.contains(id) {
            let helper = writer.wire_helper_name(*id)?;
            for suffix in ["Size", "Write", "Read", "Cleanup"] {
                insert_name(&mut globals, &format!("{helper}{suffix}"), format!("generated wire helper for {}", original))?;
            }
            if matches!(&ty.kind, TypeKind::WireOnly(interoptopus::lang::types::WireOnly::Option(_))) {
                insert_name(&mut globals, &writer.wire_public_type_name(*id)?, format!("generated wire option for {}", original))?;
            }
        }
        if matches!(&ty.kind, TypeKind::TypePattern(TypePattern::Result(ok, _)) if writer.is_managed_type(*ok)?) {
            insert_name(&mut globals, &writer.managed_result_type_name(*id)?, format!("generated managed result for {}", original))?;
        }
    }
    for c in inventory.constants.values() {
        insert_name(&mut globals, &pascal_identifier(&c.name), format!("constant {}", c.name))?;
    }
    for f in inventory.functions.values() {
        let service_boundary = writer.panic_boundary_service_for_function(f).is_some();
        let panic_boundary = config.panic_boundary_functions.contains(&f.name) || service_boundary;
        let name = if f.name == "__api_guard" {
            "RustApiGuard".into()
        } else {
            pascal_identifier(&f.name)
        };
        insert_name(&mut globals, &name, format!("function {}", f.name))?;
        let mut args = BTreeMap::new();
        if panic_boundary {
            insert_name(&mut globals, &format!("{name}_PanicRaw"), format!("generated panic-boundary raw function for {}", f.name))?;
            let mut locals = vec!["PanicValue", "PanicBuffer", "PanicWritten", "PanicRequired", "PanicStatus", "PanicText"];
            if writer.emit_panic_boundary_uses_managed_wrapper(f)? {
                locals.extend(["PanicValueInitialized", "PrimaryException"]);
            }
            for local in locals {
                insert_name(&mut args, local, format!("generated panic-boundary local for {}", f.name))?;
            }
        }
        let managed = writer.has_managed_type(f)?;
        if writer.service_for_id(f).is_some() || writer.needs_wrapper(f)? && !managed {
            insert_name(&mut globals, &format!("{name}_Raw"), format!("generated raw function for {}", f.name))?;
        }
        if writer.needs_wrapper(f)? && !managed {
            if writer.needs_win32_return_bridge(f.signature.rval)? {
                insert_name(&mut args, "RawResult", "generated return bridge".into())?;
            }
            for (i, arg) in f.signature.arguments.iter().enumerate() {
                if writer.is_record(arg.ty)? && writer.aggregate_size(arg.ty, Target::X64)? > 8 {
                    insert_name(&mut args, &format!("RustCopy{i}"), format!("generated copy for {}.{}", f.name, arg.name))?;
                }
            }
        }
        if managed {
            insert_name(&mut globals, &format!("{name}_Managed"), format!("generated managed function for {}", f.name))?;
            let bridge = writer.needs_win32_return_bridge(f.signature.rval)?;
            if bridge {
                insert_name(&mut args, "RawAbiResult", format!("generated managed local RawAbiResult for {}", f.name))?;
            }
            if writer.is_managed_type(f.signature.rval)? {
                insert_name(&mut args, "RawResult", format!("generated managed local RawResult for {}", f.name))?;
            }
            if matches!(inventory.types.get(&f.signature.rval).map(|ty| &ty.kind), Some(TypeKind::TypePattern(TypePattern::Wire(_)))) {
                insert_name(&mut args, "WireOffset", format!("generated managed local WireOffset for {}", f.name))?;
            }
            if matches!(inventory.types.get(&f.signature.rval).map(|ty| &ty.kind), Some(TypeKind::TypePattern(TypePattern::Utf8String))) {
                insert_name(&mut args, "RawUtf8", format!("generated managed local RawUtf8 for {}", f.name))?;
            }
            if let Some(TypeKind::TypePattern(TypePattern::Result(ok, _))) = inventory.types.get(&f.signature.rval).map(|ty| &ty.kind) {
                if matches!(inventory.types.get(ok).map(|ty| &ty.kind), Some(TypeKind::TypePattern(TypePattern::Utf8String))) {
                    insert_name(&mut args, "RawOkUtf8", format!("generated managed local RawOkUtf8 for {}", f.name))?;
                }
                if matches!(inventory.types.get(ok).map(|ty| &ty.kind), Some(TypeKind::TypePattern(TypePattern::Wire(_)))) {
                    insert_name(&mut args, "RawOkWireOffset", format!("generated managed local RawOkWireOffset for {}", f.name))?;
                }
            }
            let mut callback_pending = false;
            for (index, arg) in f.signature.arguments.iter().enumerate() {
                let arg_name = pascal_identifier(&arg.name);
                let kind = inventory.types.get(&arg.ty).ok_or_else(|| DelphiError::MissingType(arg.ty.to_string()))?.kind.clone();
                match kind {
                    TypeKind::TypePattern(TypePattern::CStrPointer) => {
                        insert_name(&mut args, &format!("{}Utf8", arg_name), format!("generated string local for {}.{}", f.name, arg.name))?;
                    }
                    TypeKind::TypePattern(TypePattern::Utf8String) => {
                        for suffix in ["Raw", "Utf8", "Owned"] {
                            insert_name(&mut args, &format!("{}{}", arg_name, suffix), format!("generated string local for {}.{}", f.name, arg.name))?;
                        }
                    }
                    TypeKind::TypePattern(TypePattern::Slice(_) | TypePattern::SliceMut(_)) => {
                        insert_name(&mut args, &format!("{}Raw", arg_name), format!("generated slice local for {}.{}", f.name, arg.name))?;
                    }
                    TypeKind::TypePattern(TypePattern::Vec(_)) => {
                        for suffix in ["Raw", "Owned"] {
                            insert_name(&mut args, &format!("{}{}", arg_name, suffix), format!("generated vector local for {}.{}", f.name, arg.name))?;
                        }
                    }
                    TypeKind::TypePattern(TypePattern::Wire(_)) => {
                        for suffix in ["Raw", "Len", "Capacity", "Owned", "WireOffset"] {
                            insert_name(&mut args, &format!("{}{}", arg_name, suffix), format!("generated wire local for {}.{}", f.name, arg.name))?;
                        }
                    }
                    TypeKind::TypePattern(TypePattern::NamedCallback(_)) => {
                        for suffix in ["Raw", "Context"] {
                            insert_name(&mut args, &format!("{}{}", arg_name, suffix), format!("generated callback local for {}.{}", f.name, arg.name))?;
                        }
                        if !callback_pending {
                            insert_name(&mut args, "CallbackPending", format!("generated callback local for {}", f.name))?;
                            insert_name(&mut args, "PendingException", format!("generated callback local for {}", f.name))?;
                            callback_pending = true;
                        }
                    }
                    _ => {
                        if writer.is_record(arg.ty)? && writer.aggregate_size(arg.ty, Target::X64)? > 8 {
                            insert_name(&mut args, &format!("RustCopy{}", index), format!("generated copy for {}.{}", f.name, arg.name))?;
                        }
                    }
                }
            }
        }
        validate_arguments(&f.signature.arguments, &f.name, &mut args)?;
    }
    for service in inventory.services.values() {
        let class_name = writer.service_type_name(service)?;
        insert_name(&mut globals, &class_name, format!("service {}", service.ty))?;
        let mut members = BTreeMap::new();
        for member in ["FHandle", "CreateFromHandle", "Handle", "Clear", "Destroy"] {
            insert_name(&mut members, member, format!("service member {}.{}", class_name, member))?;
        }
        for id in &service.ctors {
            let function = inventory.functions.get(id).ok_or_else(|| DelphiError::MissingFunction(id.to_string()))?;
            insert_name(&mut members, &writer.service_method_name(service, function)?, format!("service constructor {}", function.name))?;
            insert_name(&mut globals, &writer.service_ctor_result_name(service, function)?, format!("service result {}", function.name))?;
            let mut ctor_args = BTreeMap::new();
            insert_name(&mut ctor_args, "RawResult", format!("generated service constructor local RawResult for {}", function.name))?;
            validate_arguments(&function.signature.arguments, &function.name, &mut ctor_args)?;
        }
        for id in &service.methods {
            let function = inventory.functions.get(id).ok_or_else(|| DelphiError::MissingFunction(id.to_string()))?;
            insert_name(&mut members, &writer.service_method_name(service, function)?, format!("service method {}", function.name))?;
        }
        inventory
            .functions
            .get(&service.destructor)
            .ok_or_else(|| DelphiError::MissingFunction(service.destructor.to_string()))?;
    }
    if let Some(service) = &config.token_service {
        if ["FToken", "Create", "Call", "Close", "Destroy"]
            .iter()
            .any(|member| member.eq_ignore_ascii_case(&service.class_name))
        {
            return Err(DelphiError::InvalidInventory(format!("token service class name collides with generated member: {}", service.class_name)));
        }
        insert_name(&mut globals, &service.class_name, "generated token service class".into())?;
    }
    Ok(())
}

fn validate_arguments(args: &[Argument], owner: &str, scope: &mut BTreeMap<String, String>) -> Result<(), DelphiError> {
    for arg in args {
        insert_name(scope, &pascal_identifier(&arg.name), format!("argument {owner}.{}", arg.name))?;
    }
    Ok(())
}

struct UnitWriter<'a> {
    config: &'a DelphiConfig,
    inventory: &'a RustInventory,
    guard: u64,
    extra_native_declarations: Option<&'a str>,
    emitted: BTreeSet<TypeId>,
    definitions: Vec<String>,
    bodies: String,
    pointer_aliases: BTreeSet<String>,
    service_methods: BTreeSet<FunctionId>,
    service_ctors: BTreeSet<FunctionId>,
    service_destructors: BTreeSet<FunctionId>,
}

impl<'a> UnitWriter<'a> {
    fn new(config: &'a DelphiConfig, inventory: &'a RustInventory, guard: u64) -> Self {
        Self {
            config,
            inventory,
            guard,
            extra_native_declarations: None,
            emitted: BTreeSet::new(),
            definitions: Vec::new(),
            bodies: String::new(),
            pointer_aliases: BTreeSet::new(),
            service_methods: BTreeSet::new(),
            service_ctors: BTreeSet::new(),
            service_destructors: BTreeSet::new(),
        }
    }

    fn write(mut self) -> Result<String, DelphiError> {
        let combined = self.config.target == Target::X64 && self.config.x86_guard.is_some();
        for service in self.inventory.services.values() {
            self.service_ctors.extend(service.ctors.iter().copied());
            self.service_methods.extend(service.methods.iter().copied());
            self.service_destructors.insert(service.destructor);
        }
        let ids: Vec<TypeId> = self.inventory.types.keys().copied().collect();
        for id in ids {
            self.emit_definition(id)?;
        }
        let wire_roots: Vec<TypeId> = self
            .inventory
            .types
            .values()
            .filter_map(|ty| match ty.kind {
                TypeKind::TypePattern(TypePattern::Wire(inner)) => Some(inner),
                _ => None,
            })
            .collect();
        for id in wire_roots {
            self.emit_wire_public_definition(id)?;
        }
        let result_ids: Vec<TypeId> = self.inventory.types.keys().copied().collect();
        for id in result_ids {
            self.emit_managed_result_definition(id)?;
        }
        let mut out = String::new();
        out.push_str(&generated_file_header(self.config.regeneration_command.as_deref()));
        writeln!(out, "unit {};", pascal_unit_name(&self.config.unit_name)).unwrap();
        if !combined {
            let (cpu, name) = match self.config.target {
                Target::X86 => ("CPUX86", "Win32"),
                Target::X64 => ("CPUX64", "Win64"),
            };
            writeln!(out, "\n{{$IFNDEF {cpu}}}\n{{$MESSAGE ERROR 'Generated bindings target {name}'}}\n{{$ENDIF}}").unwrap();
        }
        out.push_str("\ninterface\n\nuses\n  System.SysUtils, System.TypInfo, Winapi.Windows, System.Generics.Collections, System.Generics.Defaults;\n\n");
        out.push_str("{$IFNDEF DELPHI_RUST_ALLOCATOR}\n{$MESSAGE ERROR 'Generated bindings require DELPHI_RUST_ALLOCATOR'}\n{$ENDIF}\n");
        writeln!(out, "{{$L {}}}", self.config.rust_object).unwrap();
        out.push_str("{$ALIGN 8}\n{$MINENUMSIZE 4}\n{$SCOPEDENUMS ON}\ntype\n");
        if self.definitions.is_empty() {
            out.push_str("  TRustEmpty = record end;\n");
        }
        for definition in &self.definitions {
            out.push_str(definition);
        }
        if !self.config.panic_boundary_functions.is_empty() || !self.config.panic_boundary_services.is_empty() {
            out.push_str("  EDelphiRustPanic = class(Exception)\n  public\n    Status: Cardinal;\n    Written: Cardinal;\n    Required: UInt64;\n    constructor CreateDiagnostic(AStatus, AWritten: Cardinal; ARequired: UInt64; const Text: string);\n  end;\n  EDelphiRustPanicProtocol = class(Exception)\n  end;\n\n");
        }
        if !self.config.panic_boundary_services.is_empty() {
            out.push_str("  EDelphiRustService = class(Exception)\n  public\n    Status: Cardinal;\n    constructor CreateStatus(AStatus: Cardinal);\n  end;\n\n");
        } else if self.config.token_service.is_some() {
            out.push_str("  EDelphiRustService = class(Exception)\n  end;\n\n");
        }
        out.push('\n');
        self.emit_service_declarations(&mut out)?;
        self.emit_token_service_declaration(&mut out);
        self.emit_constants(&mut out)?;
        self.emit_declarations(&mut out)?;
        out.push_str("\nfunction RustAllocationCount: Integer;\nfunction RustDeallocationCount: Integer;\nfunction RustReallocationCount: Integer;\n{$IFDEF CPUX64}\nfunction RustUnwindRecordCount: NativeUInt;\n{$ENDIF}\nprocedure RustApiGuardCheck;\n");
        if let Some(declarations) = self.extra_native_declarations
            && !declarations.is_empty()
        {
            out.push('\n');
            out.push_str(declarations.trim_end_matches(['\r', '\n']));
            out.push('\n');
        }
        out.push_str("\nimplementation\n\n");
        writeln!(out, "{{$I {}}}", self.config.bindings_include).unwrap();
        writeln!(out, "{{$I {}}}\n", self.config.runtime_include).unwrap();
        if !self.config.panic_boundary_functions.is_empty() || !self.config.panic_boundary_services.is_empty() {
            out.push_str("{$IFDEF REAL_TYPE_INFO}\n{$I unwind_runtime.inc}\n{$I typeinfo.inc}\n{$ENDIF}\n");
        }
        out.push_str("function RustAllocationCount: Integer;\nbegin\n  Result := RustAllocCount;\nend;\n\nfunction RustDeallocationCount: Integer;\nbegin\n  Result := RustDeallocCount;\nend;\n\nfunction RustReallocationCount: Integer;\nbegin\n  Result := RustReallocCount;\nend;\n\n");
        out.push_str("{$IFDEF CPUX64}\nprocedure RustUnwindStart; external name 'rust_unwind_start';\nprocedure RustUnwindEnd; external name 'rust_unwind_end';\nfunction RustUnwindStartAddress: Pointer; assembler;\nasm\n  LEA RAX, RustUnwindStart\nend;\nfunction RustUnwindEndAddress: Pointer; assembler;\nasm\n  LEA RAX, RustUnwindEnd\nend;\nfunction RustUnwindRecordCount: NativeUInt;\nvar TableStart, TableEnd: NativeUInt;\nbegin\n  TableStart := NativeUInt(RustUnwindStartAddress);\n  TableEnd := NativeUInt(RustUnwindEndAddress);\n  if (TableEnd < TableStart) or ((TableEnd - TableStart) mod 12 <> 0) then\n    raise Exception.Create('Invalid Rust unwind table');\n  Result := (TableEnd - TableStart) div 12;\nend;\n{$ENDIF}\n\n");
        out.push_str("function RustHashRecord(const Data; Count: NativeUInt): Integer;\nvar P: PByte; I: NativeUInt;\nbegin\n  P := @Data; Result := 17;\n  for I := 0 to Count - 1 do Result := Result * 31 + P[I];\nend;\n\n");
        self.emit_wire_helpers(&mut out)?;
        if !self.config.panic_boundary_functions.is_empty() || !self.config.panic_boundary_services.is_empty() {
            out.push_str("constructor EDelphiRustPanic.CreateDiagnostic(AStatus, AWritten: Cardinal; ARequired: UInt64; const Text: string);\nbegin\n  inherited Create(Text);\n  Status := AStatus;\n  Written := AWritten;\n  Required := ARequired;\nend;\n\n");
        }
        out.push_str(&self.bodies);
        self.emit_callback_helpers(&mut out)?;
        self.emit_service_bodies(&mut out)?;
        self.emit_token_service_body(&mut out);
        if !self.config.panic_boundary_services.is_empty() {
            out.push_str("constructor EDelphiRustService.CreateStatus(AStatus: Cardinal);\nbegin\n  Status := AStatus;\n  inherited CreateFmt('Rust native service boundary refused operation with status %d', [AStatus]);\nend;\n\n");
        }
        self.emit_wrappers(&mut out)?;
        if combined {
            writeln!(out, "{{$IFDEF CPUX64}}\nconst RustExpectedApiGuard: UInt64 = ${:016X};\n{{$ENDIF}}", self.guard).unwrap();
            writeln!(out, "{{$IFDEF CPUX86}}\nconst RustExpectedApiGuard: UInt64 = ${:016X};\n{{$ENDIF}}", self.config.x86_guard.unwrap_or(self.guard)).unwrap();
        } else {
            let guard = match self.config.target {
                Target::X86 => self.config.x86_guard.unwrap_or(self.guard),
                Target::X64 => self.guard,
            };
            writeln!(out, "const RustExpectedApiGuard: UInt64 = ${guard:016X};").unwrap();
        }
        out.push_str("\nprocedure RustApiGuardCheck;\nvar RustActualApiGuard: UInt64;\nbegin\n  RustActualApiGuard := RustApiGuard;\n  if RustActualApiGuard <> RustExpectedApiGuard then\n    raise Exception.CreateFmt('Rust API guard mismatch in ");
        out.push_str(&pascal_unit_name(&self.config.unit_name));
        out.push_str(": unit $%16.16x, object $%16.16x', [RustExpectedApiGuard, RustActualApiGuard]);\nend;\n\ninitialization\n  System.IsMultiThread := True;\n  if not Assigned(System.TypInfo.GetRecCompareAddrs) then\n    System.TypInfo.GetRecCompareAddrs := @System.TypInfo.GetRecordCompareAddrs;\n  BindImports;\n{$IF Declared(DelphiRustInitializeStackCookie)}\n  DelphiRustInitializeStackCookie;\n{$IFEND}\n{$IF Declared(DelphiRustInitializeTls)}\n  DelphiRustInitializeTls;\n{$ELSE}\n  EmuTlsSlot := FlsAlloc(@ReleaseEmuTls);\n  if EmuTlsSlot = High(DWORD) then\n    raise Exception.Create('Unable to allocate the Rust emulated TLS slot');\n{$IFEND}\n{$IFDEF CPUX64}\n  RustUnwindRecordCount;\n{$ENDIF}\n  RustApiGuardCheck;\nfinalization\n{$IF not Declared(DelphiRustInitializeTls)}\n  if EmuTlsSlot <> High(DWORD) then\n    FlsFree(EmuTlsSlot);\n{$IFEND}\nend.\n");
        Ok(out)
    }

    fn emit_declarations(&self, out: &mut String) -> Result<(), DelphiError> {
        let mut functions: Vec<(&FunctionId, &Function)> = self.inventory.functions.iter().collect();
        functions.sort_by_key(|(_, f)| &f.name);
        for (_, function) in functions {
            self.emit_function(out, function)?;
        }
        Ok(())
    }

    fn service_type_name(&self, service: &Service) -> Result<String, DelphiError> {
        let ty = self
            .inventory
            .types
            .get(&service.ty)
            .ok_or_else(|| DelphiError::MissingType(service.ty.to_string()))?;
        Ok(format!("T{}", pascal_identifier(&ty.name)))
    }

    fn service_uses_panic_boundary(&self, service: &Service) -> bool {
        service_name(self.inventory, service).is_ok_and(|name| self.config.panic_boundary_services.contains(&name))
    }

    fn panic_boundary_service_for_function(&self, function: &Function) -> Option<&Service> {
        for service in self.inventory.services.values() {
            if !self.service_uses_panic_boundary(service) {
                continue;
            }
            for member_id in service.ctors.iter().chain(service.methods.iter()).chain(std::iter::once(&service.destructor)) {
                let Some(member) = self.inventory.functions.get(member_id) else {
                    continue;
                };
                if service_panic_boundary_name(member) == function.name {
                    return Some(service);
                }
            }
        }
        None
    }

    fn panic_boundary_service_constructor_for_function(&self, function: &Function) -> Option<&Service> {
        self.inventory.services.values().find(|service| {
            self.service_uses_panic_boundary(service)
                && service.ctors.iter().any(|member_id| {
                    self.inventory
                        .functions
                        .get(member_id)
                        .is_some_and(|member| service_panic_boundary_name(member) == function.name)
                })
        })
    }

    fn service_method_name(&self, service: &Service, function: &Function) -> Result<String, DelphiError> {
        let ty = self
            .inventory
            .types
            .get(&service.ty)
            .ok_or_else(|| DelphiError::MissingType(service.ty.to_string()))?;
        Ok(pascal_identifier(&interoptopus_backends::casing::service_method_name(&ty.name, &function.name)))
    }

    fn emit_service_declarations(&self, out: &mut String) -> Result<(), DelphiError> {
        let mut services: Vec<&Service> = self.inventory.services.values().collect();
        services.sort_by_key(|service| service.ty);
        for service in services {
            let class_name = self.service_type_name(service)?;
            writeln!(out, "  {class_name} = class;").unwrap();
            for id in &service.ctors {
                let function = self.inventory.functions.get(id).ok_or_else(|| DelphiError::MissingFunction(id.to_string()))?;
                let result = self.service_ctor_result_name(service, function)?;
                let raw_result = self
                    .inventory
                    .types
                    .get(&function.signature.rval)
                    .ok_or_else(|| DelphiError::MissingType(function.signature.rval.to_string()))?;
                let error = match &raw_result.kind {
                    TypeKind::TypePattern(TypePattern::Result(_, error)) => *error,
                    _ => {
                        return Err(DelphiError::InvalidInventory(format!("service constructor {} must return Result", function.name)));
                    }
                };
                writeln!(out, "  {result} = record\n    Tag: Cardinal;\n    OkValue: {class_name};\n    ErrValue: {};\n  end;", self.type_name(error)?).unwrap();
            }
            writeln!(out, "  {class_name} = class").unwrap();
            if self.service_uses_panic_boundary(service) {
                out.push_str("  private\n    FHandle: Pointer;\n    FCallDepth: Integer;\n    FDestroyPending: Boolean;\n    constructor CreateFromHandle(AHandle: Pointer);\n  protected\n    procedure FreeInstance; override;\n  public\n    property Handle: Pointer read FHandle;\n    procedure Close;\n");
            } else {
                out.push_str(
                    "  private\n    FHandle: Pointer;\n    constructor CreateFromHandle(AHandle: Pointer);\n  public\n    property Handle: Pointer read FHandle;\n",
                );
            }
            for id in &service.ctors {
                let function = self.inventory.functions.get(id).ok_or_else(|| DelphiError::MissingFunction(id.to_string()))?;
                let managed = self.has_managed_type(function)?;
                let args = function
                    .signature
                    .arguments
                    .iter()
                    .map(|arg| if managed { self.public_argument(arg) } else { self.argument(arg) })
                    .collect::<Result<Vec<_>, _>>()?
                    .join("; ");
                let result = self.service_ctor_result_name(service, function)?;
                let method = self.service_method_name(service, function)?;
                writeln!(out, "    class function {method}({args}): {result}; static;").unwrap();
            }
            out.push_str("    procedure Clear;\n");
            writeln!(out, "    destructor Destroy; override;").unwrap();
            for id in &service.methods {
                let function = self.inventory.functions.get(id).ok_or_else(|| DelphiError::MissingFunction(id.to_string()))?;
                let managed = self.has_managed_type(function)?;
                let mut args = function.signature.arguments.iter();
                let _instance = args.next();
                let params = args
                    .map(|arg| if managed { self.public_argument(arg) } else { self.argument(arg) })
                    .collect::<Result<Vec<_>, _>>()?
                    .join("; ");
                let result = if self.has_managed_type(function)? {
                    self.public_type_name(function.signature.rval)?
                } else {
                    self.type_name(function.signature.rval)?
                };
                if result == "Void" {
                    writeln!(out, "    procedure {}({});", self.service_method_name(service, function)?, params).unwrap();
                } else {
                    writeln!(out, "    function {}({params}): {result};", self.service_method_name(service, function)?).unwrap();
                }
            }
            out.push_str("  end;\n\n");
        }
        Ok(())
    }

    fn emit_token_service_declaration(&self, out: &mut String) {
        let Some(service) = &self.config.token_service else {
            return;
        };
        writeln!(out, "  {} = class sealed", service.class_name).unwrap();
        out.push_str("  private\n    FToken: Integer;\n  public\n    constructor Create(Mode: Integer);\n    function Call(Mode: Integer): Integer;\n    procedure Close;\n    destructor Destroy; override;\n  end;\n\n");
    }

    fn emit_token_service_body(&self, out: &mut String) {
        let Some(service) = &self.config.token_service else {
            return;
        };
        writeln!(out, "constructor {}.Create(Mode: Integer);\nvar Token: Integer;\nbegin\n  inherited Create;\n  FToken := 0;\n  Token := {}(Mode);\n  if Token <= 0 then\n    raise EDelphiRustService.CreateFmt('Rust service creation failed with result %d', [Token]);\n  FToken := Token;\nend;\n", service.class_name, pascal_identifier(&service.create_function)).unwrap();
        writeln!(out, "function {}.Call(Mode: Integer): Integer;\nbegin\n  if FToken <= 0 then\n    raise EDelphiRustService.Create('Rust service is closed');\n  Result := {}(FToken, Mode);\nend;\n", service.class_name, pascal_identifier(&service.call_function)).unwrap();
        writeln!(out, "procedure {}.Close;\nvar Token, Status: Integer;\nbegin\n  if FToken <= 0 then Exit;\n  Token := FToken;\n  FToken := 0;\n  Status := {}(Token);\n  if Status <> 0 then\n    raise EDelphiRustService.CreateFmt('Rust service disposal failed with result %d', [Status]);\nend;\n", service.class_name, pascal_identifier(&service.dispose_function)).unwrap();
        writeln!(out, "destructor {}.Destroy;\nbegin\n  try\n    try\n      Close;\n    except\n      on E: EDelphiRustPanic do ;\n    end;\n  finally\n    inherited Destroy;\n  end;\nend;\n", service.class_name).unwrap();
    }

    fn emit_service_bodies(&mut self, out: &mut String) -> Result<(), DelphiError> {
        let mut services: Vec<&Service> = self.inventory.services.values().collect();
        services.sort_by_key(|service| service.ty);
        for service in services {
            let class_name = self.service_type_name(service)?;
            let panic_boundary_service = self.service_uses_panic_boundary(service);
            if panic_boundary_service {
                writeln!(
                    out,
                    "constructor {class_name}.CreateFromHandle(AHandle: Pointer);\nbegin\n  FHandle := AHandle;\n  FCallDepth := 0;\n  FDestroyPending := False;\nend;\n"
                )
                .unwrap();
            } else {
                writeln!(out, "constructor {class_name}.CreateFromHandle(AHandle: Pointer);\nbegin\n  FHandle := AHandle;\nend;\n").unwrap();
            }
            for id in &service.ctors {
                let function = self.inventory.functions.get(id).ok_or_else(|| DelphiError::MissingFunction(id.to_string()))?;
                let mut args = Vec::new();
                for arg in &function.signature.arguments {
                    args.push(pascal_identifier(&arg.name));
                }
                let result = self.service_ctor_result_name(service, function)?;
                let raw_result = self.type_name(function.signature.rval)?;
                let managed = self.has_managed_type(function)?;
                let call_result = if managed {
                    self.public_type_name(function.signature.rval)?
                } else {
                    raw_result.clone()
                };
                let params = function
                    .signature
                    .arguments
                    .iter()
                    .map(|arg| if managed { self.public_argument(arg) } else { self.argument(arg) })
                    .collect::<Result<Vec<_>, _>>()?
                    .join("; ");
                let call_name = if panic_boundary_service {
                    pascal_identifier(&service_panic_boundary_name(function))
                } else if managed {
                    format!("{}_Managed", pascal_identifier(&function.name))
                } else {
                    pascal_identifier(&function.name)
                };
                let method = self.service_method_name(service, function)?;
                writeln!(out, "class function {class_name}.{method}({params}): {result};").unwrap();
                let destroy = if panic_boundary_service {
                    pascal_identifier(&service_panic_boundary_name(
                        self.inventory
                            .functions
                            .get(&service.destructor)
                            .ok_or_else(|| DelphiError::MissingFunction(service.destructor.to_string()))?,
                    ))
                } else {
                    format!("{}_Raw", self.destructor_name(service)?)
                };
                let failed_owner_cleanup = if panic_boundary_service {
                    format!("try\n        {destroy}(RawResult.OkValue);\n      except\n      end;\n      raise;")
                } else {
                    format!("{destroy}(RawResult.OkValue);\n      raise;")
                };
                writeln!(out, "var RawResult: {call_result};\nbegin\n  FillChar(Result, SizeOf(Result), 0);\n  FillChar(RawResult, SizeOf(RawResult), 0);\n  RawResult := {call_name}({});\n  Result.Tag := RawResult.Tag;\n  if RawResult.Tag = 0 then\n  begin\n    try\n      Result.OkValue := {class_name}.CreateFromHandle(RawResult.OkValue);\n    except\n      {failed_owner_cleanup}\n    end;\n  end\n  else if RawResult.Tag = 1 then\n    Result.ErrValue := RawResult.ErrValue;\nend;\n", args.join(", ")).unwrap();
            }
            if panic_boundary_service {
                let destructor = self
                    .inventory
                    .functions
                    .get(&service.destructor)
                    .ok_or_else(|| DelphiError::MissingFunction(service.destructor.to_string()))?;
                let raw_drop = format!("{}_PanicRaw", pascal_identifier(&service_panic_boundary_name(destructor)));
                writeln!(out, "procedure {class_name}.Clear;\nvar Token: Pointer; PanicStatus, PanicWritten: Cardinal; PanicRequired: UInt64; PanicBuffer: array[0..1023] of Byte; PanicText: UTF8String; PanicValueInitialized: Boolean;\nbegin\n  if FHandle = nil then Exit;\n  if FCallDepth <> 0 then raise EDelphiRustService.CreateStatus(5);\n  Token := FHandle;\n  FHandle := nil;\n  Inc(FCallDepth);\n  try\n    PanicValueInitialized := False;\n    FillChar(PanicBuffer, SizeOf(PanicBuffer), 0);\n    PanicWritten := High(Cardinal);\n    PanicRequired := High(UInt64);\n    PanicStatus := {raw_drop}(Token, @PanicBuffer[0], SizeOf(PanicBuffer), @PanicWritten, @PanicRequired);\n    if PanicStatus > 3 then FHandle := Token;").unwrap();
                self.emit_panic_boundary_status_handling(out, "    ", false, true);
                out.push_str("  finally\n    Dec(FCallDepth);\n  end;\nend;\n\n");
                writeln!(out, "procedure {class_name}.Close;\nbegin\n  Clear;\nend;\n").unwrap();
                writeln!(out, "procedure {class_name}.FreeInstance;\nbegin\n  if (FCallDepth <> 0) or (FHandle <> nil) then\n  begin\n    FDestroyPending := True;\n    Exit;\n  end;\n  inherited FreeInstance;\nend;\n\ndestructor {class_name}.Destroy;\nbegin\n  if FCallDepth <> 0 then\n  begin\n    FDestroyPending := True;\n    Exit;\n  end;\n  try\n    Clear;\n  except\n    on E: EDelphiRustPanic do ;\n    on E: Exception do\n      if FHandle <> nil then FDestroyPending := True;\n  end;\n  if FHandle <> nil then Exit;\n  inherited Destroy;\nend;\n").unwrap();
            } else {
                writeln!(out, "procedure {class_name}.Clear;\nbegin\n  if FHandle <> nil then\n  begin\n    {}_Raw(FHandle);\n    FHandle := nil;\n  end;\nend;\n\ndestructor {class_name}.Destroy;\nbegin\n  Clear;\n  inherited Destroy;\nend;\n", self.destructor_name(service)?).unwrap();
            }
            for id in &service.methods {
                let function = self.inventory.functions.get(id).ok_or_else(|| DelphiError::MissingFunction(id.to_string()))?;
                let mut iter = function.signature.arguments.iter();
                let _instance = iter.next();
                let managed = self.has_managed_type(function)?;
                let params = iter
                    .map(|arg| if managed { self.public_argument(arg) } else { self.argument(arg) })
                    .collect::<Result<Vec<_>, _>>()?
                    .join("; ");
                let names = iter_names(function.signature.arguments.iter().skip(1));
                let result = if managed {
                    self.public_type_name(function.signature.rval)?
                } else {
                    self.type_name(function.signature.rval)?
                };
                if result == "Void" {
                    writeln!(out, "procedure {class_name}.{}({params});", self.service_method_name(service, function)?).unwrap();
                } else {
                    writeln!(out, "function {class_name}.{}({params}): {result};", self.service_method_name(service, function)?).unwrap();
                }
                out.push_str("begin\n");
                if result != "Void" {
                    out.push_str("  if FHandle = nil then\n  begin\n");
                    if self.is_result_type(function.signature.rval)? {
                        out.push_str("    FillChar(Result, SizeOf(Result), 0); Result.Tag := 3; Exit;\n");
                    } else {
                        out.push_str("    FillChar(Result, SizeOf(Result), 0); Exit;\n");
                    }
                    out.push_str("  end;\n");
                } else {
                    out.push_str("  if FHandle = nil then Exit;\n");
                }
                if panic_boundary_service {
                    out.push_str("  if FCallDepth <> 0 then raise EDelphiRustService.CreateStatus(5);\n  Inc(FCallDepth);\n  try\n");
                }
                let call_indent = if panic_boundary_service { "    " } else { "  " };
                let mut call_args = vec!["FHandle".to_string()];
                call_args.extend(names);
                if result == "Void" {
                    let call_name = if panic_boundary_service {
                        pascal_identifier(&service_panic_boundary_name(function))
                    } else if managed {
                        format!("{}_Managed", pascal_identifier(&function.name))
                    } else {
                        pascal_identifier(&function.name)
                    };
                    writeln!(out, "{call_indent}{call_name}({});", call_args.join(", ")).unwrap();
                } else {
                    let call_name = if panic_boundary_service {
                        pascal_identifier(&service_panic_boundary_name(function))
                    } else if managed {
                        format!("{}_Managed", pascal_identifier(&function.name))
                    } else {
                        pascal_identifier(&function.name)
                    };
                    writeln!(out, "{call_indent}Result := {call_name}({});", call_args.join(", ")).unwrap();
                }
                if panic_boundary_service {
                    out.push_str("  finally\n    Dec(FCallDepth);\n    if (FCallDepth = 0) and FDestroyPending then\n    begin\n      FDestroyPending := False;\n      Free;\n    end;\n  end;\n");
                }
                out.push_str("end;\n\n");
            }
        }
        Ok(())
    }

    fn destructor_name(&self, service: &Service) -> Result<String, DelphiError> {
        self.inventory
            .functions
            .get(&service.destructor)
            .map(|f| pascal_identifier(&f.name))
            .ok_or_else(|| DelphiError::MissingFunction(service.destructor.to_string()))
    }

    fn service_ctor_result_name(&self, service: &Service, function: &Function) -> Result<String, DelphiError> {
        Ok(format!("{}Result_{}", self.service_type_name(service)?, pascal_identifier(&function.name)))
    }

    fn is_result_type(&self, id: TypeId) -> Result<bool, DelphiError> {
        let ty = self.inventory.types.get(&id).ok_or_else(|| DelphiError::MissingType(id.to_string()))?;
        Ok(matches!(ty.kind, TypeKind::TypePattern(TypePattern::Result(_, _))))
    }

    fn emit_function(&self, out: &mut String, function: &Function) -> Result<(), DelphiError> {
        let name = if function.name == "__api_guard" {
            "RustApiGuard".to_string()
        } else {
            pascal_identifier(&function.name)
        };
        let args = function
            .signature
            .arguments
            .iter()
            .map(|arg| self.argument(arg))
            .collect::<Result<Vec<_>, _>>()?
            .join("; ");
        if self.config.panic_boundary_functions.contains(&function.name) || self.panic_boundary_service_for_function(function).is_some() {
            let suffix_len = panic_boundary_suffix_len(self.inventory, function)
                .ok_or_else(|| DelphiError::InvalidInventory(format!("invalid panic-boundary function {}", function.name)))?;
            let unit_result = suffix_len == 4;
            let result_type = if unit_result {
                None
            } else {
                Some(
                    self.public_type_name(
                        panic_boundary_result_type(self.inventory, function)
                            .ok_or_else(|| DelphiError::InvalidInventory(format!("invalid panic-boundary result type for {}", function.name)))?,
                    )?,
                )
            };
            for target in [Target::X64, Target::X86] {
                let define = if target == Target::X64 { "CPUX64" } else { "CPUX86" };
                writeln!(
                    out,
                    "{{$IFDEF {define}}}\nfunction {name}_PanicRaw({args}): Cardinal; cdecl; external name '{}';\n{{$ENDIF}}",
                    target.external_symbol(&function.name)
                )
                .unwrap();
            }
            let inputs = function.signature.arguments[..function.signature.arguments.len() - suffix_len]
                .iter()
                .map(|argument| Ok(format!("{}: {}", pascal_identifier(&argument.name), self.public_type_name(argument.ty)?)))
                .collect::<Result<Vec<_>, DelphiError>>()?
                .join("; ");
            let parameters = if inputs.is_empty() { String::new() } else { format!("({inputs})") };
            if unit_result {
                writeln!(out, "procedure {name}{parameters}; cdecl;\n").unwrap();
            } else {
                let result_type = result_type.ok_or_else(|| DelphiError::InvalidInventory(format!("invalid panic-boundary result type for {}", function.name)))?;
                writeln!(out, "function {name}{parameters}: {result_type}; cdecl;\n").unwrap();
            }
            return Ok(());
        }
        for target in [Target::X64, Target::X86] {
            let return_type = self.return_type(function.signature.rval, target)?;
            let raw_name = if self.service_for_id(function).is_some() || self.needs_wrapper(function)? && !self.has_managed_type(function)? {
                format!("{name}_Raw")
            } else {
                name.clone()
            };
            let declaration = if return_type == "Void" {
                format!("procedure {}({args}); cdecl;", raw_name)
            } else {
                format!("function {}({args}): {return_type}; cdecl;", raw_name)
            };
            let define = if matches!(target, Target::X64) { "CPUX64" } else { "CPUX86" };
            writeln!(out, "{{$IFDEF {define}}}\n{declaration} external name '{}';\n{{$ENDIF}}", target.external_symbol(&function.name)).unwrap();
        }
        if self.has_managed_type(function)? {
            writeln!(out, "\n{}", self.managed_wrapper_header(function)?).unwrap();
        }
        if self.needs_wrapper(function)? && !self.has_managed_type(function)? {
            writeln!(out, "{}", self.wrapper_header(function)?).unwrap();
        }
        out.push('\n');
        Ok(())
    }

    fn is_record(&self, id: TypeId) -> Result<bool, DelphiError> {
        let ty = self.inventory.types.get(&id).ok_or_else(|| DelphiError::MissingType(id.to_string()))?;
        Ok(match &ty.kind {
            TypeKind::Struct(def) => !matches!(def.repr.layout, Layout::Transparent | Layout::Opaque),
            TypeKind::Enum(def) => def.variants.iter().any(|v| matches!(v.kind, VariantKind::Tuple(_))),
            TypeKind::TypePattern(p) => matches!(
                p,
                TypePattern::Slice(_)
                    | TypePattern::SliceMut(_)
                    | TypePattern::Vec(_)
                    | TypePattern::Utf8String
                    | TypePattern::Option(_)
                    | TypePattern::Result(_, _)
                    | TypePattern::Wire(_)
                    | TypePattern::NamedCallback(_)
            ),
            _ => false,
        })
    }

    fn is_currency(&self, id: TypeId) -> Result<bool, DelphiError> {
        let ty = self.inventory.types.get(&id).ok_or_else(|| DelphiError::MissingType(id.to_string()))?;
        Ok(ty.name == "Currency" && matches!(ty.kind, TypeKind::Primitive(Primitive::I64)))
    }

    fn needs_win32_return_bridge(&self, id: TypeId) -> Result<bool, DelphiError> {
        Ok(self.is_currency(id)? || self.is_record(id)? && self.aggregate_size(id, Target::X86)? == 8)
    }

    fn needs_wrapper(&self, function: &Function) -> Result<bool, DelphiError> {
        if self.service_for_id(function).is_some() {
            return Ok(true);
        }
        if self.needs_win32_return_bridge(function.signature.rval)? {
            return Ok(true);
        }
        for arg in &function.signature.arguments {
            if self.is_record(arg.ty)? && self.aggregate_size(arg.ty, Target::X64)? > 8 {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn service_for_id(&self, function: &Function) -> Option<FunctionId> {
        self.inventory.functions.iter().find_map(|(id, candidate)| {
            if !std::ptr::eq(function, candidate) {
                return None;
            }
            self.inventory
                .services
                .values()
                .any(|service| service.ctors.contains(id) || service.methods.contains(id) || service.destructor == *id)
                .then_some(*id)
        })
    }

    fn wrapper_header(&self, function: &Function) -> Result<String, DelphiError> {
        let name = pascal_identifier(&function.name);
        let args = function
            .signature
            .arguments
            .iter()
            .map(|a| self.public_argument(a))
            .collect::<Result<Vec<_>, _>>()?
            .join("; ");
        let rval = self.public_type_name(function.signature.rval)?;
        Ok(if rval == "Void" {
            format!("procedure {name}({args}); cdecl;")
        } else {
            format!("function {name}({args}): {rval}; cdecl;")
        })
    }

    fn managed_wrapper_header(&self, function: &Function) -> Result<String, DelphiError> {
        let name = format!("{}_Managed", pascal_identifier(&function.name));
        let args = function
            .signature
            .arguments
            .iter()
            .map(|a| self.public_argument(a))
            .collect::<Result<Vec<_>, _>>()?
            .join("; ");
        let rval = self.public_type_name(function.signature.rval)?;
        Ok(if rval == "Void" {
            format!("procedure {name}({args}); cdecl;")
        } else {
            format!("function {name}({args}): {rval}; cdecl;")
        })
    }

    fn emit_wrappers(&self, out: &mut String) -> Result<(), DelphiError> {
        let mut functions: Vec<_> = self.inventory.functions.values().collect();
        functions.sort_by_key(|f| &f.name);
        for f in functions {
            if self.config.panic_boundary_functions.contains(&f.name) || self.panic_boundary_service_for_function(f).is_some() {
                self.emit_panic_boundary_wrapper(out, f)?;
                continue;
            }
            let managed = self.has_managed_type(f)?;
            if managed {
                self.emit_managed_wrapper(out, f)?;
                continue;
            }
            if !self.needs_wrapper(f)? {
                continue;
            }
            writeln!(out, "\n{}", self.wrapper_header(f)?).unwrap();
            let bridge = self.needs_win32_return_bridge(f.signature.rval)?;
            let has_copies = f
                .signature
                .arguments
                .iter()
                .try_fold(false, |found, a| Ok::<bool, DelphiError>(found || self.is_record(a.ty)? && self.aggregate_size(a.ty, Target::X64)? > 8))?;
            if has_copies {
                out.push_str("var\n");
            }
            if bridge {
                let raw_type = self.return_type(f.signature.rval, Target::X86)?;
                writeln!(out, "{{$IFDEF CPUX86}}\n{}  RawResult: {raw_type};\n{{$ENDIF}}", if has_copies { "" } else { "var\n" }).unwrap();
            }
            let mut args = Vec::new();
            let mut copies = Vec::new();
            for (i, a) in f.signature.arguments.iter().enumerate() {
                let name = pascal_identifier(&a.name);
                if self.is_record(a.ty)? && self.aggregate_size(a.ty, Target::X64)? > 8 {
                    let local = format!("RustCopy{i}");
                    writeln!(out, "  {local}: {};", self.type_name(a.ty)?).unwrap();
                    copies.push(format!("  Move({name}, {local}, SizeOf({local}));\n"));
                    args.push(local);
                } else {
                    args.push(name);
                }
            }
            // A local is kept on both targets to keep the call expression identical.
            out.push_str("begin\n");
            for copy in copies {
                out.push_str(&copy);
            }
            let call = format!("{}_Raw({})", pascal_identifier(&f.name), args.join(", "));
            if bridge {
                writeln!(out, "{{$IFDEF CPUX86}}\n  RawResult := {call};\n  Move(RawResult, Result, SizeOf(Result));\n{{$ENDIF}}\n{{$IFDEF CPUX64}}\n  Result := {call};\n{{$ENDIF}}").unwrap();
            } else if self.type_name(f.signature.rval)? == "Void" {
                writeln!(out, "  {call};").unwrap();
            } else {
                writeln!(out, "  Result := {call};").unwrap();
            }
            out.push_str("end;\n");
        }
        Ok(())
    }

    fn emit_panic_boundary_wrapper(&self, out: &mut String, function: &Function) -> Result<(), DelphiError> {
        let generated_start = out.len();
        if panic_boundary_suffix_len(self.inventory, function) == Some(4) {
            if self.emit_panic_boundary_uses_managed_wrapper(function)? {
                let logical_inputs = &function.signature.arguments[..function.signature.arguments.len() - 4];
                self.emit_panic_managed_wrapper(out, function, None)?;
                qualify_shadowed_panic_symbols(out, generated_start, logical_inputs);
                return Ok(());
            }
            let logical_inputs = &function.signature.arguments[..function.signature.arguments.len() - 4];
            self.emit_panic_boundary_unit_wrapper(out, function)?;
            qualify_shadowed_panic_symbols(out, generated_start, logical_inputs);
            return Ok(());
        }
        let result_type = panic_boundary_result_type(self.inventory, function)
            .ok_or_else(|| DelphiError::InvalidInventory(format!("invalid panic-boundary result type for {}", function.name)))?;
        if self.emit_panic_boundary_uses_managed_wrapper(function)? {
            let logical_inputs = &function.signature.arguments[..function.signature.arguments.len() - 5];
            self.emit_panic_managed_wrapper(out, function, Some(result_type))?;
            qualify_shadowed_panic_symbols(out, generated_start, logical_inputs);
            return Ok(());
        }
        let name = pascal_identifier(&function.name);
        let logical_inputs = &function.signature.arguments[..function.signature.arguments.len() - 5];
        let result_is_fn_pointer = matches!(self.inventory.types.get(&result_type).map(|ty| &ty.kind), Some(TypeKind::FnPointer(_)));
        let result_type = self.public_type_name(result_type)?;
        let result_type = panic_boundary_system_type(&result_type, logical_inputs);
        let inputs = logical_inputs
            .iter()
            .map(|argument| Ok((pascal_identifier(&argument.name), format!("{}: {}", pascal_identifier(&argument.name), self.public_type_name(argument.ty)?))))
            .collect::<Result<Vec<_>, DelphiError>>()?;
        let parameters = if inputs.is_empty() {
            String::new()
        } else {
            format!("({})", inputs.iter().map(|(_, parameter)| parameter.as_str()).collect::<Vec<_>>().join("; "))
        };
        let raw_inputs = inputs.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>().join(", ");
        let result_address = if result_is_fn_pointer { "@@PanicValue" } else { "@PanicValue" };
        let raw_call = if raw_inputs.is_empty() {
            format!("{name}_PanicRaw({result_address}, @PanicBuffer[0], SizeOf(PanicBuffer), @PanicWritten, @PanicRequired)")
        } else {
            format!("{name}_PanicRaw({raw_inputs}, {result_address}, @PanicBuffer[0], SizeOf(PanicBuffer), @PanicWritten, @PanicRequired)")
        };
        let byte_type = panic_boundary_system_type("Byte", logical_inputs);
        let cardinal_type = panic_boundary_system_type("Cardinal", logical_inputs);
        let uint64_type = panic_boundary_system_type("UInt64", logical_inputs);
        let utf8string_type = panic_boundary_system_type("UTF8String", logical_inputs);
        writeln!(out, "function {name}{parameters}: {result_type};\nvar\n  PanicValue: {result_type};\n  PanicBuffer: array[0..1023] of {byte_type};\n  PanicWritten: {cardinal_type};\n  PanicRequired: {uint64_type};\n  PanicStatus: {cardinal_type};\n  PanicText: {utf8string_type};\nbegin\n  FillChar(PanicBuffer, SizeOf(PanicBuffer), 0);\n  PanicWritten := High({cardinal_type});\n  PanicRequired := High({uint64_type});\n  PanicStatus := {raw_call};\n  if (PanicWritten > SizeOf(PanicBuffer)) or (PanicRequired < PanicWritten) then\n    raise EDelphiRustPanicProtocol.Create('Malformed Rust panic diagnostic lengths');\n  if PanicStatus = 0 then\n  begin\n    if (PanicWritten <> 0) or (PanicRequired <> 0) then\n      raise EDelphiRustPanicProtocol.Create('Normal Rust call returned stale panic diagnostic');\n    Result := PanicValue;\n    Exit;\n  end;\n  if PanicStatus = 1 then\n  begin\n    if PanicWritten <> PanicRequired then raise EDelphiRustPanicProtocol.Create('Malformed Rust panic diagnostic status');\n  end\n  else if PanicStatus = 2 then\n  begin\n    if PanicWritten >= PanicRequired then raise EDelphiRustPanicProtocol.Create('Malformed Rust truncated diagnostic status');\n  end\n  else if PanicStatus = 3 then\n  begin\n    if PanicWritten <> PanicRequired then raise EDelphiRustPanicProtocol.Create('Malformed Rust opaque diagnostic status');\n  end\n  else raise EDelphiRustPanicProtocol.CreateFmt('Invalid Rust panic diagnostic status %d', [PanicStatus]);\n  SetString(PanicText, PAnsiChar(@PanicBuffer[0]), Integer(PanicWritten));\n  raise EDelphiRustPanic.CreateDiagnostic(PanicStatus, PanicWritten, PanicRequired, UnicodeString(PanicText));\nend;\n").unwrap();
        qualify_shadowed_panic_symbols(out, generated_start, logical_inputs);
        Ok(())
    }

    fn emit_panic_boundary_unit_wrapper(&self, out: &mut String, function: &Function) -> Result<(), DelphiError> {
        let name = pascal_identifier(&function.name);
        let logical_inputs = &function.signature.arguments[..function.signature.arguments.len() - 4];
        let inputs = logical_inputs
            .iter()
            .map(|argument| Ok((pascal_identifier(&argument.name), format!("{}: {}", pascal_identifier(&argument.name), self.public_type_name(argument.ty)?))))
            .collect::<Result<Vec<_>, DelphiError>>()?;
        let parameters = if inputs.is_empty() {
            String::new()
        } else {
            format!("({})", inputs.iter().map(|(_, parameter)| parameter.as_str()).collect::<Vec<_>>().join("; "))
        };
        let raw_inputs = inputs.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>().join(", ");
        let raw_call = if raw_inputs.is_empty() {
            format!("{name}_PanicRaw(@PanicBuffer[0], SizeOf(PanicBuffer), @PanicWritten, @PanicRequired)")
        } else {
            format!("{name}_PanicRaw({raw_inputs}, @PanicBuffer[0], SizeOf(PanicBuffer), @PanicWritten, @PanicRequired)")
        };
        let byte_type = panic_boundary_system_type("Byte", logical_inputs);
        let cardinal_type = panic_boundary_system_type("Cardinal", logical_inputs);
        let uint64_type = panic_boundary_system_type("UInt64", logical_inputs);
        let utf8string_type = panic_boundary_system_type("UTF8String", logical_inputs);
        writeln!(out, "procedure {name}{parameters};\nvar\n  PanicBuffer: array[0..1023] of {byte_type};\n  PanicWritten: {cardinal_type};\n  PanicRequired: {uint64_type};\n  PanicStatus: {cardinal_type};\n  PanicText: {utf8string_type};\nbegin\n  FillChar(PanicBuffer, SizeOf(PanicBuffer), 0);\n  PanicWritten := High({cardinal_type});\n  PanicRequired := High({uint64_type});\n  PanicStatus := {raw_call};\n  if (PanicWritten > SizeOf(PanicBuffer)) or (PanicRequired < PanicWritten) then\n    raise EDelphiRustPanicProtocol.Create('Malformed Rust panic diagnostic lengths');\n  if PanicStatus = 0 then\n  begin\n    if (PanicWritten <> 0) or (PanicRequired <> 0) then\n      raise EDelphiRustPanicProtocol.Create('Normal Rust call returned stale panic diagnostic');\n    Exit;\n  end;\n  if PanicStatus = 1 then\n  begin\n    if PanicWritten <> PanicRequired then raise EDelphiRustPanicProtocol.Create('Malformed Rust panic diagnostic status');\n  end\n  else if PanicStatus = 2 then\n  begin\n    if PanicWritten >= PanicRequired then raise EDelphiRustPanicProtocol.Create('Malformed Rust truncated diagnostic status');\n  end\n  else if PanicStatus = 3 then\n  begin\n    if PanicWritten <> PanicRequired then raise EDelphiRustPanicProtocol.Create('Malformed Rust opaque diagnostic status');\n  end\n  else raise EDelphiRustPanicProtocol.CreateFmt('Invalid Rust panic diagnostic status %d', [PanicStatus]);\n  SetString(PanicText, PAnsiChar(@PanicBuffer[0]), Integer(PanicWritten));\n  raise EDelphiRustPanic.CreateDiagnostic(PanicStatus, PanicWritten, PanicRequired, UnicodeString(PanicText));\nend;\n").unwrap();
        Ok(())
    }

    fn public_argument(&self, argument: &Argument) -> Result<String, DelphiError> {
        Ok(format!("{}: {}", pascal_identifier(&argument.name), self.public_type_name(argument.ty)?))
    }

    fn public_type_name(&self, id: TypeId) -> Result<String, DelphiError> {
        let ty = self.inventory.types.get(&id).ok_or_else(|| DelphiError::MissingType(id.to_string()))?;
        match &ty.kind {
            TypeKind::TypePattern(TypePattern::CStrPointer | TypePattern::Utf8String) => Ok("UnicodeString".to_string()),
            TypeKind::TypePattern(TypePattern::Vec(element) | TypePattern::Slice(element) | TypePattern::SliceMut(element)) => {
                Ok(format!("TArray<{}>", self.public_type_name(*element)?))
            }
            TypeKind::TypePattern(TypePattern::Wire(element)) => self.wire_value_type(*element),
            TypeKind::TypePattern(TypePattern::NamedCallback(_)) => Ok(format!("{}Method", pascal_identifier(&ty.name))),
            TypeKind::TypePattern(TypePattern::Result(ok, _error)) if self.is_managed_type(*ok)? => self.managed_result_type_name(id),
            _ => self.type_name(id),
        }
    }

    fn wire_public_type_name(&self, id: TypeId) -> Result<String, DelphiError> {
        let ty = self.inventory.types.get(&id).ok_or_else(|| DelphiError::MissingType(id.to_string()))?;
        match &ty.kind {
            TypeKind::Struct(def) if !matches!(def.repr.layout, Layout::Transparent | Layout::Opaque) => Ok(format!("TWire_{}", pascal_identifier(&ty.name))),
            TypeKind::WireOnly(interoptopus::lang::types::WireOnly::String) => Ok("UnicodeString".into()),
            TypeKind::WireOnly(interoptopus::lang::types::WireOnly::Vec(element)) => Ok(format!("TArray<{}>", self.wire_public_type_name(*element)?)),
            TypeKind::WireOnly(interoptopus::lang::types::WireOnly::Map(key, value)) => {
                Ok(format!("TDictionary<{}, {}>", self.wire_public_type_name(*key)?, self.wire_public_type_name(*value)?))
            }
            TypeKind::WireOnly(interoptopus::lang::types::WireOnly::Option(value)) => self.option_type_name(*value),
            _ => self.public_type_name(id),
        }
    }

    fn emit_wire_public_definition(&mut self, id: TypeId) -> Result<(), DelphiError> {
        let kind = self.inventory.types.get(&id).ok_or_else(|| DelphiError::MissingType(id.to_string()))?.kind.clone();
        match &kind {
            TypeKind::WireOnly(interoptopus::lang::types::WireOnly::Vec(element)) | TypeKind::WireOnly(interoptopus::lang::types::WireOnly::Option(element)) => {
                self.emit_wire_public_definition(*element)?;
                return Ok(());
            }
            TypeKind::WireOnly(interoptopus::lang::types::WireOnly::Map(key, value)) => {
                self.emit_wire_public_definition(*key)?;
                self.emit_wire_public_definition(*value)?;
                return Ok(());
            }
            TypeKind::Struct(_) => {}
            _ => return Ok(()),
        }
        let TypeKind::Struct(def) = kind else { unreachable!() };
        if matches!(def.repr.layout, Layout::Transparent | Layout::Opaque) {
            return Ok(());
        }
        for field in &def.fields {
            self.emit_wire_public_definition(field.ty)?;
        }
        let ty = self.inventory.types.get(&id).ok_or_else(|| DelphiError::MissingType(id.to_string()))?;
        let name = format!("TWire_{}", pascal_identifier(&ty.name));
        if self.definitions.iter().any(|definition| definition.contains(&format!("  {name} = record"))) {
            return Ok(());
        }
        let mut declaration = format!("  {name} = record\n");
        for field in &def.fields {
            writeln!(declaration, "    {}: {};", pascal_identifier(&field.name), self.wire_public_type_name(field.ty)?).unwrap();
        }
        let operators = self.wire_key_operators_required(id);
        if self.wire_record_is_map_key(id) && !record_operators_supported(self.inventory, id, &mut HashSet::new()) {
            return Err(DelphiError::UnsupportedType(format!("wire map key {}", ty.name)));
        }
        if operators {
            declaration.push_str("    class operator Equal(const Left, Right: ");
            declaration.push_str(&name);
            declaration.push_str("): Boolean;\n    function GetHashCode: Integer;\n");
        }
        declaration.push_str("  end;\n");
        self.definitions.push(declaration);
        if operators {
            let equality = self.operator_equality("Left", "Right", id)?;
            let mut hash = String::new();
            self.append_operator_hash(&mut hash, "Self", id)?;
            writeln!(self.bodies, "class operator {name}.Equal(const Left, Right: {name}): Boolean;\nbegin\n  Result := {equality};\nend;\nfunction {name}.GetHashCode: Integer;\nbegin\n  Result := 17;\n{hash}end;\n\n").unwrap();
        }
        Ok(())
    }

    fn wire_record_is_map_key(&self, id: TypeId) -> bool {
        self.inventory
            .types
            .values()
            .any(|ty| matches!(&ty.kind, TypeKind::WireOnly(interoptopus::lang::types::WireOnly::Map(key, _)) if *key == id))
    }

    fn wire_key_operators_required(&self, id: TypeId) -> bool {
        fn contains(inventory: &RustInventory, root: TypeId, target: TypeId, active: &mut HashSet<TypeId>) -> bool {
            if root == target {
                return true;
            }
            if !active.insert(root) {
                return false;
            }
            let found = match inventory.types.get(&root).map(|ty| &ty.kind) {
                Some(TypeKind::Struct(def)) => def.fields.iter().any(|field| contains(inventory, field.ty, target, active)),
                _ => false,
            };
            active.remove(&root);
            found
        }
        self.inventory.types.values().any(|ty| match &ty.kind {
            TypeKind::WireOnly(interoptopus::lang::types::WireOnly::Map(key, _)) => contains(self.inventory, *key, id, &mut HashSet::new()),
            _ => false,
        })
    }

    fn operator_equality(&self, left: &str, right: &str, id: TypeId) -> Result<String, DelphiError> {
        let ty = self.inventory.types.get(&id).ok_or_else(|| DelphiError::MissingType(id.to_string()))?;
        if let TypeKind::Struct(def) = &ty.kind
            && !matches!(def.repr.layout, Layout::Transparent | Layout::Opaque)
        {
            if def.fields.is_empty() {
                return Ok("True".into());
            }
            let fields = def
                .fields
                .iter()
                .map(|field| {
                    let name = pascal_identifier(&field.name);
                    self.operator_equality(&format!("{left}.{name}"), &format!("{right}.{name}"), field.ty)
                })
                .collect::<Result<Vec<_>, _>>()?;
            return Ok(fields.into_iter().map(|field| format!("({field})")).collect::<Vec<_>>().join(" and "));
        }
        Ok(format!("({left} = {right})"))
    }

    fn append_operator_hash(&self, out: &mut String, value: &str, id: TypeId) -> Result<(), DelphiError> {
        let ty = self.inventory.types.get(&id).ok_or_else(|| DelphiError::MissingType(id.to_string()))?;
        if let TypeKind::Struct(def) = &ty.kind
            && !matches!(def.repr.layout, Layout::Transparent | Layout::Opaque)
        {
            for field in &def.fields {
                let name = pascal_identifier(&field.name);
                self.append_operator_hash(out, &format!("{value}.{name}"), field.ty)?;
            }
            return Ok(());
        }
        writeln!(out, "  Result := Result * 31 + RustHashRecord({value}, SizeOf({value}));").unwrap();
        Ok(())
    }

    fn wire_value_type(&self, id: TypeId) -> Result<String, DelphiError> {
        let ty = self.inventory.types.get(&id).ok_or_else(|| DelphiError::MissingType(id.to_string()))?;
        match &ty.kind {
            TypeKind::WireOnly(interoptopus::lang::types::WireOnly::String) => Ok("UnicodeString".into()),
            TypeKind::WireOnly(interoptopus::lang::types::WireOnly::Vec(element)) => Ok(format!("TArray<{}>", self.wire_public_type_name(*element)?)),
            TypeKind::WireOnly(interoptopus::lang::types::WireOnly::Map(key, value)) => {
                Ok(format!("TDictionary<{}, {}>", self.wire_public_type_name(*key)?, self.wire_public_type_name(*value)?))
            }
            TypeKind::WireOnly(interoptopus::lang::types::WireOnly::Option(value)) => self.option_type_name(*value),
            _ => self.wire_public_type_name(id),
        }
    }

    fn option_type_name(&self, value: TypeId) -> Result<String, DelphiError> {
        let ty = self.inventory.types.get(&value).ok_or_else(|| DelphiError::MissingType(value.to_string()))?;
        Ok(format!("Option_{}", pascal_identifier(&ty.name).trim_start_matches('&')))
    }

    fn has_managed_type(&self, function: &Function) -> Result<bool, DelphiError> {
        if self.is_managed_type(function.signature.rval)? {
            return Ok(true);
        }
        function
            .signature
            .arguments
            .iter()
            .try_fold(false, |found, arg| Ok(found || self.is_managed_type(arg.ty)?))
    }

    fn is_managed_type(&self, id: TypeId) -> Result<bool, DelphiError> {
        let ty = self.inventory.types.get(&id).ok_or_else(|| DelphiError::MissingType(id.to_string()))?;
        Ok(match &ty.kind {
            TypeKind::TypePattern(
                TypePattern::CStrPointer
                | TypePattern::Utf8String
                | TypePattern::Vec(_)
                | TypePattern::Slice(_)
                | TypePattern::SliceMut(_)
                | TypePattern::Wire(_)
                | TypePattern::NamedCallback(_),
            ) => true,
            TypeKind::TypePattern(TypePattern::Result(ok, _)) => self.is_managed_type(*ok)?,
            _ => false,
        })
    }

    fn managed_result_type_name(&self, id: TypeId) -> Result<String, DelphiError> {
        Ok(format!("TManaged_{}", self.type_name(id)?))
    }

    fn emit_managed_result_definition(&mut self, id: TypeId) -> Result<(), DelphiError> {
        let ty = self.inventory.types.get(&id).ok_or_else(|| DelphiError::MissingType(id.to_string()))?;
        let TypeKind::TypePattern(TypePattern::Result(ok, error)) = &ty.kind else {
            return Ok(());
        };
        if !self.is_managed_type(*ok)? {
            return Ok(());
        }
        let name = self.managed_result_type_name(id)?;
        if self.definitions.iter().any(|definition| definition.contains(&format!("  {name} = record"))) {
            return Ok(());
        }
        self.definitions.push(format!(
            "  {name} = record\n    Tag: Cardinal;\n    OkValue: {};\n    ErrValue: {};\n  end;\n",
            self.public_type_name(*ok)?,
            self.type_name(*error)?
        ));
        Ok(())
    }

    fn emit_callback_helpers(&self, out: &mut String) -> Result<(), DelphiError> {
        let mut callbacks: Vec<(String, TypeId, interoptopus::lang::function::Signature)> = Vec::new();
        for (id, ty) in &self.inventory.types {
            if let TypeKind::TypePattern(TypePattern::NamedCallback(signature)) = &ty.kind {
                callbacks.push((pattern_identifier(&ty.name, &TypePattern::NamedCallback(signature.clone())), *id, signature.clone()));
            }
        }
        if callbacks.is_empty() {
            return Ok(());
        }
        out.push_str("type\n  TInteroptopusCallbackErrorState = record\n    ExceptionObject: TObject;\n  end;\n  PInteroptopusCallbackErrorState = ^TInteroptopusCallbackErrorState;\n\n");
        for (identifier, _id, signature) in callbacks {
            let managed_argument = signature
                .arguments
                .iter()
                .try_fold(false, |found, argument| Ok::<bool, DelphiError>(found || self.is_managed_type(argument.ty)?))?;
            if managed_argument || self.is_managed_type(signature.rval)? {
                return Err(DelphiError::UnsupportedType(format!("NamedCallback {identifier} with managed payload")));
            }
            let context = format!("T{identifier}Context");
            writeln!(out, "type\n  P{identifier}Context = ^{context};\n  {context} = record\n    Callback: {identifier}Method;\n    Data: Pointer;\n    Pending: PInteroptopusCallbackErrorState;\n    &Destructor: {identifier}Destructor;\n  end;\n",).unwrap();
            let params = signature.arguments.iter().map(|arg| self.argument(arg)).collect::<Result<Vec<_>, _>>()?.join("; ");
            let names = iter_names(signature.arguments.iter());
            let natural_result = self.type_name(signature.rval)?;
            let bridge = self.needs_win32_return_bridge(signature.rval)?;
            let mut call = format!("P{identifier}Context(RustContext)^.Callback(");
            call.push_str(&names.join(", "));
            if !names.is_empty() {
                call.push_str(", ");
            }
            call.push('P');
            call.push_str(&identifier);
            call.push_str("Context(RustContext)^.Data);");
            for (target, define) in [(Target::X64, "CPUX64"), (Target::X86, "CPUX86")] {
                let result = self.return_type(signature.rval, target)?;
                writeln!(out, "{{$IFDEF {define}}}").unwrap();
                if result == "Void" {
                    writeln!(out, "procedure {identifier}Trampoline({params}; RustContext: Pointer); cdecl;").unwrap();
                } else {
                    writeln!(out, "function {identifier}Trampoline({params}; RustContext: Pointer): {result}; cdecl;").unwrap();
                }
                if target == Target::X86 && bridge {
                    writeln!(out, "var\n  CallbackResult: {natural_result};").unwrap();
                }
                out.push_str("begin\n  if RustContext = nil then Exit;\n  if P");
                out.push_str(&identifier);
                out.push_str("Context(RustContext)^.Pending <> nil then\n  if P");
                out.push_str(&identifier);
                out.push_str("Context(RustContext)^.Pending^.ExceptionObject <> nil then\n  begin\n");
                if result != "Void" {
                    out.push_str("    FillChar(Result, SizeOf(Result), 0);\n");
                }
                out.push_str("    Exit;\n  end;\n  try\n");
                if result == "Void" {
                    writeln!(out, "    {call}").unwrap();
                } else if target == Target::X86 && bridge {
                    writeln!(out, "    CallbackResult := {call}\n    Move(CallbackResult, Result, SizeOf(Result));").unwrap();
                } else {
                    writeln!(out, "    Result := {call}").unwrap();
                }
                out.push_str("  except\n    if (P");
                out.push_str(&identifier);
                out.push_str("Context(RustContext)^.Pending <> nil) and (P");
                out.push_str(&identifier);
                out.push_str("Context(RustContext)^.Pending^.ExceptionObject = nil) then\n      P");
                out.push_str(&identifier);
                out.push_str("Context(RustContext)^.Pending^.ExceptionObject := AcquireExceptionObject;\n");
                if result != "Void" {
                    out.push_str("    FillChar(Result, SizeOf(Result), 0);\n");
                }
                out.push_str("  end;\nend;\n{$ENDIF}\n\n");
            }
        }
        Ok(())
    }

    fn builtin_symbol(&self, prefix: &str) -> Option<String> {
        self.inventory
            .functions
            .values()
            .filter(|function| function.name.starts_with(prefix))
            .map(|function| function.name.clone())
            .min()
    }

    fn builtin_symbol_for(&self, prefix: &str, element: Option<TypeId>) -> Option<String> {
        self.inventory
            .functions
            .values()
            .find(|function| {
                if !function.name.starts_with(prefix) {
                    return false;
                }
                let Some(element) = element else {
                    return true;
                };
                let is_vec_type = |id: TypeId| {
                    let Some(ty) = self.inventory.types.get(&id) else {
                        return false;
                    };
                    match ty.kind {
                        TypeKind::TypePattern(TypePattern::Vec(item)) => item == element,
                        TypeKind::ReadPointer(inner) | TypeKind::ReadWritePointer(inner) => self
                            .inventory
                            .types
                            .get(&inner)
                            .is_some_and(|carrier| matches!(carrier.kind, TypeKind::TypePattern(TypePattern::Vec(item)) if item == element)),
                        _ => false,
                    }
                };
                function.signature.arguments.iter().any(|argument| is_vec_type(argument.ty)) || is_vec_type(function.signature.rval)
            })
            .map(|function| function.name.clone())
    }

    fn emit_managed_wrapper(&self, out: &mut String, function: &Function) -> Result<(), DelphiError> {
        self.emit_managed_wrapper_impl(out, function, &function.signature.arguments, Some(function.signature.rval), false)
    }

    fn emit_panic_boundary_uses_managed_wrapper(&self, function: &Function) -> Result<bool, DelphiError> {
        if self.panic_boundary_service_for_function(function).is_some() {
            return Ok(true);
        }
        let suffix_len = panic_boundary_suffix_len(self.inventory, function)
            .ok_or_else(|| DelphiError::InvalidInventory(format!("invalid panic-boundary signature for {}", function.name)))?;
        if suffix_len == 4 {
            let inputs = &function.signature.arguments[..function.signature.arguments.len() - 4];
            return inputs.iter().try_fold(false, |found, argument| {
                Ok(found || self.is_managed_type(argument.ty)? || self.is_record(argument.ty)? && self.aggregate_size(argument.ty, Target::X64)? > 8)
            });
        }
        let result = panic_boundary_result_type(self.inventory, function)
            .ok_or_else(|| DelphiError::InvalidInventory(format!("invalid panic-boundary result type for {}", function.name)))?;
        let inputs = &function.signature.arguments[..function.signature.arguments.len() - 5];
        let managed_or_copy_input = inputs.iter().try_fold(false, |found, argument| {
            Ok(found || self.is_managed_type(argument.ty)? || self.is_record(argument.ty)? && self.aggregate_size(argument.ty, Target::X64)? > 8)
        })?;
        Ok(managed_or_copy_input || self.is_managed_type(result)?)
    }

    fn emit_panic_managed_wrapper(&self, out: &mut String, function: &Function, result_type: Option<TypeId>) -> Result<(), DelphiError> {
        let suffix_len = if result_type.is_some() { 5 } else { 4 };
        let logical_inputs = &function.signature.arguments[..function.signature.arguments.len() - suffix_len];
        self.emit_managed_wrapper_impl(out, function, logical_inputs, result_type, true)
    }

    fn emit_panic_boundary_status_handling(&self, out: &mut String, indent: &str, callback_pending: bool, service_boundary: bool) {
        writeln!(out, "{indent}if PanicStatus = 0 then PanicValueInitialized := True;").unwrap();
        if callback_pending {
            writeln!(out, "{indent}if CallbackPending.ExceptionObject = nil then begin").unwrap();
        }
        let check_indent = if callback_pending { format!("{indent}  ") } else { indent.to_string() };
        writeln!(out, "{check_indent}if (PanicWritten > SizeOf(PanicBuffer)) or (PanicRequired < PanicWritten) then raise EDelphiRustPanicProtocol.Create('Malformed Rust panic diagnostic lengths');").unwrap();
        writeln!(out, "{check_indent}if PanicStatus = 0 then begin").unwrap();
        writeln!(out, "{check_indent}  if (PanicWritten <> 0) or (PanicRequired <> 0) then raise EDelphiRustPanicProtocol.Create('Normal Rust call returned stale panic diagnostic');").unwrap();
        writeln!(out, "{check_indent}end else if PanicStatus = 1 then begin").unwrap();
        writeln!(out, "{check_indent}  if PanicWritten <> PanicRequired then raise EDelphiRustPanicProtocol.Create('Malformed Rust panic diagnostic status');").unwrap();
        writeln!(out, "{check_indent}end else if PanicStatus = 2 then begin").unwrap();
        writeln!(out, "{check_indent}  if PanicWritten >= PanicRequired then raise EDelphiRustPanicProtocol.Create('Malformed Rust truncated diagnostic status');")
            .unwrap();
        writeln!(out, "{check_indent}end else if PanicStatus = 3 then begin").unwrap();
        writeln!(out, "{check_indent}  if PanicWritten <> PanicRequired then raise EDelphiRustPanicProtocol.Create('Malformed Rust opaque diagnostic status');").unwrap();
        if service_boundary {
            writeln!(out, "{check_indent}end else if (PanicStatus >= 5) and (PanicStatus <= 8) then begin").unwrap();
            writeln!(
                out,
                "{check_indent}  if (PanicWritten <> 0) or (PanicRequired <> 0) then raise EDelphiRustPanicProtocol.Create('Malformed Rust service status diagnostic');"
            )
            .unwrap();
            writeln!(out, "{check_indent}  raise EDelphiRustService.CreateStatus(PanicStatus);").unwrap();
        }
        writeln!(out, "{check_indent}end else raise EDelphiRustPanicProtocol.CreateFmt('Invalid Rust panic diagnostic status %d', [PanicStatus]);").unwrap();
        writeln!(out, "{check_indent}if PanicStatus <> 0 then begin").unwrap();
        writeln!(out, "{check_indent}  SetString(PanicText, PAnsiChar(@PanicBuffer[0]), Integer(PanicWritten));").unwrap();
        writeln!(out, "{check_indent}  raise EDelphiRustPanic.CreateDiagnostic(PanicStatus, PanicWritten, PanicRequired, UnicodeString(PanicText));").unwrap();
        writeln!(out, "{check_indent}end;").unwrap();
        if callback_pending {
            writeln!(out, "{indent}end;").unwrap();
        }
    }

    fn emit_managed_wrapper_impl(
        &self,
        out: &mut String,
        function: &Function,
        logical_inputs: &[Argument],
        logical_result: Option<TypeId>,
        panic_boundary: bool,
    ) -> Result<(), DelphiError> {
        let name = if panic_boundary {
            pascal_identifier(&function.name)
        } else {
            format!("{}_Managed", pascal_identifier(&function.name))
        };
        let args = logical_inputs.iter().map(|arg| self.public_argument(arg)).collect::<Result<Vec<_>, _>>()?.join("; ");
        let public_result = logical_result
            .map(|result| self.public_type_name(result))
            .transpose()?
            .unwrap_or_else(|| "Void".to_string());
        if public_result == "Void" {
            writeln!(out, "\nprocedure {name}({args}); cdecl;").unwrap();
        } else {
            writeln!(out, "\nfunction {name}({args}): {public_result}; cdecl;").unwrap();
        }
        out.push_str("var\n");
        let mut call_args = Vec::new();
        let mut setup = Vec::new();
        let mut input_cleanup = Vec::new();
        let mut owned_flags = Vec::new();
        let mut copies = Vec::new();
        let mut callback_cleanup = Vec::new();
        let mut callback_pending = false;
        let mut result_cleanup = Vec::new();
        for (index, arg) in logical_inputs.iter().enumerate() {
            let arg_name = pascal_identifier(&arg.name);
            let ty = self.inventory.types.get(&arg.ty).ok_or_else(|| DelphiError::MissingType(arg.ty.to_string()))?;
            match &ty.kind {
                TypeKind::TypePattern(TypePattern::CStrPointer) => {
                    writeln!(out, "  {arg_name}Utf8: UTF8String;").unwrap();
                    setup.push(format!("{arg_name}Utf8 := UTF8String({arg_name});"));
                    call_args.push(format!("PAnsiChar({arg_name}Utf8)"));
                }
                TypeKind::TypePattern(TypePattern::Utf8String) => {
                    let raw = self.type_name(arg.ty)?;
                    writeln!(out, "  {arg_name}Raw: {raw};").unwrap();
                    writeln!(out, "  {arg_name}Utf8: UTF8String;").unwrap();
                    writeln!(out, "  {arg_name}Owned: Boolean;").unwrap();
                    owned_flags.push(arg_name.clone());
                    setup.push(format!("{arg_name}Utf8 := UTF8String({arg_name});"));
                    setup.push(format!("FillChar({arg_name}Raw, SizeOf({arg_name}Raw), 0);"));
                    let create = self
                        .builtin_symbol("interoptopus_string_create")
                        .ok_or_else(|| DelphiError::InvalidInventory("missing interoptopus_string_create builtin".into()))?;
                    let destroy = self
                        .builtin_symbol("interoptopus_string_destroy")
                        .ok_or_else(|| DelphiError::InvalidInventory("missing interoptopus_string_destroy builtin".into()))?;
                    setup.push(format!("if {create}(PAnsiChar({arg_name}Utf8), Length({arg_name}Utf8), @{arg_name}Raw) <> 0 then raise EOutOfMemory.Create('Rust string allocation failed'); {arg_name}Owned := True;"));
                    input_cleanup.push(format!("if {arg_name}Owned then {destroy}({arg_name}Raw);"));
                    call_args.push(format!("{arg_name}Raw"));
                }
                TypeKind::TypePattern(TypePattern::Slice(_) | TypePattern::SliceMut(_)) => {
                    let raw = self.type_name(arg.ty)?;
                    writeln!(out, "  {arg_name}Raw: {raw};").unwrap();
                    setup.push(format!("FillChar({arg_name}Raw, SizeOf({arg_name}Raw), 0);"));
                    setup.push(format!("if Length({arg_name}) > 0 then {arg_name}Raw.Data := @{arg_name}[0];"));
                    setup.push(format!("{arg_name}Raw.Len := Length({arg_name});"));
                    call_args.push(format!("{arg_name}Raw"));
                }
                TypeKind::TypePattern(TypePattern::Vec(element)) => {
                    let raw = self.type_name(arg.ty)?;
                    writeln!(out, "  {arg_name}Raw: {raw};").unwrap();
                    writeln!(out, "  {arg_name}Owned: Boolean;").unwrap();
                    owned_flags.push(arg_name.clone());
                    let create = self
                        .builtin_symbol_for("interoptopus_vec_create", Some(*element))
                        .ok_or_else(|| DelphiError::InvalidInventory("missing matching interoptopus_vec_create builtin".into()))?;
                    let destroy = self
                        .builtin_symbol_for("interoptopus_vec_destroy", Some(*element))
                        .ok_or_else(|| DelphiError::InvalidInventory("missing matching interoptopus_vec_destroy builtin".into()))?;
                    setup.push(format!("FillChar({arg_name}Raw, SizeOf({arg_name}Raw), 0);"));
                    setup.push(format!("if Length({arg_name}) = 0 then\n    begin\n      if {create}(nil, 0, @{arg_name}Raw) <> 0 then raise EOutOfMemory.Create('Rust Vec allocation failed');\n    end\n    else if {create}(@{arg_name}[0], Length({arg_name}), @{arg_name}Raw) <> 0 then\n      raise EOutOfMemory.Create('Rust Vec allocation failed');"));
                    setup.push(format!("{arg_name}Owned := True;"));
                    input_cleanup.push(format!("if {arg_name}Owned then {destroy}({arg_name}Raw);"));
                    call_args.push(format!("{arg_name}Raw"));
                }
                TypeKind::TypePattern(TypePattern::Wire(_)) => {
                    let raw = self.type_name(arg.ty)?;
                    writeln!(out, "  {arg_name}Raw: {raw};").unwrap();
                    writeln!(out, "  {arg_name}Len: Integer;").unwrap();
                    writeln!(out, "  {arg_name}Capacity: Integer;").unwrap();
                    writeln!(out, "  {arg_name}Owned: Boolean;").unwrap();
                    owned_flags.push(arg_name.clone());
                    let create = self
                        .builtin_symbol("interoptopus_wire_create")
                        .ok_or_else(|| DelphiError::InvalidInventory("missing interoptopus_wire_create builtin".into()))?;
                    let destroy = self
                        .builtin_symbol("interoptopus_wire_destroy")
                        .ok_or_else(|| DelphiError::InvalidInventory("missing interoptopus_wire_destroy builtin".into()))?;
                    writeln!(out, "  {arg_name}WireOffset: NativeUInt;").unwrap();
                    let inner = match &ty.kind {
                        TypeKind::TypePattern(TypePattern::Wire(inner)) => *inner,
                        _ => unreachable!(),
                    };
                    let helper = self.wire_helper_name(inner)?;
                    setup.push(format!("FillChar({arg_name}Raw, SizeOf({arg_name}Raw), 0); if {helper}Size({arg_name}) > NativeUInt(MaxInt) then raise EOutOfMemory.Create('Rust Wire allocation failed'); {arg_name}Raw.Data := {create}(Integer({helper}Size({arg_name})), @{arg_name}Len, @{arg_name}Capacity); {arg_name}Owned := True;"));
                    setup.push(format!("{arg_name}Raw.Len := {arg_name}Len; {arg_name}Raw.Capacity := {arg_name}Capacity;"));
                    setup.push(format!("{arg_name}WireOffset := 0; {helper}Write({arg_name}, {arg_name}Raw.Data, {arg_name}WireOffset);"));
                    input_cleanup.push(format!("if {arg_name}Owned then {destroy}({arg_name}Raw.Data, {arg_name}Raw.Len, {arg_name}Raw.Capacity);"));
                    call_args.push(format!("{arg_name}Raw"));
                }
                TypeKind::TypePattern(TypePattern::NamedCallback(_)) => {
                    let raw = self.type_name(arg.ty)?;
                    let context = format!("T{raw}Context");
                    let trampoline = format!("{raw}Trampoline");
                    if !callback_pending {
                        out.push_str("  CallbackPending: TInteroptopusCallbackErrorState;\n");
                        out.push_str("  PendingException: TObject;\n");
                        callback_pending = true;
                    }
                    writeln!(out, "  {arg_name}Raw: {raw};").unwrap();
                    writeln!(out, "  {arg_name}Context: {context};").unwrap();
                    setup.push(format!("{arg_name}Context.Callback := {arg_name};"));
                    setup.push(format!("{arg_name}Context.Data := nil;"));
                    setup.push(format!("{arg_name}Context.&Destructor := nil;"));
                    setup.push(format!("{arg_name}Context.Pending := @CallbackPending;"));
                    setup.push(format!("{arg_name}Raw.Callback := @{trampoline};"));
                    setup.push(format!("{arg_name}Raw.Data := @{arg_name}Context;"));
                    setup.push(format!("{arg_name}Raw.&Destructor := nil;"));
                    call_args.push(format!("{arg_name}Raw"));
                    callback_cleanup.push(format!("if Assigned({arg_name}Context.&Destructor) then {arg_name}Context.&Destructor({arg_name}Context.Data);"));
                }
                _ => {
                    if self.is_record(arg.ty)? && self.aggregate_size(arg.ty, Target::X64)? > 8 {
                        let local = format!("RustCopy{index}");
                        writeln!(out, "  {local}: {};", self.type_name(arg.ty)?).unwrap();
                        copies.push(format!("  Move({arg_name}, {local}, SizeOf({local}));"));
                        call_args.push(local);
                    } else {
                        call_args.push(arg_name);
                    }
                }
            }
        }
        let raw_result = logical_result.map(|result| self.type_name(result)).transpose()?.unwrap_or_else(|| "Void".to_string());
        let raw_result = if panic_boundary {
            panic_boundary_system_type(&raw_result, logical_inputs)
        } else {
            raw_result
        };
        let return_managed = logical_result.map(|result| self.is_managed_type(result)).transpose()?.unwrap_or(false);
        let bridge = !panic_boundary && logical_result.map(|result| self.needs_win32_return_bridge(result)).transpose()?.unwrap_or(false);
        if bridge && !return_managed {
            let raw_abi_result = self.return_type(logical_result.unwrap(), Target::X86)?;
            out.push_str("  {$IFDEF CPUX86}\n");
            writeln!(out, "  RawAbiResult: {raw_abi_result};").unwrap();
            out.push_str("  {$ENDIF}\n");
        }
        if bridge && return_managed {
            let raw_abi_result = self.return_type(logical_result.unwrap(), Target::X86)?;
            out.push_str("  {$IFDEF CPUX86}\n");
            writeln!(out, "  RawAbiResult: {raw_abi_result};").unwrap();
            out.push_str("  {$ENDIF}\n");
        }
        if return_managed {
            writeln!(out, "  RawResult: {raw_result};").unwrap();
            if matches!(logical_result.and_then(|result| self.inventory.types.get(&result).map(|ty| &ty.kind)), Some(TypeKind::TypePattern(TypePattern::Wire(_)))) {
                out.push_str("  WireOffset: NativeUInt;\n");
            }
            if matches!(logical_result.and_then(|result| self.inventory.types.get(&result).map(|ty| &ty.kind)), Some(TypeKind::TypePattern(TypePattern::Utf8String))) {
                out.push_str("  RawUtf8: UTF8String;\n");
            }
            if let Some(TypeKind::TypePattern(TypePattern::Result(ok, _))) = logical_result.and_then(|result| self.inventory.types.get(&result).map(|ty| &ty.kind)) {
                if matches!(self.inventory.types.get(ok).map(|ty| &ty.kind), Some(TypeKind::TypePattern(TypePattern::Utf8String))) {
                    out.push_str("  RawOkUtf8: UTF8String;\n");
                }
                if matches!(self.inventory.types.get(ok).map(|ty| &ty.kind), Some(TypeKind::TypePattern(TypePattern::Wire(_)))) {
                    out.push_str("  RawOkWireOffset: NativeUInt;\n");
                }
            }
        }
        if panic_boundary {
            if logical_result.is_some() && !return_managed {
                writeln!(out, "  PanicValue: {raw_result};").unwrap();
            }
            let boolean_type = panic_boundary_system_type("Boolean", logical_inputs);
            let byte_type = panic_boundary_system_type("Byte", logical_inputs);
            let cardinal_type = panic_boundary_system_type("Cardinal", logical_inputs);
            let uint64_type = panic_boundary_system_type("UInt64", logical_inputs);
            let utf8string_type = panic_boundary_system_type("UTF8String", logical_inputs);
            writeln!(out, "  PanicValueInitialized: {boolean_type};").unwrap();
            writeln!(out, "  PanicBuffer: array[0..1023] of {byte_type};").unwrap();
            writeln!(out, "  PanicWritten: {cardinal_type};").unwrap();
            writeln!(out, "  PanicRequired: {uint64_type};").unwrap();
            writeln!(out, "  PanicStatus: {cardinal_type};").unwrap();
            writeln!(out, "  PanicText: {utf8string_type};").unwrap();
            out.push_str("  PrimaryException: TObject;\n");
        }
        out.push_str("begin\n");
        if return_managed {
            out.push_str("  FillChar(RawResult, SizeOf(RawResult), 0);\n");
        }
        if panic_boundary {
            let cardinal_type = panic_boundary_system_type("Cardinal", logical_inputs);
            let uint64_type = panic_boundary_system_type("UInt64", logical_inputs);
            writeln!(out, "  PanicValueInitialized := False;\n  FillChar(PanicBuffer, SizeOf(PanicBuffer), 0);\n  PanicWritten := High({cardinal_type});\n  PanicRequired := High({uint64_type});").unwrap();
            out.push_str("  PrimaryException := nil;\n");
        }
        if callback_pending {
            out.push_str("  FillChar(CallbackPending, SizeOf(CallbackPending), 0);\n");
        }
        for arg in logical_inputs {
            let ty = self.inventory.types.get(&arg.ty).ok_or_else(|| DelphiError::MissingType(arg.ty.to_string()))?;
            if matches!(ty.kind, TypeKind::TypePattern(TypePattern::NamedCallback(_))) {
                writeln!(out, "  FillChar({}Context, SizeOf({}Context), 0);", pascal_identifier(&arg.name), pascal_identifier(&arg.name)).unwrap();
            }
        }
        for flag in &owned_flags {
            writeln!(out, "  {flag}Owned := False;").unwrap();
        }
        let result_needs_cleanup = matches!(
            logical_result.and_then(|result| self.inventory.types.get(&result).map(|ty| &ty.kind)),
            Some(TypeKind::TypePattern(TypePattern::Utf8String | TypePattern::Vec(_) | TypePattern::Wire(_)))
        ) || matches!(logical_result.and_then(|result| self.inventory.types.get(&result).map(|ty| &ty.kind)), Some(TypeKind::TypePattern(TypePattern::Result(ok, _))) if self.is_managed_type(*ok).unwrap_or(false));
        if panic_boundary
            && callback_pending
            && !return_managed
            && let (Some(service), Some(TypeKind::TypePattern(TypePattern::Result(_, _)))) =
                (self.panic_boundary_service_constructor_for_function(function), logical_result.and_then(|result| self.inventory.types.get(&result).map(|ty| &ty.kind)))
        {
            let destructor = self
                .inventory
                .functions
                .get(&service.destructor)
                .ok_or_else(|| DelphiError::MissingFunction(service.destructor.to_string()))?;
            let destroy_name = pascal_identifier(&service_panic_boundary_name(destructor));
            result_cleanup
                .push(format!("if (PanicStatus = 0) and (CallbackPending.ExceptionObject <> nil) and (PanicValue.Tag = 0) then {destroy_name}(PanicValue.OkValue);"));
        }
        let guarded = !callback_cleanup.is_empty() || !input_cleanup.is_empty() || result_needs_cleanup;
        let panic_cleanup_boundary = panic_boundary && guarded;
        if panic_cleanup_boundary || callback_pending {
            out.push_str("  try\n    try\n");
        } else if guarded {
            out.push_str("  try\n");
        }
        let indent = if panic_cleanup_boundary || callback_pending {
            "      "
        } else if guarded {
            "    "
        } else {
            "  "
        };
        for line in &setup {
            writeln!(out, "{indent}{line}").unwrap();
        }
        for copy in &copies {
            writeln!(out, "{indent}{copy}").unwrap();
        }
        let raw_name = if panic_boundary {
            format!("{}_PanicRaw", pascal_identifier(&function.name))
        } else if self.service_for_id(function).is_some() {
            format!("{}_Raw", pascal_identifier(&function.name))
        } else {
            pascal_identifier(&function.name)
        };
        let call_arguments = call_args.join(", ");
        if return_managed {
            if panic_boundary {
                writeln!(out, "{indent}PanicStatus := {raw_name}({call_arguments}, @RawResult, @PanicBuffer[0], SizeOf(PanicBuffer), @PanicWritten, @PanicRequired);")
                    .unwrap();
            } else if bridge {
                writeln!(out, "{{$IFDEF CPUX86}}\n{indent}RawAbiResult := {raw_name}({call_arguments});\n{indent}Move(RawAbiResult, RawResult, SizeOf(RawResult));\n{{$ENDIF}}\n{{$IFDEF CPUX64}}\n{indent}RawResult := {raw_name}({call_arguments});\n{{$ENDIF}}").unwrap();
            } else {
                writeln!(out, "{indent}RawResult := {raw_name}({call_arguments});").unwrap();
            }
            for flag in &owned_flags {
                writeln!(out, "{indent}{flag}Owned := False;").unwrap();
            }
            if panic_boundary {
                self.emit_panic_boundary_status_handling(out, indent, callback_pending, self.panic_boundary_service_for_function(function).is_some());
                writeln!(out, "{indent}if PanicStatus = 0 then begin").unwrap();
            }
            if callback_pending {
                writeln!(out, "{}if CallbackPending.ExceptionObject = nil then begin", if panic_boundary { format!("{indent}  ") } else { indent.to_string() }).unwrap();
            }
            let result_id = logical_result.ok_or_else(|| DelphiError::InvalidInventory(format!("managed result type is missing for {}", function.name)))?;
            let ret_ty = self.inventory.types.get(&result_id).ok_or_else(|| DelphiError::MissingType(result_id.to_string()))?;
            match &ret_ty.kind {
                TypeKind::TypePattern(TypePattern::Utf8String) => {
                    writeln!(out, "{indent}SetString(RawUtf8, PAnsiChar(RawResult.Data), RawResult.Len);\n{indent}Result := UnicodeString(RawUtf8);").unwrap();
                    if let Some(destroy) = self.builtin_symbol("interoptopus_string_destroy") {
                        result_cleanup.push(format!("{destroy}(RawResult);"));
                    }
                }
                TypeKind::TypePattern(TypePattern::CStrPointer) => {
                    writeln!(out, "{indent}if RawResult = nil then Result := '' else Result := UnicodeString(UTF8String(RawResult));").unwrap();
                }
                TypeKind::TypePattern(TypePattern::Slice(_) | TypePattern::SliceMut(_)) => {
                    writeln!(out, "{indent}if RawResult.Len > NativeUInt(MaxInt) then raise EInvalidOp.Create('Malformed Rust Slice length');\n{indent}SetLength(Result, Integer(RawResult.Len));\n{indent}if RawResult.Len > 0 then Move(RawResult.Data^, Result[0], RawResult.Len * SizeOf(Result[0]));").unwrap();
                }
                TypeKind::TypePattern(TypePattern::Vec(element)) => {
                    writeln!(out, "{indent}if (RawResult.Len > NativeUInt(MaxInt)) or (RawResult.Len > RawResult.Capacity) then raise EInvalidOp.Create('Malformed Rust Vec buffer');").unwrap();
                    writeln!(out, "{indent}SetLength(Result, Integer(RawResult.Len));").unwrap();
                    writeln!(out, "{indent}if RawResult.Len > 0 then Move(RawResult.Data^, Result[0], RawResult.Len * SizeOf(Result[0]));").unwrap();
                    let destroy = self
                        .builtin_symbol_for("interoptopus_vec_destroy", Some(*element))
                        .ok_or_else(|| DelphiError::InvalidInventory("missing matching interoptopus_vec_destroy builtin".into()))?;
                    result_cleanup.push(format!("{destroy}(RawResult);"));
                }
                TypeKind::TypePattern(TypePattern::Wire(inner)) => {
                    let destroy = self
                        .builtin_symbol("interoptopus_wire_destroy")
                        .ok_or_else(|| DelphiError::InvalidInventory("missing interoptopus_wire_destroy builtin".into()))?;
                    let helper = self.wire_helper_name(*inner)?;
                    writeln!(out, "{indent}if (RawResult.Len < 0) or (RawResult.Capacity < 0) or (RawResult.Len > RawResult.Capacity) then raise EInvalidOp.Create('Malformed Rust Wire buffer');\n{indent}WireOffset := 0; if not {helper}Read(RawResult.Data, NativeUInt(RawResult.Len), WireOffset, Result) then raise EInvalidOp.Create('Malformed Rust Wire buffer');").unwrap();
                    result_cleanup.push(format!("{destroy}(RawResult.Data, RawResult.Len, RawResult.Capacity);"));
                }
                TypeKind::TypePattern(TypePattern::Result(ok, _error)) => {
                    writeln!(out, "{indent}Result.Tag := RawResult.Tag;").unwrap();
                    writeln!(out, "{indent}if RawResult.Tag = 0 then begin").unwrap();
                    let ok_ty = self.inventory.types.get(ok).ok_or_else(|| DelphiError::MissingType(ok.to_string()))?;
                    match &ok_ty.kind {
                        TypeKind::TypePattern(TypePattern::Utf8String) => {
                            writeln!(out, "{indent}  SetString(RawOkUtf8, PAnsiChar(RawResult.OkValue.Data), RawResult.OkValue.Len);\n{indent}  Result.OkValue := UnicodeString(RawOkUtf8);").unwrap();
                            if let Some(destroy) = self.builtin_symbol("interoptopus_string_destroy") {
                                result_cleanup.push(format!("if RawResult.Tag = 0 then {destroy}(RawResult.OkValue);"));
                            }
                        }
                        TypeKind::TypePattern(TypePattern::CStrPointer) => {
                            writeln!(
                                out,
                                "{indent}  if RawResult.OkValue = nil then Result.OkValue := '' else Result.OkValue := UnicodeString(UTF8String(RawResult.OkValue));"
                            )
                            .unwrap();
                        }
                        TypeKind::TypePattern(TypePattern::Slice(_) | TypePattern::SliceMut(_)) => {
                            writeln!(out, "{indent}  if RawResult.OkValue.Len > NativeUInt(MaxInt) then raise EInvalidOp.Create('Malformed Rust Slice length');\n{indent}  SetLength(Result.OkValue, Integer(RawResult.OkValue.Len));\n{indent}  if RawResult.OkValue.Len > 0 then Move(RawResult.OkValue.Data^, Result.OkValue[0], RawResult.OkValue.Len * SizeOf(Result.OkValue[0]));").unwrap();
                        }
                        TypeKind::TypePattern(TypePattern::Vec(element)) => {
                            writeln!(out, "{indent}  if (RawResult.OkValue.Len > NativeUInt(MaxInt)) or (RawResult.OkValue.Len > RawResult.OkValue.Capacity) then raise EInvalidOp.Create('Malformed Rust Vec buffer');\n{indent}  SetLength(Result.OkValue, Integer(RawResult.OkValue.Len));\n{indent}  if RawResult.OkValue.Len > 0 then Move(RawResult.OkValue.Data^, Result.OkValue[0], RawResult.OkValue.Len * SizeOf(Result.OkValue[0]));").unwrap();
                            let destroy = self
                                .builtin_symbol_for("interoptopus_vec_destroy", Some(*element))
                                .ok_or_else(|| DelphiError::InvalidInventory("missing matching interoptopus_vec_destroy builtin".into()))?;
                            result_cleanup.push(format!("if RawResult.Tag = 0 then {destroy}(RawResult.OkValue);"));
                        }
                        TypeKind::TypePattern(TypePattern::Wire(inner)) => {
                            let destroy = self
                                .builtin_symbol("interoptopus_wire_destroy")
                                .ok_or_else(|| DelphiError::InvalidInventory("missing interoptopus_wire_destroy builtin".into()))?;
                            let helper = self.wire_helper_name(*inner)?;
                            writeln!(out, "{indent}  if (RawResult.OkValue.Len < 0) or (RawResult.OkValue.Capacity < 0) or (RawResult.OkValue.Len > RawResult.OkValue.Capacity) then raise EInvalidOp.Create('Malformed Rust Wire buffer');\n{indent}  RawOkWireOffset := 0; if not {helper}Read(RawResult.OkValue.Data, NativeUInt(RawResult.OkValue.Len), RawOkWireOffset, Result.OkValue) then raise EInvalidOp.Create('Malformed Rust Wire buffer');").unwrap();
                            result_cleanup
                                .push(format!("if RawResult.Tag = 0 then {destroy}(RawResult.OkValue.Data, RawResult.OkValue.Len, RawResult.OkValue.Capacity);"));
                        }
                        _ => writeln!(out, "{indent}  Result.OkValue := RawResult.OkValue;").unwrap(),
                    }
                    writeln!(out, "{indent}end else if RawResult.Tag = 1 then\n{indent}  Result.ErrValue := RawResult.ErrValue;").unwrap();
                }
                _ => writeln!(out, "{indent}Result := RawResult;").unwrap(),
            }
            if callback_pending {
                writeln!(out, "{}end;", if panic_boundary { format!("{indent}  ") } else { indent.to_string() }).unwrap();
            }
            if panic_boundary {
                writeln!(out, "{indent}end;").unwrap();
            }
        } else if panic_boundary {
            let mut panic_call_args = call_args.clone();
            if logical_result.is_some() {
                panic_call_args.push("@PanicValue".to_string());
            }
            panic_call_args.extend([
                "@PanicBuffer[0]".to_string(),
                "SizeOf(PanicBuffer)".to_string(),
                "@PanicWritten".to_string(),
                "@PanicRequired".to_string(),
            ]);
            writeln!(out, "{indent}PanicStatus := {raw_name}({});", panic_call_args.join(", ")).unwrap();
            for flag in &owned_flags {
                writeln!(out, "{indent}{flag}Owned := False;").unwrap();
            }
            self.emit_panic_boundary_status_handling(out, indent, callback_pending, self.panic_boundary_service_for_function(function).is_some());
            if logical_result.is_some() {
                if callback_pending {
                    writeln!(out, "{indent}if (PanicStatus = 0) and (CallbackPending.ExceptionObject = nil) then Result := PanicValue;").unwrap();
                } else {
                    writeln!(out, "{indent}if PanicStatus = 0 then Result := PanicValue;").unwrap();
                }
            }
        } else if public_result == "Void" {
            writeln!(out, "{indent}{}({});", raw_name, call_args.join(", ")).unwrap();
            for flag in &owned_flags {
                writeln!(out, "{indent}{flag}Owned := False;").unwrap();
            }
        } else {
            if bridge {
                writeln!(out, "{{$IFDEF CPUX86}}\n{indent}RawAbiResult := {raw_name}({call_arguments});\n{indent}Move(RawAbiResult, Result, SizeOf(Result));\n{{$ENDIF}}\n{{$IFDEF CPUX64}}\n{indent}Result := {raw_name}({call_arguments});\n{{$ENDIF}}").unwrap();
            } else {
                writeln!(out, "{indent}Result := {raw_name}({call_arguments});").unwrap();
            }
            for flag in &owned_flags {
                writeln!(out, "{indent}{flag}Owned := False;").unwrap();
            }
        }
        if panic_cleanup_boundary {
            let exception_type = panic_boundary_system_type("Exception", logical_inputs);
            writeln!(out, "    except\n      on E: {exception_type} do PrimaryException := AcquireExceptionObject;\n    end;\n  finally").unwrap();
            let cleanup_indent = "    ";
            let mut cleanup_lines = Vec::new();
            if !result_cleanup.is_empty() {
                cleanup_lines.push(if panic_boundary {
                    format!("if PanicValueInitialized then begin\n{}end;", result_cleanup.iter().map(|line| format!("      {line}")).collect::<Vec<_>>().join("\n"))
                } else {
                    result_cleanup.join("\n")
                });
            }
            cleanup_lines.extend(input_cleanup.iter().cloned());
            cleanup_lines.extend(callback_cleanup.iter().cloned());
            for line in cleanup_lines {
                writeln!(out, "{cleanup_indent}try\n{cleanup_indent}  {line}\n{cleanup_indent}except\n{cleanup_indent}  on E: Exception do begin\n{cleanup_indent}    if PrimaryException = nil then PrimaryException := AcquireExceptionObject\n{cleanup_indent}    else AcquireExceptionObject.Free;\n{cleanup_indent}  end;\n{cleanup_indent}end;").unwrap();
            }
            out.push_str("  end;\n");
        } else if guarded {
            let finally_indent = if callback_pending { "    " } else { "  " };
            let cleanup_indent = if callback_pending { "      " } else { "    " };
            writeln!(out, "{finally_indent}finally").unwrap();
            if panic_boundary && !result_cleanup.is_empty() {
                writeln!(out, "{cleanup_indent}if PanicValueInitialized then begin").unwrap();
                for line in &result_cleanup {
                    writeln!(out, "{cleanup_indent}  {line}").unwrap();
                }
                writeln!(out, "{cleanup_indent}end;").unwrap();
            } else {
                for line in &result_cleanup {
                    writeln!(out, "{cleanup_indent}{line}").unwrap();
                }
            }
            for line in &input_cleanup {
                writeln!(out, "{cleanup_indent}{line}").unwrap();
            }
            for line in &callback_cleanup {
                writeln!(out, "{cleanup_indent}{line}").unwrap();
            }
            writeln!(out, "{finally_indent}end;").unwrap();
        }
        if panic_cleanup_boundary && callback_pending {
            out.push_str("  if CallbackPending.ExceptionObject <> nil then\n  begin\n    PendingException := CallbackPending.ExceptionObject;\n    CallbackPending.ExceptionObject := nil;\n    if PrimaryException <> nil then PrimaryException.Free;\n    raise PendingException;\n  end;\n");
            let exception_type = panic_boundary_system_type("Exception", logical_inputs);
            writeln!(out, "  if PrimaryException <> nil then raise {exception_type}(PrimaryException);").unwrap();
        } else if panic_cleanup_boundary {
            let exception_type = panic_boundary_system_type("Exception", logical_inputs);
            writeln!(out, "  if PrimaryException <> nil then raise {exception_type}(PrimaryException);").unwrap();
        } else if callback_pending {
            out.push_str("  except\n    if CallbackPending.ExceptionObject <> nil then\n    begin\n      CallbackPending.ExceptionObject.Free;\n      CallbackPending.ExceptionObject := nil;\n    end;\n    raise;\n  end;\n  if CallbackPending.ExceptionObject <> nil then\n  begin\n    PendingException := CallbackPending.ExceptionObject;\n    CallbackPending.ExceptionObject := nil;\n    raise PendingException;\n  end;\n");
        }
        out.push_str("end;\n");
        Ok(())
    }

    fn wire_fixed_size(&self, id: TypeId) -> Result<Option<usize>, DelphiError> {
        let ty = self.inventory.types.get(&id).ok_or_else(|| DelphiError::MissingType(id.to_string()))?;
        Ok(match &ty.kind {
            TypeKind::Primitive(p) => Some(primitive_layout(*p, Target::X64).0),
            TypeKind::TypePattern(TypePattern::Wire(inner)) => self.wire_fixed_size(*inner)?,
            _ => None,
        })
    }

    fn wire_helper_name(&self, id: TypeId) -> Result<String, DelphiError> {
        let ty = self.inventory.types.get(&id).ok_or_else(|| DelphiError::MissingType(id.to_string()))?;
        Ok(format!("RustWire_{}", pascal_identifier(&format!("{}_{}", ty.name, id))))
    }

    fn wire_roots(&self) -> Vec<TypeId> {
        self.inventory
            .types
            .values()
            .filter_map(|ty| match ty.kind {
                TypeKind::TypePattern(TypePattern::Wire(inner)) => Some(inner),
                _ => None,
            })
            .collect()
    }

    fn emit_wire_helpers(&self, out: &mut String) -> Result<(), DelphiError> {
        let mut ids = BTreeSet::new();
        let mut pending = self.wire_roots();
        while let Some(id) = pending.pop() {
            if !ids.insert(id) {
                continue;
            }
            let ty = self.inventory.types.get(&id).ok_or_else(|| DelphiError::MissingType(id.to_string()))?;
            match &ty.kind {
                TypeKind::Struct(def) => pending.extend(def.fields.iter().map(|field| field.ty)),
                TypeKind::WireOnly(interoptopus::lang::types::WireOnly::String) => {}
                TypeKind::WireOnly(interoptopus::lang::types::WireOnly::Vec(element)) => pending.push(*element),
                TypeKind::WireOnly(interoptopus::lang::types::WireOnly::Map(key, value)) => {
                    pending.push(*key);
                    pending.push(*value);
                }
                TypeKind::WireOnly(interoptopus::lang::types::WireOnly::Option(value)) => pending.push(*value),
                _ => {}
            }
        }
        let ordered: Vec<TypeId> = ids.iter().copied().collect();
        for id in &ordered {
            let ty = self.inventory.types.get(id).ok_or_else(|| DelphiError::MissingType(id.to_string()))?;
            let name = self.wire_helper_name(*id)?;
            let value_type = self.wire_public_type_name(*id)?;
            let _ = ty;
            writeln!(out, "function {name}Size(const Value: {value_type}): NativeUInt; forward;").unwrap();
            writeln!(out, "procedure {name}Write(const Value: {value_type}; Data: PByte; var Offset: NativeUInt); forward;").unwrap();
            writeln!(out, "function {name}Read(Data: PByte; Length_: NativeUInt; var Offset: NativeUInt; out Value: {value_type}): Boolean; forward;").unwrap();
            writeln!(out, "procedure {name}Cleanup(var Value: {value_type}); forward;").unwrap();
        }
        out.push('\n');
        for id in ordered {
            self.emit_wire_helper(out, id)?;
        }
        Ok(())
    }

    fn emit_wire_helper(&self, out: &mut String, id: TypeId) -> Result<(), DelphiError> {
        let ty = self.inventory.types.get(&id).ok_or_else(|| DelphiError::MissingType(id.to_string()))?;
        let name = self.wire_helper_name(id)?;
        let value_type = self.wire_public_type_name(id)?;
        let mut size_body = String::new();
        let mut write_body = String::new();
        let mut read_body = String::new();
        let mut size_vars = String::new();
        let mut write_vars = String::new();
        let mut read_vars = String::new();
        let mut cleanup_body = String::new();
        let mut cleanup_vars = String::new();
        self.wire_size_body(id, "Value", &mut size_body, &mut size_vars)?;
        self.wire_write_body(id, "Value", &mut write_body, &mut write_vars)?;
        self.wire_read_body(id, "Value", &mut read_body, &mut read_vars)?;
        self.wire_cleanup_body(id, "Value", &mut cleanup_body, &mut cleanup_vars)?;
        let declarations = |vars: &str| {
            if vars.is_empty() { String::new() } else { format!("var\n{vars}") }
        };
        writeln!(out, "function {name}Size(const Value: {value_type}): NativeUInt;\n{}begin\n  Result := 0;\n{size_body}end;\n", declarations(&size_vars)).unwrap();
        writeln!(out, "procedure {name}Write(const Value: {value_type}; Data: PByte; var Offset: NativeUInt);\n{}begin\n{write_body}end;\n", declarations(&write_vars))
            .unwrap();
        if cleanup_body.is_empty() {
            writeln!(out, "function {name}Read(Data: PByte; Length_: NativeUInt; var Offset: NativeUInt; out Value: {value_type}): Boolean;\n{}begin\n  Result := False;\n{read_body}  Result := True;\nend;\n", declarations(&read_vars)).unwrap();
        } else {
            writeln!(out, "function {name}Read(Data: PByte; Length_: NativeUInt; var Offset: NativeUInt; out Value: {value_type}): Boolean;\n{}begin\n  Result := False;\n  try\n{read_body}    Result := True;\n  except\n    try\n      {name}Cleanup(Value);\n    except\n    end;\n    raise;\n  end;\nend;\n", declarations(&read_vars)).unwrap();
        }
        writeln!(out, "procedure {name}Cleanup(var Value: {value_type});\n{}begin\n{cleanup_body}end;\n", declarations(&cleanup_vars)).unwrap();
        let _ = ty;
        Ok(())
    }

    fn wire_cleanup_body(&self, id: TypeId, value: &str, out: &mut String, vars: &mut String) -> Result<(), DelphiError> {
        let ty = self.inventory.types.get(&id).ok_or_else(|| DelphiError::MissingType(id.to_string()))?;
        match &ty.kind {
            TypeKind::WireOnly(interoptopus::lang::types::WireOnly::String) => {
                writeln!(out, "  {value} := '';").unwrap();
            }
            TypeKind::WireOnly(interoptopus::lang::types::WireOnly::Vec(element)) => {
                vars.push_str("I: Integer; ");
                let helper = self.wire_helper_name(*element)?;
                writeln!(out, "  for I := 0 to Length({value}) - 1 do {helper}Cleanup({value}[I]);\n  SetLength({value}, 0);\n  FillChar({value}, SizeOf({value}), 0);")
                    .unwrap();
            }
            TypeKind::WireOnly(interoptopus::lang::types::WireOnly::Map(key, val)) => {
                vars.push_str("Pair: TPair<");
                vars.push_str(&self.wire_public_type_name(*key)?);
                vars.push_str(", ");
                vars.push_str(&self.wire_public_type_name(*val)?);
                vars.push_str(">; ");
                let vh = self.wire_helper_name(*val)?;
                vars.push_str("NestedValue: ");
                vars.push_str(&self.wire_public_type_name(*val)?);
                vars.push_str("; ");
                writeln!(out, "  if {value} = nil then Exit;\n  for Pair in {value} do begin NestedValue := Pair.Value; {vh}Cleanup(NestedValue); FillChar(NestedValue, SizeOf(NestedValue), 0); end;\n  {value}.Free;\n  {value} := nil;").unwrap();
            }
            TypeKind::WireOnly(interoptopus::lang::types::WireOnly::Option(inner)) => {
                let helper = self.wire_helper_name(*inner)?;
                writeln!(
                    out,
                    "  if {value}.HasValue then {helper}Cleanup({value}.Value);\n  {value}.HasValue := False;\n  FillChar({value}.Value, SizeOf({value}.Value), 0);"
                )
                .unwrap();
            }
            TypeKind::Struct(def) => {
                for field in &def.fields {
                    let helper = self.wire_helper_name(field.ty)?;
                    let field_name = pascal_identifier(&field.name);
                    writeln!(out, "  {helper}Cleanup({value}.{field_name});\n  FillChar({value}.{field_name}, SizeOf({value}.{field_name}), 0);").unwrap();
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn wire_size_body(&self, id: TypeId, value: &str, out: &mut String, vars: &mut String) -> Result<(), DelphiError> {
        let ty = self.inventory.types.get(&id).ok_or_else(|| DelphiError::MissingType(id.to_string()))?;
        match &ty.kind {
            TypeKind::Primitive(Primitive::Usize | Primitive::Isize) => out.push_str("{$IFDEF CPUX86}\n  Result := 4;\n{$ELSE}\n  Result := 8;\n{$ENDIF}\n"),
            TypeKind::Primitive(p) => writeln!(out, "  Result := {};", primitive_layout(*p, Target::X64).0).unwrap(),
            TypeKind::WireOnly(interoptopus::lang::types::WireOnly::String) => {
                vars.push_str("Utf8Value: UTF8String; ");
                out.push_str("  Utf8Value := UTF8String(Value);\n  Result := 4 + Length(Utf8Value);\n");
            }
            TypeKind::WireOnly(interoptopus::lang::types::WireOnly::Vec(element)) => {
                vars.push_str("I: Integer; ");
                let helper = self.wire_helper_name(*element)?;
                out.push_str("  Result := 4;\n");
                writeln!(out, "  for I := 0 to Length({value}) - 1 do Result := Result + {helper}Size({value}[I]);").unwrap();
            }
            TypeKind::WireOnly(interoptopus::lang::types::WireOnly::Map(key, val)) => {
                vars.push_str("Pair: TPair<");
                vars.push_str(&self.wire_public_type_name(*key)?);
                vars.push_str(", ");
                vars.push_str(&self.wire_public_type_name(*val)?);
                vars.push_str(">; ");
                let kh = self.wire_helper_name(*key)?;
                let vh = self.wire_helper_name(*val)?;
                out.push_str("  Result := 4;\n");
                writeln!(out, "  for Pair in {value} do Result := Result + {kh}Size(Pair.Key) + {vh}Size(Pair.Value);").unwrap();
            }
            TypeKind::WireOnly(interoptopus::lang::types::WireOnly::Option(inner)) => {
                let helper = self.wire_helper_name(*inner)?;
                out.push_str("  Result := 1;\n");
                writeln!(out, "  if {value}.HasValue then Result := Result + {helper}Size({value}.Value);").unwrap();
            }
            TypeKind::Struct(def) => {
                for field in &def.fields {
                    let helper = self.wire_helper_name(field.ty)?;
                    writeln!(out, "  Result := Result + {helper}Size({value}.{});", pascal_identifier(&field.name)).unwrap();
                }
            }
            _ => writeln!(out, "  Result := SizeOf({value});").unwrap(),
        }
        Ok(())
    }

    fn wire_write_body(&self, id: TypeId, value: &str, out: &mut String, vars: &mut String) -> Result<(), DelphiError> {
        let ty = self.inventory.types.get(&id).ok_or_else(|| DelphiError::MissingType(id.to_string()))?;
        let at = "PByte(NativeUInt(Data) + Offset)";
        match &ty.kind {
            TypeKind::Primitive(Primitive::Usize | Primitive::Isize) => out
                .push_str(&format!("{{$IFDEF CPUX86}}\n  Move({value}, {at}^, 4); Inc(Offset, 4);\n{{$ELSE}}\n  Move({value}, {at}^, 8); Inc(Offset, 8);\n{{$ENDIF}}\n")),
            TypeKind::Primitive(p) => {
                let size = primitive_layout(*p, Target::X64).0;
                if matches!(p, Primitive::Bool) {
                    out.push_str(&format!("  {at}^ := Byte({value});\n"));
                } else {
                    writeln!(out, "  Move({value}, {at}^, {size});").unwrap();
                }
                writeln!(out, "  Inc(Offset, {size});").unwrap();
            }
            TypeKind::WireOnly(interoptopus::lang::types::WireOnly::String) => {
                vars.push_str("Utf8Value: UTF8String; Count: Cardinal; ");
                out.push_str("  Utf8Value := UTF8String(Value);\n  Count := Length(Utf8Value);\n");
                writeln!(out, "  Move(Count, {at}^, 4); Inc(Offset, 4);\n  if Count <> 0 then Move(PAnsiChar(Utf8Value)^, {at}^, Count);\n  Inc(Offset, Count);")
                    .unwrap();
            }
            TypeKind::WireOnly(interoptopus::lang::types::WireOnly::Vec(element)) => {
                vars.push_str("I: Integer; Count: Cardinal; ");
                let helper = self.wire_helper_name(*element)?;
                out.push_str(&format!("  Count := Length({value});\n"));
                writeln!(
                    out,
                    "  Move(Count, {at}^, 4); Inc(Offset, 4);\n  if Count <> 0 then for I := 0 to Length({value}) - 1 do {helper}Write({value}[I], Data, Offset);"
                )
                .unwrap();
            }
            TypeKind::WireOnly(interoptopus::lang::types::WireOnly::Map(key, val)) => {
                vars.push_str("Pair: TPair<");
                vars.push_str(&self.wire_public_type_name(*key)?);
                vars.push_str(", ");
                vars.push_str(&self.wire_public_type_name(*val)?);
                vars.push_str(">; Count: Cardinal; ");
                let kh = self.wire_helper_name(*key)?;
                let vh = self.wire_helper_name(*val)?;
                writeln!(out, "  Count := {value}.Count; Move(Count, {at}^, 4); Inc(Offset, 4);\n  for Pair in {value} do begin {kh}Write(Pair.Key, Data, Offset); {vh}Write(Pair.Value, Data, Offset); end;").unwrap();
            }
            TypeKind::WireOnly(interoptopus::lang::types::WireOnly::Option(inner)) => {
                let helper = self.wire_helper_name(*inner)?;
                writeln!(
                    out,
                    "  if {value}.HasValue then begin {at}^ := 1; Inc(Offset); {helper}Write({value}.Value, Data, Offset); end else begin {at}^ := 0; Inc(Offset); end;"
                )
                .unwrap();
            }
            TypeKind::Struct(def) => {
                for field in &def.fields {
                    let helper = self.wire_helper_name(field.ty)?;
                    writeln!(out, "  {helper}Write({value}.{}, Data, Offset);", pascal_identifier(&field.name)).unwrap();
                }
            }
            _ => {
                let size = self
                    .wire_fixed_size(id)?
                    .ok_or_else(|| DelphiError::UnsupportedType(format!("Wire element {}", ty.name)))?;
                writeln!(out, "  Move({value}, {at}^, {size}); Inc(Offset, {size});").unwrap();
            }
        }
        Ok(())
    }

    fn wire_read_body(&self, id: TypeId, value: &str, out: &mut String, vars: &mut String) -> Result<(), DelphiError> {
        let ty = self.inventory.types.get(&id).ok_or_else(|| DelphiError::MissingType(id.to_string()))?;
        let at = "PByte(NativeUInt(Data) + Offset)";
        match &ty.kind {
            TypeKind::Primitive(Primitive::Usize | Primitive::Isize) => out.push_str(&format!("{{$IFDEF CPUX86}}\n  if Offset + 4 > Length_ then Exit; Move({at}^, {value}, 4); Inc(Offset, 4);\n{{$ELSE}}\n  if Offset + 8 > Length_ then Exit; Move({at}^, {value}, 8); Inc(Offset, 8);\n{{$ENDIF}}\n")),
            TypeKind::Primitive(p) => {
                let size = primitive_layout(*p, Target::X64).0;
                writeln!(out, "  if Offset + {size} > Length_ then Exit;\n  Move({at}^, {value}, {size}); Inc(Offset, {size});").unwrap();
            }
            TypeKind::WireOnly(interoptopus::lang::types::WireOnly::String) => {
                vars.push_str("Count: Cardinal; Utf8Value: UTF8String; ");
                out.push_str(&format!("  if Offset + 4 > Length_ then Exit;\n  Move({at}^, Count, 4); Inc(Offset, 4);\n  if Count > Length_ - Offset then Exit;\n  SetString(Utf8Value, PAnsiChar({at}), Integer(Count));\n  Value := UnicodeString(Utf8Value); Inc(Offset, Count);\n"));
            }
            TypeKind::WireOnly(interoptopus::lang::types::WireOnly::Vec(element)) => {
                vars.push_str("Count: Cardinal; I: Cardinal; J: Cardinal; ");
                let helper = self.wire_helper_name(*element)?; let item = self.wire_public_type_name(*element)?;
                out.push_str("  if Offset + 4 > Length_ then Exit;\n  Move(" ); out.push_str(at); out.push_str("^, Count, 4); Inc(Offset, 4);\n  if (Count > Length_ - Offset) or (Count > MaxInt) then Exit;\n");
                writeln!(out, "  SetLength({value}, Count);\n  if Count <> 0 then for I := 0 to Count - 1 do if not {helper}Read(Data, Length_, Offset, {value}[I]) then begin {helper}Cleanup({value}[I]); FillChar({value}[I], SizeOf({value}[I]), 0); if I > 0 then for J := 0 to I - 1 do {helper}Cleanup({value}[J]); SetLength({value}, 0); Exit; end;").unwrap();
                let _ = item;
            }
            TypeKind::WireOnly(interoptopus::lang::types::WireOnly::Map(key, val)) => {
                vars.push_str("Count: Cardinal; I: Cardinal; KeyValue: "); vars.push_str(&self.wire_public_type_name(*key)?); vars.push_str("; ValueValue: "); vars.push_str(&self.wire_public_type_name(*val)?); vars.push_str("; ");
                let kh = self.wire_helper_name(*key)?; let vh = self.wire_helper_name(*val)?; let cleanup = self.wire_helper_name(id)?;
                out.push_str("  if Offset + 4 > Length_ then Exit;\n  Move(" ); out.push_str(at); out.push_str("^, Count, 4); Inc(Offset, 4);\n  if (Count > Length_ - Offset) or (Count > MaxInt) then Exit;\n");
                writeln!(out, "  {value} := TDictionary<{}, {}>.Create;\n  try\n    if Count <> 0 then for I := 0 to Count - 1 do begin\n      FillChar(KeyValue, SizeOf(KeyValue), 0); FillChar(ValueValue, SizeOf(ValueValue), 0);\n      if not {kh}Read(Data, Length_, Offset, KeyValue) then begin {kh}Cleanup(KeyValue); FillChar(KeyValue, SizeOf(KeyValue), 0); {cleanup}Cleanup({value}); Exit; end;\n      if not {vh}Read(Data, Length_, Offset, ValueValue) then begin {kh}Cleanup(KeyValue); FillChar(KeyValue, SizeOf(KeyValue), 0); {vh}Cleanup(ValueValue); FillChar(ValueValue, SizeOf(ValueValue), 0); {cleanup}Cleanup({value}); Exit; end;\n      try\n        {value}.Add(KeyValue, ValueValue);\n        Finalize(KeyValue); FillChar(KeyValue, SizeOf(KeyValue), 0);\n        Finalize(ValueValue); FillChar(ValueValue, SizeOf(ValueValue), 0);\n      except\n        {kh}Cleanup(KeyValue); FillChar(KeyValue, SizeOf(KeyValue), 0); {vh}Cleanup(ValueValue); FillChar(ValueValue, SizeOf(ValueValue), 0); {cleanup}Cleanup({value}); raise;\n      end;\n    end;\n  except\n    {kh}Cleanup(KeyValue); FillChar(KeyValue, SizeOf(KeyValue), 0); {vh}Cleanup(ValueValue); FillChar(ValueValue, SizeOf(ValueValue), 0); {cleanup}Cleanup({value}); raise;\n  end;", self.wire_public_type_name(*key)?, self.wire_public_type_name(*val)?).unwrap();
            }
            TypeKind::WireOnly(interoptopus::lang::types::WireOnly::Option(inner)) => {
                let helper = self.wire_helper_name(*inner)?;
                let cleanup = self.wire_helper_name(id)?;
                writeln!(out, "  if Offset + 1 > Length_ then Exit;\n  {value}.HasValue := {at}^ <> 0; Inc(Offset);\n  if {value}.HasValue then if not {helper}Read(Data, Length_, Offset, {value}.Value) then begin {cleanup}Cleanup({value}); Exit; end;").unwrap();
            }
            TypeKind::Struct(def) => {
                let cleanup = self.wire_helper_name(id)?;
                for field in &def.fields {
                    let helper = self.wire_helper_name(field.ty)?;
                    writeln!(out, "  if not {helper}Read(Data, Length_, Offset, {value}.{}) then begin {cleanup}Cleanup({value}); Exit; end;", pascal_identifier(&field.name)).unwrap();
                }
            }
            _ => {
                let size = self.wire_fixed_size(id)?.ok_or_else(|| DelphiError::UnsupportedType(format!("Wire element {}", ty.name)))?;
                writeln!(out, "  if Offset + {size} > Length_ then Exit; Move({at}^, {value}, {size}); Inc(Offset, {size});").unwrap();
            }
        }
        Ok(())
    }

    fn emit_constants(&self, out: &mut String) -> Result<(), DelphiError> {
        if self.inventory.constants.is_empty() {
            return Ok(());
        }
        out.push_str("const\n");
        for c in self.inventory.constants.values() {
            let interoptopus::lang::constant::Value::Primitive(v) = &c.value;
            let value = match v {
                PrimitiveValue::Bool(v) => {
                    if *v {
                        "True".to_string()
                    } else {
                        "False".to_string()
                    }
                }
                PrimitiveValue::U8(v) => v.to_string(),
                PrimitiveValue::U16(v) => v.to_string(),
                PrimitiveValue::U32(v) => v.to_string(),
                PrimitiveValue::U64(v) => format!("${v:016X}"),
                PrimitiveValue::Usize(v) => v.to_string(),
                PrimitiveValue::I8(v) => v.to_string(),
                PrimitiveValue::I16(v) => v.to_string(),
                PrimitiveValue::I32(v) => v.to_string(),
                PrimitiveValue::I64(v) => v.to_string(),
                PrimitiveValue::Isize(v) => v.to_string(),
                PrimitiveValue::F32(v) => v.to_string(),
                PrimitiveValue::F64(v) => v.to_string(),
            };
            writeln!(out, "  {}: {} = {value};", pascal_identifier(&c.name), self.type_name(c.ty)?).unwrap();
        }
        out.push('\n');
        Ok(())
    }

    fn return_type(&self, id: TypeId, target: Target) -> Result<String, DelphiError> {
        let natural = self.type_name(id)?;
        if matches!(target, Target::X86) && self.is_currency(id)? {
            return Ok("Int64".to_string());
        }
        if matches!(target, Target::X86) && self.is_record(id)? && self.aggregate_size(id, target)? == 8 {
            return Ok("UInt64".to_string());
        }
        Ok(natural)
    }

    fn aggregate_size(&self, id: TypeId, target: Target) -> Result<usize, DelphiError> {
        let mut builder = LayoutBuilder::new(self.inventory, target);
        Ok(builder.size_align(id)?.0)
    }

    fn argument(&self, argument: &Argument) -> Result<String, DelphiError> {
        Ok(format!("{}: {}", pascal_identifier(&argument.name), self.type_name(argument.ty)?))
    }

    fn emit_definition(&mut self, id: TypeId) -> Result<(), DelphiError> {
        if !self.emitted.insert(id) {
            return Ok(());
        }
        let ty = self.inventory.types.get(&id).ok_or_else(|| DelphiError::MissingType(id.to_string()))?;
        match &ty.kind {
            TypeKind::Struct(def) => {
                for field in &def.fields {
                    self.emit_definition(field.ty)?;
                }
                if matches!(def.repr.layout, Layout::Transparent) {
                    let mut non_zero = None;
                    for field in &def.fields {
                        if self.aggregate_size(field.ty, Target::X64)? != 0 && non_zero.is_none() {
                            non_zero = Some(field);
                        }
                    }
                    let inner = non_zero.or_else(|| def.fields.first());
                    if let Some(field) = inner {
                        self.definitions.push(format!("  {} = {};\n", pascal_identifier(&ty.name), self.type_name(field.ty)?));
                    } else {
                        self.definitions.push(format!("  {} = record end;\n", pascal_identifier(&ty.name)));
                    }
                } else if matches!(def.repr.layout, Layout::Opaque) {
                    self.definitions.push(format!("  P{} = type Pointer;\n", pascal_identifier(&ty.name)));
                } else {
                    let record_keyword = if matches!(def.repr.layout, Layout::Packed) { "packed record" } else { "record" };
                    if def.repr.alignment.is_some_and(|n| n > 8) {
                        return Err(DelphiError::UnsupportedType(format!("{} alignment", ty.name)));
                    }
                    let forced_alignment = def.repr.alignment;
                    let mut s = format!("  {} = {}\n", pascal_identifier(&ty.name), record_keyword);
                    if forced_alignment.is_some() {
                        s.push_str("    case Byte of\n      0: (\n");
                    }
                    for field in &def.fields {
                        writeln!(s, "    {}: {};", pascal_identifier(&field.name), self.type_name(field.ty)?).unwrap();
                    }
                    if let Some(n) = forced_alignment {
                        // The overlapping scalar establishes repr(align) without adding a field.
                        let anchor = match n {
                            1 => "Byte",
                            2 => "Word",
                            4 => "Cardinal",
                            8 => "UInt64",
                            _ => return Err(DelphiError::UnsupportedType(ty.name.clone())),
                        };
                        // Delphi separates fields with semicolons; the last one has no trailing separator.
                        if s.ends_with(";\n") {
                            s.truncate(s.len() - 2);
                            s.push('\n');
                        }
                        writeln!(s, "      );\n      1: (RustAlignmentAnchor: {anchor});").unwrap();
                    }
                    let record_name = pascal_identifier(&ty.name);
                    let operators = record_operators_supported(self.inventory, id, &mut HashSet::new());
                    if operators {
                        s.push_str("    class operator Equal(const Left, Right: ");
                        s.push_str(&record_name);
                        s.push_str("): Boolean;\n    function GetHashCode: Integer;\n");
                    }
                    s.push_str("  end;\n");
                    self.definitions.push(s);
                    if operators {
                        let equality = self.operator_equality("Left", "Right", id)?;
                        let mut hash = String::new();
                        self.append_operator_hash(&mut hash, "Self", id)?;
                        writeln!(self.bodies, "class operator {record_name}.Equal(const Left, Right: {record_name}): Boolean;\nbegin\n  Result := {equality};\nend;\nfunction {record_name}.GetHashCode: Integer;\nbegin\n  Result := 17;\n{hash}end;\n\n").unwrap();
                    }
                }
            }
            TypeKind::Enum(def) => {
                let (tag_name, tag_size) = enum_tag(def.repr.layout);
                if def.variants.iter().any(|v| matches!(v.kind, VariantKind::Tuple(_))) {
                    let mut payloads = Vec::new();
                    for v in &def.variants {
                        if let VariantKind::Tuple(id) = v.kind {
                            self.emit_definition(id)?;
                            payloads.push((pascal_identifier(&format!("{}Value", v.name)), id));
                        }
                    }
                    let definition = self.payload_record(&pascal_identifier(&ty.name), tag_name, tag_size, &payloads, matches!(def.repr.layout, Layout::C))?;
                    self.definitions.push(definition);
                } else {
                    if tag_size > 4 {
                        return Err(DelphiError::UnsupportedType(ty.name.clone()));
                    }
                    let mut s = format!("{{$MINENUMSIZE {tag_size}}}\n  {} = (\n", pascal_identifier(&ty.name));
                    for (index, variant) in def.variants.iter().enumerate() {
                        let suffix = if index + 1 == def.variants.len() { "" } else { "," };
                        match variant.kind {
                            VariantKind::Unit(value) => writeln!(s, "    {} = {}{}", pascal_identifier(&variant.name), value, suffix).unwrap(),
                            VariantKind::Tuple(_) => unreachable!(),
                        }
                    }
                    s.push_str("  );\n{$MINENUMSIZE 4}\n");
                    self.definitions.push(s);
                }
            }
            TypeKind::Array(array) => {
                self.emit_definition(array.ty)?;
                if array.len == 0 {
                    return Err(DelphiError::UnsupportedType(ty.name.clone()));
                }
                let element = self.type_name(array.ty)?;
                self.definitions
                    .push(format!("  {} = array[0..{}] of {};\n", pascal_identifier(&ty.name), array.len.saturating_sub(1), element));
            }
            TypeKind::TypePattern(pattern) => {
                let definition = self.pattern_definition(id, &ty.name, pattern)?;
                if let Some(value) = definition {
                    self.definitions.push(value);
                }
            }
            TypeKind::FnPointer(signature) => {
                for arg in &signature.arguments {
                    self.emit_definition(arg.ty)?;
                }
                self.emit_definition(signature.rval)?;
                let params = signature
                    .arguments
                    .iter()
                    .map(|x| Ok(format!("{}: {}", pascal_identifier(&x.name), self.type_name(x.ty)?)))
                    .collect::<Result<Vec<_>, DelphiError>>()?
                    .join("; ");
                for (target, define) in [(Target::X64, "CPUX64"), (Target::X86, "CPUX86")] {
                    let result = self.return_type(signature.rval, target)?;
                    let declaration = if result == "Void" {
                        format!("procedure({params})")
                    } else {
                        format!("function({params}): {result}")
                    };
                    self.definitions
                        .push(format!("{{$IFDEF {define}}}\n  {} = {}; cdecl;\n{{$ENDIF}}\n", pascal_identifier(&ty.name), declaration));
                }
            }
            TypeKind::Opaque => self.definitions.push(format!("  P{} = type Pointer;\n", pascal_identifier(&ty.name))),
            TypeKind::ReadPointer(inner) | TypeKind::ReadWritePointer(inner) => {
                self.emit_definition(*inner)?;
                let alias = self.type_name(id)?;
                let inner_name = self.type_name(*inner)?;
                if alias != "Pointer" && !alias.starts_with("P") {
                    return Err(DelphiError::UnsupportedType(ty.name.clone()));
                }
                if alias.starts_with("PRust_") && self.pointer_aliases.insert(alias.clone()) {
                    self.definitions.push(format!("  {alias} = ^{inner_name};\n"));
                }
            }
            TypeKind::Service => self.definitions.push(format!("  P{} = type Pointer;\n", pascal_identifier(&ty.name))),
            TypeKind::WireOnly(interoptopus::lang::types::WireOnly::Option(inner)) => {
                self.emit_definition(*inner)?;
                let value = self.wire_public_type_name(*inner)?;
                self.definitions
                    .push(format!("  {} = record\n    HasValue: Boolean;\n    Value: {value};\n  end;\n", self.option_type_name(*inner)?));
            }
            TypeKind::Primitive(_) | TypeKind::WireOnly(_) => {}
        }
        Ok(())
    }

    fn pattern_definition(&mut self, id: TypeId, name: &str, pattern: &TypePattern) -> Result<Option<String>, DelphiError> {
        let identifier = if matches!(pattern, TypePattern::Result(_, _)) {
            self.type_name(id)?
        } else {
            pattern_identifier(name, pattern)
        };
        let result = match pattern {
            TypePattern::Slice(element) | TypePattern::SliceMut(element) => {
                self.emit_definition(*element)?;
                let name = self.type_name(*element)?;
                let alias = format!("PRust_{}", name.trim_start_matches('&'));
                if self.pointer_aliases.insert(alias.clone()) {
                    self.definitions.push(format!("  {alias} = ^{name};\n"));
                }
                Some(format!("  {identifier} = record\n    Data: {alias};\n    Len: UInt64;\n  end;\n"))
            }
            TypePattern::Result(ok, error) => {
                self.emit_definition(*ok)?;
                self.emit_definition(*error)?;
                Some(self.payload_record(&identifier, "Cardinal", 4, &[("OkValue".to_string(), *ok), ("ErrValue".to_string(), *error)], false)?)
            }
            TypePattern::Option(value) => {
                self.emit_definition(*value)?;
                Some(self.payload_record(&identifier, "Cardinal", 4, &[("Value".to_string(), *value)], false)?)
            }
            TypePattern::Vec(_element) => Some(format!("  {} = record\n    Data: Pointer;\n    Len: UInt64;\n    Capacity: UInt64;\n  end;\n", identifier)),
            TypePattern::Wire(_value) => Some(format!("  {} = record\n    Data: Pointer;\n    Len: Integer;\n    Capacity: Integer;\n  end;\n", identifier)),
            TypePattern::NamedCallback(signature) => {
                for arg in &signature.arguments {
                    self.emit_definition(arg.ty)?;
                }
                self.emit_definition(signature.rval)?;
                let mut method_params = signature.arguments.iter().map(|a| self.public_argument(a)).collect::<Result<Vec<_>, _>>()?;
                method_params.push("Data: Pointer".to_string());
                let method_params = method_params.join("; ");
                let mut raw_params = signature.arguments.iter().map(|a| self.argument(a)).collect::<Result<Vec<_>, _>>()?;
                raw_params.push("RustContext: Pointer".to_string());
                let raw_params = raw_params.join("; ");
                let mut definition = String::new();
                let method_result = self.public_type_name(signature.rval)?;
                let method = if method_result == "Void" {
                    format!("procedure({method_params}) of object")
                } else {
                    format!("function({method_params}): {method_result} of object")
                };
                writeln!(definition, "  {identifier}Method = {method};").unwrap();
                for (target, define) in [(Target::X64, "CPUX64"), (Target::X86, "CPUX86")] {
                    let rval = self.return_type(signature.rval, target)?;
                    let callback = if rval == "Void" {
                        format!("procedure({raw_params}); cdecl")
                    } else {
                        format!("function({raw_params}): {rval}; cdecl")
                    };
                    writeln!(definition, "{{$IFDEF {define}}}\n  {identifier}Function = {callback};\n{{$ENDIF}}").unwrap();
                }
                writeln!(definition, "  {identifier}Destructor = procedure(RustContext: Pointer); cdecl;\n  {identifier} = record\n    Callback: {identifier}Function;\n    Data: Pointer;\n    &Destructor: {identifier}Destructor;\n  end;").unwrap();
                Some(definition)
            }
            TypePattern::CStrPointer | TypePattern::Bool | TypePattern::CChar | TypePattern::CVoid | TypePattern::Version => None,
            TypePattern::Utf8String => Some(format!("  {} = record\n    Data: Pointer;\n    Len: UInt64;\n    Capacity: UInt64;\n  end;\n", identifier)),
            TypePattern::TaskHandle | TypePattern::AsyncCallback(_) => {
                return Err(DelphiError::UnsupportedType(name.to_string()));
            }
        };
        Ok(result)
    }

    fn type_name(&self, id: TypeId) -> Result<String, DelphiError> {
        let ty = self.inventory.types.get(&id).ok_or_else(|| DelphiError::MissingType(id.to_string()))?;
        match &ty.kind {
            TypeKind::Primitive(primitive) => Ok(match primitive {
                Primitive::Void => "Void",
                Primitive::Bool => "Boolean",
                Primitive::U8 => "Byte",
                Primitive::U16 => "Word",
                Primitive::U32 => "Cardinal",
                Primitive::U64 => "UInt64",
                Primitive::Usize => "NativeUInt",
                Primitive::I8 => "ShortInt",
                Primitive::I16 => "SmallInt",
                Primitive::I32 => "Integer",
                Primitive::I64 => "Int64",
                Primitive::Isize => "NativeInt",
                Primitive::F32 => "Single",
                Primitive::F64 => "Double",
            }
            .to_string())
            .map(|value| match ty.name.as_str() {
                "Currency" | "TDateTime" | "ByteBool" | "WordBool" | "LongBool" => ty.name.clone(),
                _ => value,
            }),
            TypeKind::ReadPointer(inner) | TypeKind::ReadWritePointer(inner) => {
                let target = self.inventory.types.get(inner).ok_or_else(|| DelphiError::MissingType(inner.to_string()))?;
                if matches!(target.kind, TypeKind::Opaque | TypeKind::Service) || matches!(&target.kind,TypeKind::Struct(d) if matches!(d.repr.layout,Layout::Opaque)) {
                    Ok(format!("P{}", pascal_identifier(&target.name)))
                } else if matches!(target.kind, TypeKind::Primitive(Primitive::Void) | TypeKind::TypePattern(TypePattern::CVoid)) {
                    Ok("Pointer".to_string())
                } else {
                    Ok(format!("PRust_{}", self.type_name(*inner)?.trim_start_matches('&')))
                }
            }
            TypeKind::Opaque | TypeKind::Service => Ok(format!("P{}", pascal_identifier(&ty.name))),
            TypeKind::Struct(_) | TypeKind::Enum(_) | TypeKind::Array(_) | TypeKind::FnPointer(_) => Ok(pascal_identifier(&ty.name)),
            TypeKind::TypePattern(pattern) => match pattern {
                TypePattern::Result(ok, error)
                    if self
                        .inventory
                        .types
                        .values()
                        .filter(|candidate| candidate.name == ty.name && matches!(candidate.kind, TypeKind::TypePattern(TypePattern::Result(_, _))))
                        .count()
                        > 1 =>
                {
                    Ok(format!("Result__{}__{}", pascal_identifier(&self.type_name(*ok)?), pascal_identifier(&self.type_name(*error)?)))
                }
                TypePattern::CStrPointer => Ok("PAnsiChar".to_string()),
                TypePattern::Utf8String => Ok("TRustUtf8String".to_string()),
                TypePattern::Bool => Ok("Boolean".to_string()),
                TypePattern::CChar => Ok("ShortInt".to_string()),
                TypePattern::CVoid => Ok("Byte".to_string()),
                TypePattern::Version => Ok("UInt64".to_string()),
                TypePattern::TaskHandle | TypePattern::AsyncCallback(_) => Err(DelphiError::UnsupportedType(ty.name.clone())),
                _ => Ok(pattern_identifier(&ty.name, pattern)),
            },
            TypeKind::WireOnly(_) => Ok("Pointer".to_string()),
        }
    }

    fn payload_record(&mut self, identifier: &str, tag_name: &str, tag_size: usize, payloads: &[(String, TypeId)], common_offset: bool) -> Result<String, DelphiError> {
        let mut declaration = String::new();
        for target in [Target::X86, Target::X64] {
            let define = if target == Target::X86 { "CPUX86" } else { "CPUX64" };
            let mut alignment = tag_size;
            let mut end = tag_size;
            for (_, id) in payloads {
                let (size, align) = self.type_layout(*id, target)?;
                alignment = alignment.max(align);
                end = end.max(align_up(tag_size, align) + size);
            }
            if common_offset {
                let payload_size = payloads
                    .iter()
                    .map(|(_, id)| self.type_layout(*id, target).map(|x| x.0))
                    .collect::<Result<Vec<_>, _>>()?
                    .into_iter()
                    .max()
                    .unwrap_or(0);
                end = align_up(tag_size, alignment) + payload_size;
            }
            let size = align_up(end, alignment);
            let storage_start = align_up(tag_size, alignment);
            let anchor = match alignment {
                1 => "Byte",
                2 => "Word",
                4 => "Cardinal",
                8 => "UInt64",
                _ => {
                    return Err(DelphiError::UnsupportedType(format!("{identifier} alignment {alignment}")));
                }
            };
            writeln!(declaration, "{{$IFDEF {define}}}\n  {identifier} = record\n    Tag: {tag_name};").unwrap();
            if size > storage_start {
                writeln!(declaration, "    Storage: array[0..{}] of {anchor};", (size - storage_start) / alignment - 1).unwrap();
            } else if alignment > tag_size {
                writeln!(declaration, "    Storage: {anchor};").unwrap();
            }
            for (field, id) in payloads {
                let (ps, pa) = self.type_layout(*id, target)?;
                if ps == 0 {
                    continue;
                }
                let ty = self.type_name(*id)?;
                writeln!(declaration,"    function {field}Address: Pointer;\n    function Get{field}: {ty};\n    procedure Set{field}(const Value_: {ty});\n    property {field}: {ty} read Get{field} write Set{field};").unwrap();
                writeln!(self.bodies,"{{$IFDEF {define}}}\nfunction {identifier}.{field}Address: Pointer;\nbegin\n  Result := Pointer(NativeUInt(@Self) + {});\nend;\nfunction {identifier}.Get{field}: {ty};\nbegin\n  Move({field}Address^, Result, SizeOf(Result));\nend;\nprocedure {identifier}.Set{field}(const Value_: {ty});\nbegin\n  Move(Value_, {field}Address^, SizeOf(Value_));\nend;\n{{$ENDIF}}",if common_offset {align_up(tag_size,alignment)} else {align_up(tag_size,pa)}).unwrap();
            }
            declaration.push_str("  end;\n{$ENDIF}\n");
        }
        Ok(declaration)
    }

    fn type_layout(&self, id: TypeId, target: Target) -> Result<(usize, usize), DelphiError> {
        let mut builder = LayoutBuilder::new(self.inventory, target);
        builder.size_align(id)
    }
}

fn generated_file_header(regeneration_command: Option<&str>) -> String {
    let mut header = "{ Generated by the Interoptopus Delphi backend. Do not edit this file. }\n".to_owned();
    if let Some(command) = regeneration_command {
        let command = command.replace(['\r', '\n', '{', '}'], " ");
        writeln!(header, "{{ Reproducible regeneration command: {command} }}").expect("writing to a string");
    }
    header.push('\n');
    header
}

fn pascal_identifier(name: &str) -> String {
    let mut result = String::new();
    for (index, ch) in name.chars().enumerate() {
        if (ch.is_ascii_alphanumeric() || ch == '_') && !(index == 0 && ch.is_ascii_digit()) {
            result.push(ch);
        } else {
            result.push('_');
        }
    }
    if result.is_empty() {
        result.push_str("RustItem");
    }
    if [
        "absolute",
        "abstract",
        "and",
        "array",
        "as",
        "asm",
        "assembler",
        "automated",
        "begin",
        "break",
        "case",
        "cdecl",
        "class",
        "const",
        "constructor",
        "contains",
        "continue",
        "default",
        "delayed",
        "deprecated",
        "destructor",
        "dispid",
        "dispinterface",
        "div",
        "do",
        "downto",
        "dynamic",
        "else",
        "end",
        "except",
        "experimental",
        "export",
        "exports",
        "external",
        "far",
        "file",
        "final",
        "finalization",
        "finally",
        "for",
        "forward",
        "function",
        "goto",
        "helper",
        "if",
        "implementation",
        "implements",
        "in",
        "index",
        "inherited",
        "initialization",
        "inline",
        "interface",
        "is",
        "label",
        "library",
        "local",
        "message",
        "mod",
        "name",
        "near",
        "nil",
        "nodefault",
        "not",
        "object",
        "of",
        "on",
        "operator",
        "or",
        "out",
        "overload",
        "override",
        "package",
        "packed",
        "pascal",
        "platform",
        "private",
        "protected",
        "public",
        "published",
        "raise",
        "read",
        "readonly",
        "record",
        "reference",
        "register",
        "reintroduce",
        "repeat",
        "requires",
        "resident",
        "resourcestring",
        "safecall",
        "sealed",
        "set",
        "shl",
        "shr",
        "static",
        "stdcall",
        "stored",
        "strict",
        "string",
        "then",
        "threadvar",
        "to",
        "try",
        "type",
        "unit",
        "unsafe",
        "until",
        "uses",
        "var",
        "varargs",
        "virtual",
        "while",
        "winapi",
        "with",
        "write",
        "writeonly",
        "xor",
    ]
    .contains(&result.to_ascii_lowercase().as_str())
    {
        format!("&{result}")
    } else {
        result
    }
}

fn iter_names<'a>(args: impl Iterator<Item = &'a Argument>) -> Vec<String> {
    args.map(|arg| pascal_identifier(&arg.name)).collect()
}

fn delphi_line_endings(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\n', "\r\n")
}

fn pascal_unit_name(name: &str) -> String {
    pascal_identifier(name).trim_start_matches('&').to_string()
}

fn pattern_identifier(name: &str, pattern: &TypePattern) -> String {
    if matches!(pattern, TypePattern::Utf8String) {
        "TRustUtf8String".to_string()
    } else {
        pascal_identifier(name)
    }
}

/// A target-specific record/enum layout manifest.
#[derive(Clone, Debug)]
pub struct LayoutManifest {
    pub target: Target,
    pub entries: Vec<LayoutEntry>,
}

#[derive(Clone, Debug)]
pub struct LayoutEntry {
    pub name: String,
    pub id: String,
    pub pascal_name: String,
    pub procedural: bool,
    pub size: usize,
    pub alignment: usize,
    pub fields: Vec<LayoutField>,
}

#[derive(Clone, Debug)]
pub struct LayoutField {
    pub name: String,
    pub accessor: bool,
    pub transparent: bool,
    pub procedural: bool,
    pub offset: usize,
    pub size: usize,
}

impl LayoutManifest {
    pub fn to_json(&self) -> String {
        let mut out = String::new();
        writeln!(out, "{{\"target\":\"{}\",\"types\":[", if matches!(self.target, Target::X64) { "win64" } else { "win32" }).unwrap();
        for (index, entry) in self.entries.iter().enumerate() {
            if index != 0 {
                out.push(',');
            }
            write!(
                out,
                "{{\"name\":{:?},\"id\":{:?},\"pascal_name\":{:?},\"size\":{},\"alignment\":{},\"enclosing_value_offset\":{},\"enclosing_size\":{},\"fields\":[",
                entry.name,
                entry.id,
                entry.pascal_name,
                entry.size,
                entry.alignment,
                align_up(1, entry.alignment),
                align_up(align_up(1, entry.alignment) + entry.size, entry.alignment)
            )
            .unwrap();
            for (field_index, field) in entry.fields.iter().enumerate() {
                if field_index != 0 {
                    out.push(',');
                }
                write!(out, "{{\"name\":{:?},\"offset\":{},\"size\":{}}}", field.name, field.offset, field.size).unwrap();
            }
            out.push_str("]}");
        }
        out.push_str("]}\n");
        out
    }
}

struct LayoutBuilder<'a> {
    inventory: &'a RustInventory,
    target: Target,
    cache: BTreeMap<TypeId, (usize, usize)>,
    active: HashSet<TypeId>,
}

impl<'a> LayoutBuilder<'a> {
    fn new(inventory: &'a RustInventory, target: Target) -> Self {
        Self { inventory, target, cache: BTreeMap::new(), active: HashSet::new() }
    }

    fn build(&mut self) -> Result<LayoutManifest, DelphiError> {
        let mut entries = Vec::new();
        for (id, ty) in &self.inventory.types {
            if matches!(ty.kind, TypeKind::WireOnly(_) | TypeKind::Opaque | TypeKind::Service | TypeKind::Primitive(Primitive::Void))
                || matches!(&ty.kind,TypeKind::Struct(d) if matches!(d.repr.layout,Layout::Opaque))
                || matches!(&ty.kind, TypeKind::Struct(_) if self.is_wire_semantic_root(*id))
            {
                continue;
            }
            if let TypeKind::Struct(def) = &ty.kind {
                let (size, alignment, fields) = self.struct_layout(def)?;
                entries.push(LayoutEntry {
                    name: ty.name.clone(),
                    id: id.to_string(),
                    pascal_name: UnitWriter::new(&DelphiConfig::default(), self.inventory, 0).type_name(*id)?,
                    procedural: is_procedural_type(self.inventory, *id)?,
                    size,
                    alignment,
                    fields,
                });
            } else if let TypeKind::Enum(def) = &ty.kind {
                let (size, alignment) = self.enum_layout(def)?;
                entries.push(LayoutEntry {
                    name: ty.name.clone(),
                    id: id.to_string(),
                    pascal_name: UnitWriter::new(&DelphiConfig::default(), self.inventory, 0).type_name(*id)?,
                    procedural: is_procedural_type(self.inventory, *id)?,
                    size,
                    alignment,
                    fields: self.enum_fields(def)?,
                });
            } else if let TypeKind::TypePattern(pattern) = &ty.kind {
                let (size, alignment) = self.size_align(*id)?;
                entries.push(LayoutEntry {
                    name: ty.name.clone(),
                    id: id.to_string(),
                    pascal_name: UnitWriter::new(&DelphiConfig::default(), self.inventory, 0).type_name(*id)?,
                    procedural: is_procedural_type(self.inventory, *id)?,
                    size,
                    alignment,
                    fields: self.pattern_fields(pattern)?,
                });
            } else {
                let (size, alignment) = self.size_align(*id)?;
                entries.push(LayoutEntry {
                    name: ty.name.clone(),
                    id: id.to_string(),
                    pascal_name: UnitWriter::new(&DelphiConfig::default(), self.inventory, 0).type_name(*id)?,
                    procedural: is_procedural_type(self.inventory, *id)?,
                    size,
                    alignment,
                    fields: Vec::new(),
                });
            }
            let _ = id;
        }
        entries.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(LayoutManifest { target: self.target, entries })
    }

    fn size_align(&mut self, id: TypeId) -> Result<(usize, usize), DelphiError> {
        if let Some(value) = self.cache.get(&id) {
            return Ok(*value);
        }
        if !self.active.insert(id) {
            return Ok((self.target.pointer_size(), self.target.pointer_size()));
        }
        let ty = self.inventory.types.get(&id).ok_or_else(|| DelphiError::MissingType(id.to_string()))?;
        let result = match &ty.kind {
            TypeKind::Primitive(p) => primitive_layout(*p, self.target),
            TypeKind::ReadPointer(_) | TypeKind::ReadWritePointer(_) | TypeKind::Opaque | TypeKind::Service | TypeKind::FnPointer(_) => {
                (self.target.pointer_size(), self.target.pointer_size())
            }
            TypeKind::Array(array) => {
                let (size, align) = self.size_align(array.ty)?;
                (size * array.len, align)
            }
            TypeKind::Struct(def) => {
                let (size, align, _) = self.struct_layout(def)?;
                (size, align)
            }
            TypeKind::Enum(def) => self.enum_layout(def)?,
            TypeKind::TypePattern(pattern) => pattern_layout(pattern, self.target, &mut |x| self.size_align(x))?,
            TypeKind::WireOnly(_) => (0, 1),
        };
        self.active.remove(&id);
        self.cache.insert(id, result);
        Ok(result)
    }

    fn is_wire_semantic_root(&self, id: TypeId) -> bool {
        let is_root = self
            .inventory
            .types
            .values()
            .any(|ty| matches!(&ty.kind, TypeKind::TypePattern(TypePattern::Wire(inner)) if *inner == id));
        if !is_root {
            return false;
        }
        let Some(ty) = self.inventory.types.get(&id) else {
            return false;
        };
        let TypeKind::Struct(def) = &ty.kind else {
            return false;
        };
        def.fields.iter().any(|field| self.contains_wire_value(field.ty, &mut HashSet::new()))
    }

    fn contains_wire_value(&self, id: TypeId, active: &mut HashSet<TypeId>) -> bool {
        if !active.insert(id) {
            return false;
        }
        let Some(ty) = self.inventory.types.get(&id) else {
            return false;
        };
        match &ty.kind {
            TypeKind::WireOnly(_) => true,
            TypeKind::TypePattern(TypePattern::Utf8String | TypePattern::Vec(_) | TypePattern::Slice(_) | TypePattern::SliceMut(_) | TypePattern::Wire(_)) => true,
            TypeKind::Struct(def) => def.fields.iter().any(|field| self.contains_wire_value(field.ty, active)),
            _ => false,
        }
    }

    fn struct_layout(&mut self, def: &Struct) -> Result<(usize, usize, Vec<LayoutField>), DelphiError> {
        if matches!(def.repr.layout, Layout::Transparent) {
            let mut non_zero = None;
            for field in &def.fields {
                let (size, _) = self.size_align(field.ty)?;
                if size != 0 && non_zero.is_none() {
                    non_zero = Some(field);
                }
            }
            if let Some(field) = non_zero.or_else(|| def.fields.first()) {
                let (size, mut alignment) = self.size_align(field.ty)?;
                if let Some(explicit) = def.repr.alignment {
                    alignment = alignment.max(explicit);
                }
                return Ok((
                    align_up(size, alignment),
                    alignment,
                    vec![LayoutField {
                        name: field.name.clone(),
                        accessor: false,
                        transparent: true,
                        procedural: is_procedural_type(self.inventory, field.ty)?,
                        offset: 0,
                        size,
                    }],
                ));
            }
            return Ok((0, def.repr.alignment.unwrap_or(1), Vec::new()));
        }
        let packed = matches!(def.repr.layout, Layout::Packed);
        let mut offset = 0;
        let mut alignment = 1;
        let mut fields = Vec::new();
        for field in &def.fields {
            let (size, field_align) = self.size_align(field.ty)?;
            let used_align = if packed { 1 } else { field_align };
            offset = align_up(offset, used_align);
            fields.push(LayoutField {
                name: field.name.clone(),
                accessor: false,
                transparent: false,
                procedural: is_procedural_type(self.inventory, field.ty)?,
                offset,
                size,
            });
            offset += size;
            alignment = alignment.max(used_align);
        }
        if let Some(explicit) = def.repr.alignment {
            alignment = alignment.max(explicit);
        }
        Ok((align_up(offset, alignment), alignment, fields))
    }

    fn enum_layout(&mut self, def: &Enum) -> Result<(usize, usize), DelphiError> {
        let (_, tag_size) = enum_tag(def.repr.layout);
        let mut size = tag_size;
        let mut alignment = tag_size;
        for variant in &def.variants {
            if let VariantKind::Tuple(id) = variant.kind {
                let (ps, pa) = self.size_align(id)?;
                alignment = alignment.max(pa);
                size = size.max(align_up(tag_size, pa) + ps);
            }
        }
        if matches!(def.repr.layout, Layout::C) {
            let mut payload = 0;
            for v in &def.variants {
                if let VariantKind::Tuple(id) = v.kind {
                    payload = payload.max(self.size_align(id)?.0);
                }
            }
            size = align_up(tag_size, alignment) + payload;
        }
        Ok((align_up(size, alignment), alignment))
    }
    fn enum_fields(&mut self, def: &Enum) -> Result<Vec<LayoutField>, DelphiError> {
        if !def.variants.iter().any(|v| matches!(v.kind, VariantKind::Tuple(_))) {
            return Ok(Vec::new());
        }
        let (_, tag_size) = enum_tag(def.repr.layout);
        let mut fields = vec![LayoutField { name: "Tag".into(), accessor: false, transparent: false, procedural: false, offset: 0, size: tag_size }];
        let common_align = self.enum_layout(def)?.1;
        for v in &def.variants {
            if let VariantKind::Tuple(id) = v.kind {
                let (size, align) = self.size_align(id)?;
                if size > 0 {
                    fields.push(LayoutField {
                        name: pascal_identifier(&format!("{}Value", v.name)),
                        accessor: true,
                        transparent: false,
                        procedural: false,
                        offset: align_up(tag_size, if matches!(def.repr.layout, Layout::C) { common_align } else { align }),
                        size,
                    });
                }
            }
        }
        Ok(fields)
    }

    fn pattern_fields(&mut self, pattern: &TypePattern) -> Result<Vec<LayoutField>, DelphiError> {
        let pointer = self.target.pointer_size();
        let field = |name: &str, offset: usize, size: usize| LayoutField {
            name: name.to_string(),
            accessor: name == "Value" || name == "OkValue" || name == "ErrValue",
            transparent: false,
            procedural: name == "Callback" || name == "Destructor",
            offset,
            size,
        };
        Ok(match pattern {
            TypePattern::Slice(id) | TypePattern::SliceMut(id) => {
                let _ = self.size_align(*id)?;
                vec![field("Data", 0, pointer), field("Len", 8, 8)]
            }
            TypePattern::Vec(id) => {
                let _ = self.size_align(*id)?;
                vec![field("Data", 0, pointer), field("Len", 8, 8), field("Capacity", 16, 8)]
            }
            TypePattern::Utf8String => vec![field("Data", 0, pointer), field("Len", 8, 8), field("Capacity", 16, 8)],
            TypePattern::Wire(_) => vec![field("Data", 0, pointer), field("Len", pointer, 4), field("Capacity", pointer + 4, 4)],
            TypePattern::Option(id) => {
                let (size, _) = self.size_align(*id)?;
                vec![field("Tag", 0, 4), field("Value", align_up(4, self.size_align(*id)?.1), size)]
            }
            TypePattern::Result(ok, error) => {
                let mut fields = vec![field("Tag", 0, 4)];
                for (name, id) in [("OkValue", ok), ("ErrValue", error)] {
                    let (size, align) = self.size_align(*id)?;
                    if size > 0 {
                        fields.push(field(name, align_up(4, align), size));
                    }
                }
                fields
            }
            TypePattern::NamedCallback(_) => vec![
                field("Callback", 0, pointer),
                field("Data", pointer, pointer),
                field("Destructor", pointer * 2, pointer),
            ],
            TypePattern::CStrPointer
            | TypePattern::Bool
            | TypePattern::CChar
            | TypePattern::CVoid
            | TypePattern::Version
            | TypePattern::TaskHandle
            | TypePattern::AsyncCallback(_) => Vec::new(),
        })
    }
}

fn is_procedural_type(inventory: &RustInventory, id: TypeId) -> Result<bool, DelphiError> {
    let ty = inventory.types.get(&id).ok_or_else(|| DelphiError::MissingType(id.to_string()))?;
    match &ty.kind {
        TypeKind::FnPointer(_) => Ok(true),
        TypeKind::Struct(def) if matches!(def.repr.layout, Layout::Transparent) => {
            for field in &def.fields {
                if is_procedural_type(inventory, field.ty)? {
                    return Ok(true);
                }
            }
            Ok(false)
        }
        _ => Ok(false),
    }
}

fn record_operators_supported(inventory: &RustInventory, id: TypeId, active: &mut HashSet<TypeId>) -> bool {
    if !active.insert(id) {
        return false;
    }
    let Some(ty) = inventory.types.get(&id) else {
        active.remove(&id);
        return false;
    };
    let supported = match &ty.kind {
        TypeKind::Primitive(_) | TypeKind::Enum(_) | TypeKind::ReadPointer(_) | TypeKind::ReadWritePointer(_) | TypeKind::Opaque | TypeKind::Service => true,
        TypeKind::Struct(def) => def.fields.iter().all(|field| record_operators_supported(inventory, field.ty, active)),
        TypeKind::TypePattern(TypePattern::Bool | TypePattern::CChar | TypePattern::CVoid | TypePattern::CStrPointer | TypePattern::Version) => true,
        _ => false,
    };
    active.remove(&id);
    supported
}

fn primitive_layout(primitive: Primitive, target: Target) -> (usize, usize) {
    match primitive {
        Primitive::Void => (0, 1),
        Primitive::Bool | Primitive::U8 | Primitive::I8 => (1, 1),
        Primitive::U16 | Primitive::I16 => (2, 2),
        Primitive::U32 | Primitive::I32 | Primitive::F32 => (4, 4),
        Primitive::U64 | Primitive::I64 | Primitive::F64 => (8, 8),
        Primitive::Usize | Primitive::Isize => {
            let width = target.pointer_size();
            (width, width)
        }
    }
}

fn enum_tag(layout: Layout) -> (&'static str, usize) {
    match layout {
        Layout::Primitive(Primitive::U8) => ("Byte", 1),
        Layout::Primitive(Primitive::I8) => ("ShortInt", 1),
        Layout::Primitive(Primitive::U16) => ("Word", 2),
        Layout::Primitive(Primitive::I16) => ("SmallInt", 2),
        Layout::Primitive(Primitive::U32) => ("Cardinal", 4),
        Layout::Primitive(Primitive::I32) => ("Integer", 4),
        Layout::Primitive(Primitive::U64) => ("UInt64", 8),
        Layout::Primitive(Primitive::I64) => ("Int64", 8),
        _ => ("Cardinal", 4),
    }
}

fn pattern_layout(pattern: &TypePattern, target: Target, size_of: &mut impl FnMut(TypeId) -> Result<(usize, usize), DelphiError>) -> Result<(usize, usize), DelphiError> {
    let pointer = target.pointer_size();
    Ok(match pattern {
        TypePattern::Slice(_) | TypePattern::SliceMut(_) => (align_up(8 + 8, 8), 8),
        TypePattern::Vec(_) | TypePattern::Utf8String => (align_up(8 + 16, 8), 8),
        TypePattern::Wire(_) => (align_up(pointer + 8, pointer), pointer),
        TypePattern::Option(id) => {
            let (size, align) = size_of(*id)?;
            let align = align.max(4);
            (align_up(align_up(4, align) + size, align), align)
        }
        TypePattern::Result(ok, error) => {
            let (a, aa) = size_of(*ok)?;
            let (b, ba) = size_of(*error)?;
            let align = aa.max(ba).max(4);
            (align_up((align_up(4, aa) + a).max(align_up(4, ba) + b), align), align)
        }
        TypePattern::NamedCallback(_) => (pointer * 3, pointer),
        TypePattern::CStrPointer => (pointer, pointer),
        TypePattern::CVoid => (1, 1),
        TypePattern::Bool | TypePattern::CChar => (1, 1),
        TypePattern::Version => (8, 8),
        TypePattern::TaskHandle => {
            return Err(DelphiError::UnsupportedType("TaskHandle".to_string()));
        }
        TypePattern::AsyncCallback(_) => {
            return Err(DelphiError::UnsupportedType("AsyncCallback".to_string()));
        }
    })
}

fn align_up(value: usize, alignment: usize) -> usize {
    if alignment <= 1 { value } else { (value + alignment - 1) & !(alignment - 1) }
}

/// Emit a small Delphi host which prints `SizeOf` measurements for every
/// generated record. The proof driver compares these lines with the target
/// manifest and reports the type name on the first mismatch.
pub fn generate_layout_check_program(unit_name: &str, x86: &LayoutManifest, x64: &LayoutManifest) -> String {
    let mut out = String::new();
    writeln!(out, "program RustLayoutCheck;\n{{$APPTYPE CONSOLE}}\nuses System.SysUtils, {};\n\ntype", pascal_unit_name(unit_name)).unwrap();
    let entries = if matches!(x64.target, Target::X64) { &x64.entries } else { &x86.entries };
    for (i, entry) in entries.iter().enumerate() {
        writeln!(out, "  TLayoutProbe_{i} = record Prefix: Byte; Value: {}; end;", entry.pascal_name).unwrap();
    }
    out.push_str("\nvar\n");
    for (i, _) in entries.iter().enumerate() {
        writeln!(out, "  Probe_{i}: TLayoutProbe_{i};").unwrap();
    }
    out.push_str("\nbegin\n  Writeln('LAYOUT target=', SizeOf(Pointer) * 8);\n");
    for (i, entry) in entries.iter().enumerate() {
        let id = &entry.pascal_name;
        let key = format!("{}#{}", entry.name, entry.id);
        let value_address = if entry.procedural {
            format!("@@Probe_{i}.Value")
        } else {
            format!("@Probe_{i}.Value")
        };
        writeln!(out, "  Writeln('LAYOUT {key} size=', SizeOf({id}));").unwrap();
        writeln!(out, "  Writeln('LAYOUT {key} alignment=', NativeUInt({value_address}) - NativeUInt(@Probe_{i}));").unwrap();
        writeln!(out, "  Writeln('LAYOUT {key} enclosing_size=', SizeOf(TLayoutProbe_{i}));").unwrap();
        for field in &entry.fields {
            let field_id = pascal_identifier(&field.name);
            let address = if field.transparent {
                if field.procedural {
                    format!("@@Probe_{i}.Value")
                } else {
                    format!("@Probe_{i}.Value")
                }
            } else if field.accessor {
                format!("Probe_{i}.Value.{field_id}Address")
            } else if field.procedural {
                format!("@@Probe_{i}.Value.{field_id}")
            } else {
                format!("@Probe_{i}.Value.{field_id}")
            };
            writeln!(out, "  Writeln('LAYOUT {key}.{} offset=', NativeUInt({address}) - NativeUInt({value_address}));", field.name).unwrap();
        }
    }
    out.push_str("end.\n");
    delphi_line_endings(&out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use interoptopus::{builtins_string, builtins_vec, builtins_wire, callback, ffi, function, guard, service};

    macro_rules! scalar_panic_boundary_probes {
        ($($name:ident: $value_type:ty),* $(,)?) => {
            $(
                #[interoptopus_delphi_types::ffi]
                pub fn $name(
                    input: $value_type,
                    result_out: *mut $value_type,
                    buffer: *mut u8,
                    capacity: u32,
                    written: *mut u32,
                    required_out: *mut u64,
                ) -> u32 {
                    let _ = (input, result_out, buffer, capacity, written, required_out);
                    0
                }
            )*

            fn scalar_panic_boundary_inventory() -> RustInventory {
                inventory()
                $(.register(function!($name)))*
                    .validate()
            }

            const SCALAR_PANIC_BOUNDARY_NAMES: &[&str] = &[$(stringify!($name)),*];
        };
    }

    scalar_panic_boundary_probes! {
        scalar_boundary_bool: bool,
        scalar_boundary_u8: u8,
        scalar_boundary_u16: u16,
        scalar_boundary_u32: u32,
        scalar_boundary_u64: u64,
        scalar_boundary_usize: usize,
        scalar_boundary_i8: i8,
        scalar_boundary_i16: i16,
        scalar_boundary_i32: i32,
        scalar_boundary_i64: i64,
        scalar_boundary_isize: isize,
        scalar_boundary_f32: f32,
        scalar_boundary_f64: f64,
    }

    #[ffi]
    pub fn panic_boundary_exception_shadow_probe(
        #[allow(non_snake_case)] Exception: ffi::String,
        result_out: *mut i32,
        buffer: *mut u8,
        capacity: u32,
        written: *mut u32,
        required_out: *mut u64,
    ) -> u32 {
        let _ = (Exception, result_out, buffer, capacity, written, required_out);
        0
    }

    #[ffi]
    pub fn panic_boundary_i64_type_probe(input: i64) -> i64 {
        input
    }

    #[ffi]
    pub fn panic_boundary_probe(input: i32, result_out: *mut i32, buffer: *mut u8, capacity: u32, written: *mut u32, required_out: *mut u64) -> u32 {
        let _ = (input, result_out, buffer, capacity, written, required_out);
        0
    }

    #[ffi]
    pub fn panic_boundary_zero_probe(result_out: *mut i32, buffer: *mut u8, capacity: u32, written: *mut u32, required_out: *mut u64) -> u32 {
        let _ = (result_out, buffer, capacity, written, required_out);
        0
    }

    #[ffi]
    pub fn panic_boundary_many_probe(
        first: i32,
        second: i32,
        third: i32,
        fourth: i32,
        fifth: i32,
        result_out: *mut i32,
        buffer: *mut u8,
        capacity: u32,
        written: *mut u32,
        required_out: *mut u64,
    ) -> u32 {
        let _ = (first, second, third, fourth, fifth, result_out, buffer, capacity, written, required_out);
        0
    }

    #[ffi]
    pub fn panic_boundary_unsigned_probe(input: u32, result_out: *mut i32, buffer: *mut u8, capacity: u32, written: *mut u32, required_out: *mut u64) -> u32 {
        let _ = (input, result_out, buffer, capacity, written, required_out);
        0
    }

    #[ffi]
    pub fn panic_boundary_mixed_probe(
        first: i32,
        second: u32,
        third: i32,
        fourth: u32,
        fifth: i32,
        result_out: *mut i32,
        buffer: *mut u8,
        capacity: u32,
        written: *mut u32,
        required_out: *mut u64,
    ) -> u32 {
        let _ = (first, second, third, fourth, fifth, result_out, buffer, capacity, written, required_out);
        0
    }

    #[ffi]
    pub fn panic_boundary_unit_zero_probe(buffer: *mut u8, capacity: u32, written: *mut u32, required_out: *mut u64) -> u32 {
        let _ = (buffer, capacity, written, required_out);
        0
    }

    #[ffi]
    pub fn panic_boundary_unit_many_probe(first: i32, second: i32, buffer: *mut u8, capacity: u32, written: *mut u32, required_out: *mut u64) -> u32 {
        let _ = (first, second, buffer, capacity, written, required_out);
        0
    }

    #[ffi]
    pub fn panic_boundary_unit_unsigned_probe(input: u32, buffer: *mut u8, capacity: u32, written: *mut u32, required_out: *mut u64) -> u32 {
        let _ = (input, buffer, capacity, written, required_out);
        0
    }

    #[ffi]
    pub fn panic_boundary_unit_mixed_probe(
        first: i32,
        second: u32,
        third: i32,
        fourth: u32,
        fifth: i32,
        buffer: *mut u8,
        capacity: u32,
        written: *mut u32,
        required_out: *mut u64,
    ) -> u32 {
        let _ = (first, second, third, fourth, fifth, buffer, capacity, written, required_out);
        0
    }

    #[ffi]
    pub fn token_service_create_probe(mode: i32, result_out: *mut i32, buffer: *mut u8, capacity: u32, written: *mut u32, required_out: *mut u64) -> u32 {
        let _ = (mode, result_out, buffer, capacity, written, required_out);
        0
    }

    #[ffi]
    pub fn token_service_call_probe(token: i32, mode: i32, result_out: *mut i32, buffer: *mut u8, capacity: u32, written: *mut u32, required_out: *mut u64) -> u32 {
        let _ = (token, mode, result_out, buffer, capacity, written, required_out);
        0
    }

    #[ffi]
    pub fn token_service_dispose_probe(token: i32, result_out: *mut i32, buffer: *mut u8, capacity: u32, written: *mut u32, required_out: *mut u64) -> u32 {
        let _ = (token, result_out, buffer, capacity, written, required_out);
        0
    }

    #[ffi]
    pub fn token_service_unit_probe(mode: i32, buffer: *mut u8, capacity: u32, written: *mut u32, required_out: *mut u64) -> u32 {
        let _ = (mode, buffer, capacity, written, required_out);
        0
    }

    #[ffi]
    pub fn token_service_two_input_probe(
        first: i32,
        second: i32,
        result_out: *mut i32,
        buffer: *mut u8,
        capacity: u32,
        written: *mut u32,
        required_out: *mut u64,
    ) -> u32 {
        let _ = (first, second, result_out, buffer, capacity, written, required_out);
        0
    }

    #[ffi]
    pub fn panic_boundary_unit_void_raw_probe(buffer: *mut u8, capacity: u32, written: *mut u32, required_out: *mut u64) {
        let _ = (buffer, capacity, written, required_out);
    }

    #[ffi]
    fn panic_boundary_probe_panic_raw() {}

    #[ffi]
    pub struct EDelphiRustPanic {
        code: u32,
    }

    #[ffi]
    pub struct PanicBoundaryRawCollision {
        code: u32,
    }

    fn panic_boundary_inventory() -> RustInventory {
        inventory().register(function!(panic_boundary_probe)).validate()
    }

    fn panic_boundary_service_inventory() -> RustInventory {
        inventory()
            .register(service!(PanicBoundaryServiceProbe))
            .register(function!(panic_boundary_probe))
            .validate()
    }

    fn duplicate_service_result_inventory() -> RustInventory {
        panic_boundary_service_inventory().register(service!(PanicBoundaryAliasService)).validate()
    }

    fn panic_boundary_service_config() -> DelphiConfig {
        DelphiConfig { x86_guard: Some(0x1234), panic_boundary_services: vec!["PanicBoundaryServiceProbe".into()], ..DelphiConfig::default() }
    }

    fn token_service_config() -> DelphiConfig {
        DelphiConfig {
            x86_guard: Some(0x1234),
            panic_boundary_functions: vec![
                "token_service_create_probe".into(),
                "token_service_call_probe".into(),
                "token_service_dispose_probe".into(),
            ],
            token_service: Some(TokenService {
                class_name: "TProofTokenService".into(),
                create_function: "token_service_create_probe".into(),
                call_function: "token_service_call_probe".into(),
                dispose_function: "token_service_dispose_probe".into(),
            }),
            ..DelphiConfig::default()
        }
    }

    fn token_service_inventory() -> RustInventory {
        inventory()
            .register(function!(token_service_create_probe))
            .register(function!(token_service_call_probe))
            .register(function!(token_service_dispose_probe))
            .register(function!(token_service_two_input_probe))
            .validate()
    }

    #[ffi]
    fn probe_add(a: i32, b: i32) -> i32 {
        a + b
    }

    fn inventory() -> RustInventory {
        RustInventory::new().register(function!(probe_add)).register(guard!(inventory)).validate()
    }

    #[ffi]
    pub struct WireProbe {
        pub title: String,
        pub values: Vec<i32>,
        pub maybe: Option<String>,
    }

    #[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
    #[ffi]
    pub enum TupleMapKey {
        Empty,
        Value(u32),
    }

    #[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
    #[ffi]
    pub struct RecordMapKey {
        pub code: u32,
    }

    #[derive(Clone)]
    #[ffi]
    pub struct ManagedCollectionRecord {
        pub text: String,
    }

    #[ffi]
    pub fn wire_probe(input: interoptopus::wire::Wire<WireProbe>) -> interoptopus::wire::Wire<WireProbe> {
        input
    }

    fn wire_inventory() -> RustInventory {
        inventory()
            .register(builtins_wire!())
            .register(function!(wire_probe))
            .register(interoptopus::extra_type!(WireProbe))
            .validate()
    }

    #[ffi(service)]
    pub struct TestService {
        input: u32,
    }

    #[ffi]
    impl TestService {
        pub fn create(input: u32) -> ffi::Result<Self, i32> {
            ffi::Ok(Self { input })
        }
        pub fn get_input(&self) -> u32 {
            self.input
        }
    }

    #[ffi(service)]
    pub struct Hello {
        input: u32,
    }

    #[ffi]
    impl Hello {
        pub fn world() -> ffi::Result<Self, i32> {
            ffi::Ok(Self { input: 42 })
        }

        pub fn create(input: u32) -> ffi::Result<Self, i32> {
            ffi::Ok(Self { input })
        }

        pub fn from_input(input: u32) -> ffi::Result<Self, i32> {
            Self::create(input)
        }

        pub fn get_input(&self) -> u32 {
            self.input
        }
    }

    callback!(ServiceCreationCallback(input: u32));

    #[ffi(service)]
    pub struct PanicBoundaryServiceProbe {
        input: u32,
    }

    #[ffi(service)]
    pub struct PanicBoundaryAliasService;

    #[ffi]
    impl PanicBoundaryAliasService {
        pub fn create() -> ffi::Result<Self, i32> {
            ffi::Ok(Self)
        }

        pub fn invoke_callback(&self, callback: ServiceCreationCallback) {
            callback.call(23);
        }
    }

    #[interoptopus_delphi_types::service]
    impl PanicBoundaryServiceProbe {
        pub fn create(input: u32, on_create: ServiceCreationCallback) -> ffi::Result<Self, i32> {
            on_create.call(input);
            ffi::Ok(Self { input })
        }

        pub fn invoke_callback(&self, callback: ServiceCreationCallback) {
            callback.call(self.input);
        }

        pub fn accumulate(&mut self, increment: u32) -> u32 {
            self.input += increment;
            self.input
        }

        pub fn reset(&mut self) {
            self.input = 0;
        }
    }

    #[ffi(service)]
    pub struct CtorRawResultService {
        code: u32,
    }

    #[ffi]
    impl CtorRawResultService {
        pub fn create(raw_result: u32) -> ffi::Result<Self, i64> {
            ffi::Ok(Self { code: raw_result })
        }
        pub fn get_code(&self) -> u32 {
            self.code
        }
    }

    #[ffi(transparent)]
    pub struct TransparentLayoutProbe {
        code: u32,
    }

    #[ffi(service)]
    pub struct CollisionService {
        code: u32,
    }

    #[ffi]
    impl CollisionService {
        pub fn create(code: u32) -> ffi::Result<Self, i32> {
            ffi::Ok(Self { code })
        }
        pub fn create_other(code: u32) -> ffi::Result<Self, i32> {
            ffi::Ok(Self { code })
        }
        pub fn clear(&self) {}
        pub fn get_item(&self) -> u32 {
            self.code
        }
        pub fn get_item_(&self) -> u32 {
            self.code
        }
    }

    #[ffi(service)]
    pub struct MemberCollisionService {
        code: u32,
    }

    #[ffi]
    impl MemberCollisionService {
        pub fn create(code: u32) -> ffi::Result<Self, i32> {
            ffi::Ok(Self { code })
        }
        pub fn clear(&self) {}
        pub fn get_item(&self) -> u32 {
            self.code
        }
        pub fn get_item_(&self) -> u32 {
            self.code
        }
    }

    #[ffi]
    pub struct TGlobalCollisionService {
        code: u32,
    }

    #[ffi(service)]
    pub struct GlobalCollisionService;

    #[ffi]
    impl GlobalCollisionService {
        pub fn create() -> ffi::Result<Self, i32> {
            ffi::Ok(Self)
        }
    }

    #[ffi]
    pub fn managed_raw_result_collision(raw_result: ffi::String) -> ffi::String {
        raw_result
    }

    #[test]
    fn rejects_managed_collection_elements_but_accepts_scalar_collections() {
        let scalar = inventory().register(builtins_vec!(i32)).validate();
        generate_unit(&scalar, DelphiConfig { x86_guard: Some(0x1234), ..DelphiConfig::default() }).expect("scalar collection remains supported");

        let string_vec = inventory().register(builtins_vec!(ffi::String)).validate();
        let error = generate_unit(&string_vec, DelphiConfig { x86_guard: Some(0x1234), ..DelphiConfig::default() }).expect_err("Vec<String> must be rejected");
        assert!(error.to_string().contains("managed collection element in Vec<String>"), "unexpected error: {error}");

        let nested_record = inventory()
            .register(builtins_vec!(ManagedCollectionRecord))
            .register(interoptopus::extra_type!(ManagedCollectionRecord))
            .validate();
        let error = generate_unit(&nested_record, DelphiConfig { x86_guard: Some(0x1234), ..DelphiConfig::default() }).expect_err("Vec<managed record> must be rejected");
        assert!(error.to_string().contains("managed collection element in Vec<ManagedCollectionRecord>"), "unexpected error: {error}");
    }

    #[test]
    fn emits_deterministic_regeneration_header() {
        let config = DelphiConfig {
            unit_name: "HeaderProbe".to_string(),
            regeneration_command: Some("cargo run -p delphi-proof-runner -- win64".to_string()),
            x86_guard: Some(0x1234),
            ..DelphiConfig::default()
        };
        let first = generate_unit(&inventory(), config.clone()).expect("first generation");
        let second = generate_unit(&inventory(), config).expect("second generation");
        assert_eq!(first.unit.lines().take(2).collect::<Vec<_>>(), second.unit.lines().take(2).collect::<Vec<_>>());
        assert!(first
            .unit
            .starts_with(&delphi_line_endings("{ Generated by the Interoptopus Delphi backend. Do not edit this file. }\n{ Reproducible regeneration command: cargo run -p delphi-proof-runner -- win64 }\n\nunit HeaderProbe;")));
    }

    #[test]
    fn default_header_does_not_invent_a_regeneration_command() {
        let unit = generate_unit(&inventory(), DelphiConfig { x86_guard: Some(0x1234), ..DelphiConfig::default() })
            .expect("default generation")
            .unit;
        assert!(unit.starts_with("{ Generated by the Interoptopus Delphi backend. Do not edit this file. }\r\n\r\nunit "));
        assert!(!unit.contains("Reproducible regeneration command:"));
        let header = generated_file_header(Some("cargo run\n{injected}"));
        assert!(header.contains("command: cargo run  injected  }"));
        assert_eq!(header.lines().count(), 3);
    }

    #[test]
    fn emits_optional_native_declarations_in_interface_only() {
        let declaration = "function NativeFloor(x: Double): Double; cdecl; external 'ucrtbase.dll' name 'floor';";
        let generated = DelphiBackend::new(DelphiConfig { x86_guard: Some(0x1234), ..DelphiConfig::default() })
            .with_native_declarations(format!("{declaration}\r\n"))
            .generate(&inventory())
            .expect("generation with extra native declaration");
        let implementation = generated.unit.find("\r\nimplementation\r\n").unwrap();
        let declaration_position = generated.unit.find(declaration).unwrap();
        assert!(declaration_position < implementation);

        let default_config = DelphiConfig { x86_guard: Some(0x1234), ..DelphiConfig::default() };
        let default = generate_unit(&inventory(), default_config.clone()).expect("generation without extra native declarations");
        let default_again = DelphiBackend::new(default_config)
            .generate(&inventory())
            .expect("default backend generation after opt-in backend");
        assert_eq!(default.unit, default_again.unit);
        assert!(!default.unit.contains("NativeFloor"));
    }

    #[test]
    fn propagates_missing_transparent_layout_type() {
        let mut inv = inventory();
        let _ = inv.register(interoptopus::extra_type!(TransparentLayoutProbe));
        let id = *inv
            .types
            .iter()
            .find(|(_, ty)| ty.name == "TransparentLayoutProbe")
            .map(|(id, _)| id)
            .expect("transparent type");
        let missing = TypeId::new(0xD1CE_BAAD_1234_5678_9ABC_DEF0_0000_0001);
        let ty = inv.types.get_mut(&id).expect("transparent type entry");
        let TypeKind::Struct(def) = &mut ty.kind else {
            panic!("transparent fixture is not a struct");
        };
        def.fields.push(interoptopus::lang::types::Field::new("missing", missing));
        let def = match &inv.types.get(&id).expect("transparent type").kind {
            TypeKind::Struct(def) => def.clone(),
            _ => unreachable!(),
        };
        let mut layout = LayoutBuilder::new(&inv, Target::X64);
        let layout_error = layout.struct_layout(&def).expect_err("transparent layout must propagate missing field");
        assert!(layout_error.to_string().contains(&missing.to_string()));
        let config = DelphiConfig { x86_guard: Some(0x1234), ..DelphiConfig::default() };
        let mut writer = UnitWriter::new(&config, &inv, 0);
        let writer_error = writer.emit_definition(id).expect_err("definition must propagate missing field");
        assert!(writer_error.to_string().contains(&missing.to_string()));
        let error = generate_unit(&inv, config).expect_err("missing transparent field type");
        assert!(error.to_string().contains(&missing.to_string()));
    }

    #[test]
    fn rejects_missing_service_function_with_specific_error() {
        let mut inv = inventory();
        let _ = inv.register(service!(TestService));
        let service = inv.services.values().next().expect("service").clone();
        inv.functions.remove(&service.destructor);
        let error = generate_unit(&inv, DelphiConfig { x86_guard: Some(0x1234), ..DelphiConfig::default() }).expect_err("missing destructor");
        assert!(matches!(error, DelphiError::MissingFunction(_)), "error: {error:?}");
    }

    #[test]
    fn rejects_service_constructor_raw_result_argument_collision() {
        let mut inv = inventory();
        let _ = inv.register(service!(CtorRawResultService));
        let service = inv.services.values().next().expect("service").clone();
        let ctor = *service.ctors.first().expect("constructor");
        inv.functions.get_mut(&ctor).expect("constructor function").signature.arguments[0].name = "RawResult".to_string();
        let error =
            generate_unit(&inv.validate(), DelphiConfig { x86_guard: Some(0x1234), ..DelphiConfig::default() }).expect_err("service constructor RawResult collision");
        assert!(error.to_string().contains("RawResult"));
    }

    #[test]
    fn rejects_service_global_and_member_name_collisions() {
        let mut global = inventory();
        let _ = global
            .register(service!(GlobalCollisionService))
            .register(interoptopus::extra_type!(TGlobalCollisionService));
        let error = generate_unit(&global, DelphiConfig { x86_guard: Some(0x1234), ..DelphiConfig::default() }).expect_err("service class collision");
        assert!(error.to_string().contains("TGlobalCollisionService"));

        let mut members = inventory();
        let _ = members.register(service!(MemberCollisionService));
        let error = generate_unit(&members, DelphiConfig { x86_guard: Some(0x1234), ..DelphiConfig::default() }).expect_err("service member collision");
        assert!(error.to_string().contains("service member"));
    }

    #[test]
    fn validates_only_emitted_global_names() {
        fn rename_probe(inv: &mut RustInventory, new_name: &str) {
            let id = *inv
                .types
                .iter()
                .find(|(_, ty)| ty.name == "TGlobalCollisionService")
                .map(|(id, _)| id)
                .expect("collision probe");
            inv.types.get_mut(&id).expect("collision probe entry").name = new_name.to_string();
        }

        for case in [
            "callback-error-state",
            "callback-context-pointer",
            "callback-trampoline",
            "wire-helper",
            "wire-option",
            "managed-service-raw",
        ] {
            let mut inv = match case {
                "callback-error-state" | "callback-context-pointer" | "callback-trampoline" => {
                    let mut inv = inventory();
                    let _ = inv
                        .register(interoptopus::extra_type!(StorageCallback))
                        .register(interoptopus::extra_type!(TGlobalCollisionService));
                    inv
                }
                "wire-helper" | "wire-option" => {
                    let mut inv = wire_inventory();
                    let _ = inv.register(interoptopus::extra_type!(TGlobalCollisionService));
                    inv
                }
                "managed-service-raw" => {
                    let mut inv = inventory();
                    let _ = inv
                        .register(service!(TestService))
                        .register(function!(managed_raw_result_collision))
                        .register(interoptopus::extra_type!(TGlobalCollisionService));
                    let managed_result = inv
                        .functions
                        .values()
                        .find(|function| function.name == "managed_raw_result_collision")
                        .expect("managed function")
                        .signature
                        .rval;
                    let service = inv.services.values().next().expect("service").clone();
                    let method_id = *service.methods.first().expect("service method");
                    inv.functions.get_mut(&method_id).expect("service method function").signature.rval = managed_result;
                    inv
                }
                _ => unreachable!(),
            };
            let config = DelphiConfig { x86_guard: Some(0x1234), ..DelphiConfig::default() };
            let expected = match case {
                "callback-error-state" => "TInteroptopusCallbackErrorState".to_string(),
                "callback-context-pointer" => "PStorageCallbackContext".to_string(),
                "callback-trampoline" => "StorageCallbackTrampoline".to_string(),
                "wire-helper" => {
                    let wire_id = *inv.types.iter().find(|(_, ty)| ty.name == "WireProbe").map(|(id, _)| id).expect("wire probe");
                    let writer = UnitWriter::new(&config, &inv, 0);
                    format!("{}Size", writer.wire_helper_name(wire_id).expect("wire helper"))
                }
                "wire-option" => {
                    let option_id = *inv
                        .types
                        .iter()
                        .find(|(_, ty)| {
                            matches!(
                                &ty.kind,
                                TypeKind::WireOnly(
                                    interoptopus::lang::types::WireOnly::Option(inner)
                                ) if inv.types.get(inner).is_some_and(|inner| inner.name == "String")
                            )
                        })
                        .map(|(id, _)| id)
                        .expect("wire string option");
                    let expected = UnitWriter::new(&config, &inv, 0).wire_public_type_name(option_id).expect("wire option");
                    assert_eq!(expected, "Option_String");
                    expected
                }
                "managed-service-raw" => {
                    let service = inv.services.values().next().expect("service");
                    let method_id = *service.methods.first().expect("service method");
                    format!("{}_Raw", pascal_identifier(&inv.functions.get(&method_id).expect("service method function").name))
                }
                _ => unreachable!(),
            };
            rename_probe(&mut inv, &expected);
            let error = generate_unit(&inv.validate(), config).expect_err(case);
            assert!(error.to_string().contains(&expected), "{case}: unexpected error: {error}");
        }

        let mut inv = inventory();
        let _ = inv.register(interoptopus::extra_type!(TGlobalCollisionService));
        rename_probe(&mut inv, "TWire_UnreachableAlias");
        generate_unit(&inv.validate(), DelphiConfig { x86_guard: Some(0x1234), ..DelphiConfig::default() }).expect("unreachable TWire alias is legal");
    }

    #[test]
    fn rejects_service_constructor_name_collisions() {
        let mut inv = inventory();
        let _ = inv.register(service!(Hello));
        let service = inv.services.values().next().expect("service");
        let first = service.ctors[0];
        let second = service.ctors[1];
        let name = format!("{}_", inv.functions[&first].name);
        inv.functions.get_mut(&second).expect("constructor").name = name;
        let error = generate_unit(&inv, DelphiConfig { x86_guard: Some(0x1234), ..DelphiConfig::default() }).expect_err("constructor names collide in Delphi");
        assert!(error.to_string().contains("collision"), "{error}");
    }

    #[test]
    fn preserves_service_constructor_names() {
        let generated = generate_unit(&inventory().register(service!(Hello)).validate(), DelphiConfig { x86_guard: Some(0x1234), ..DelphiConfig::default() })
            .expect("named constructors");
        for method in ["World", "Create", "FromInput"] {
            assert!(generated.unit.contains(&format!("class function {method}(")));
            assert!(generated.unit.contains(&format!("class function THello.{method}(")));
        }
        assert!(generated.unit.contains("constructor CreateFromHandle(AHandle: Pointer)"));
        assert!(generated.unit.contains("THello.CreateFromHandle(RawResult.OkValue)"));
    }

    #[test]
    fn pascal_output_is_ready_to_write_without_line_ending_conversion() {
        let generated = DelphiBackend::new(DelphiConfig { x86_guard: Some(0x1234), ..DelphiConfig::default() })
            .with_native_declarations("procedure NativeOne; cdecl; external 'example.dll';\r\nprocedure NativeTwo; cdecl; external 'example.dll';\n")
            .generate(&inventory())
            .expect("Pascal output");
        for text in [&generated.unit, &generated.layout_check_program] {
            let bytes = text.as_bytes();
            assert!(bytes.contains(&b'\n'));
            for (index, byte) in bytes.iter().enumerate() {
                if *byte == b'\n' {
                    assert!(index > 0 && bytes[index - 1] == b'\r');
                }
                if *byte == b'\r' {
                    assert_eq!(bytes.get(index + 1), Some(&b'\n'));
                }
            }
        }
        let directory = std::env::temp_dir().join(format!("interoptopus-delphi-output-{}", std::process::id()));
        assert!(!directory.exists(), "output fixture already exists");
        generated.write_to(&directory).expect("write output");
        assert_eq!(fs::read(directory.join("RustBindings.pas")).expect("unit"), generated.unit.as_bytes());
        assert_eq!(fs::read(directory.join("layout-check.dpr")).expect("layout program"), generated.layout_check_program.as_bytes());
        assert!(directory.starts_with(std::env::temp_dir()));
        fs::remove_dir_all(directory).expect("remove output fixture");
    }

    #[test]
    fn rejects_managed_local_name_collision() {
        let mut inv = inventory();
        let _ = inv.register(function!(managed_raw_result_collision));
        let function = inv
            .functions
            .values_mut()
            .find(|function| function.name == "managed_raw_result_collision")
            .expect("managed collision function");
        function.signature.arguments[0].name = "RawResult".to_string();
        let error = generate_unit(&inv, DelphiConfig { x86_guard: Some(0x1234), ..DelphiConfig::default() }).expect_err("managed RawResult collision");
        assert!(error.to_string().contains("managed_raw_result_collision"));
    }

    #[test]
    fn rejects_tuple_enum_map_keys_but_accepts_record_keys() {
        let mut tuple = wire_inventory();
        let _ = tuple.register(interoptopus::extra_type!(TupleMapKey));
        let tuple_id = *tuple.types.iter().find(|(_, ty)| ty.name == "TupleMapKey").map(|(id, _)| id).expect("tuple key");
        let map_id = TypeId::new(0xD1CE_BAAD_1234_5678_9ABC_DEF0_0000_0002);
        let mut map = tuple
            .types
            .values()
            .find(|ty| matches!(ty.kind, TypeKind::WireOnly(interoptopus::lang::types::WireOnly::Option(_))))
            .cloned()
            .expect("wire option builtin");
        let primitive_id = *tuple
            .types
            .iter()
            .find(|(_, ty)| matches!(ty.kind, TypeKind::Primitive(Primitive::I32)))
            .map(|(id, _)| id)
            .expect("i32 type");
        map.kind = TypeKind::WireOnly(interoptopus::lang::types::WireOnly::Map(tuple_id, primitive_id));
        map.name = "HashMap<TupleMapKey, u32>".to_string();
        tuple.types.insert(map_id, map);
        let error = generate_unit(&tuple, DelphiConfig { x86_guard: Some(0x1234), ..DelphiConfig::default() }).expect_err("tuple enum map key");
        assert!(error.to_string().contains("contains tuple enum TupleMapKey"));

        let mut wrapped = wire_inventory();
        let _ = wrapped.register(interoptopus::extra_type!(TupleMapKey));
        let tuple_id = *wrapped.types.iter().find(|(_, ty)| ty.name == "TupleMapKey").map(|(id, _)| id).expect("tuple key");
        let option_id = TypeId::new(0xD1CE_BAAD_1234_5678_9ABC_DEF0_0000_0003);
        let mut option = wrapped
            .types
            .values()
            .find(|ty| matches!(ty.kind, TypeKind::WireOnly(interoptopus::lang::types::WireOnly::Option(_))))
            .cloned()
            .expect("wire option builtin");
        let TypeKind::WireOnly(interoptopus::lang::types::WireOnly::Option(value)) = &mut option.kind else {
            unreachable!();
        };
        *value = tuple_id;
        option.name = "Option<TupleMapKey>".to_string();
        wrapped.types.insert(option_id, option);
        let map_id = TypeId::new(0xD1CE_BAAD_1234_5678_9ABC_DEF0_0000_0004);
        let mut map = wrapped
            .types
            .values()
            .find(|ty| matches!(ty.kind, TypeKind::WireOnly(interoptopus::lang::types::WireOnly::Option(_))))
            .cloned()
            .expect("wire option builtin");
        let primitive_id = *wrapped
            .types
            .iter()
            .find(|(_, ty)| matches!(ty.kind, TypeKind::Primitive(Primitive::I32)))
            .map(|(id, _)| id)
            .expect("i32 type");
        map.kind = TypeKind::WireOnly(interoptopus::lang::types::WireOnly::Map(option_id, primitive_id));
        map.name = "HashMap<Option<TupleMapKey>, u32>".to_string();
        wrapped.types.insert(map_id, map);
        let error = generate_unit(&wrapped, DelphiConfig { x86_guard: Some(0x1234), ..DelphiConfig::default() }).expect_err("wrapped tuple enum map key");
        assert!(error.to_string().contains("uses an unsupported wrapped key"));

        let mut record = wire_inventory();
        let _ = record.register(interoptopus::extra_type!(RecordMapKey));
        let record_id = *record.types.iter().find(|(_, ty)| ty.name == "RecordMapKey").map(|(id, _)| id).expect("record key");
        let map_id = TypeId::new(0xD1CE_BAAD_1234_5678_9ABC_DEF0_0000_0005);
        let mut map = record
            .types
            .values()
            .find(|ty| matches!(ty.kind, TypeKind::WireOnly(interoptopus::lang::types::WireOnly::Option(_))))
            .cloned()
            .expect("wire option builtin");
        let primitive_id = *record
            .types
            .iter()
            .find(|(_, ty)| matches!(ty.kind, TypeKind::Primitive(Primitive::I32)))
            .map(|(id, _)| id)
            .expect("i32 type");
        map.kind = TypeKind::WireOnly(interoptopus::lang::types::WireOnly::Map(record_id, primitive_id));
        map.name = "HashMap<RecordMapKey, u32>".to_string();
        record.types.insert(map_id, map);
        generate_unit(&record, DelphiConfig { x86_guard: Some(0x1234), ..DelphiConfig::default() }).expect("record map key remains supported");
    }
    #[test]
    fn emits_owning_service_factory_and_clear() {
        let generated = generate_unit(&inventory().register(service!(TestService)).validate(), DelphiConfig { x86_guard: Some(0x1234), ..DelphiConfig::default() })
            .expect("generator");
        assert!(generated.unit.contains("TTestService = class;"));
        assert!(generated.unit.contains("property Handle: Pointer read FHandle;"));
        assert!(generated.unit.contains("procedure Clear;"));
        assert!(generated.unit.contains("Result.OkValue := TTestService.CreateFromHandle(RawResult.OkValue)"));
        assert!(generated.unit.contains("destructor TTestService.Destroy"));
        assert!(generated.unit.contains("RawResult := test_service_create(input);"));
        assert!(generated.unit.contains("Result := test_service_get_input(FHandle);"));
    }

    #[test]
    fn emits_recursive_wire_codecs_and_managed_result_names() {
        let generated = generate_unit(&wire_inventory(), DelphiConfig { x86_guard: Some(0x1234), ..DelphiConfig::default() }).expect("generator");
        assert!(generated.unit.contains("TWire_WireProbe = record"));
        assert!(generated.unit.contains("UnicodeString"));
        assert!(generated.unit.contains("TArray<Integer>"));
        assert!(!generated.unit.contains("Option_&"));
        assert!(generated.unit.contains("RustWire_"));
        assert!(generated.unit.contains("if Count <> 0 then for I := 0 to Count - 1"));
        assert!(generated.unit.contains("Cleanup"));
    }

    #[test]
    fn emits_static_declarations_and_guard() {
        let generated = generate_unit(&inventory(), DelphiConfig { x86_guard: Some(0x1234), ..DelphiConfig::default() }).expect("generator");
        assert!(generated.unit.contains("external name 'probe_add'"));
        assert!(generated.unit.contains("external name '___api_guard'"));
        assert!(generated.unit.contains("FlsAlloc(@ReleaseEmuTls)"));
        assert!(generated.unit.contains("{$IF Declared(DelphiRustInitializeTls)}"));
        assert!(generated.unit.contains("{$IF Declared(DelphiRustInitializeStackCookie)}"));
        assert!(generated.unit.contains(&delphi_line_endings(
            "function RustAllocationCount: Integer;\nfunction RustDeallocationCount: Integer;\nfunction RustReallocationCount: Integer;"
        )));
        assert!(
            generated
                .unit
                .contains(&delphi_line_endings("{$IFDEF CPUX64}\nfunction RustUnwindRecordCount: NativeUInt;\n{$ENDIF}\nprocedure RustApiGuardCheck;"))
        );
        assert!(
            generated
                .unit
                .contains(&delphi_line_endings("function RustReallocationCount: Integer;\nbegin\n  Result := RustReallocCount;\nend;"))
        );
        assert!(generated.unit.contains("LEA RAX, RustUnwindStart"));
        assert!(generated.unit.contains("LEA RAX, RustUnwindEnd"));
        assert!(
            generated
                .unit
                .contains(&delphi_line_endings("{$IFDEF CPUX64}\n  RustUnwindRecordCount;\n{$ENDIF}\n  RustApiGuardCheck;"))
        );
        assert!(generated.unit.contains("Generated bindings require DELPHI_RUST_ALLOCATOR"));
        assert!(generated.layout_check_program.contains("RustLayoutCheck"));
    }

    #[test]
    fn registration_normalizes_x86_decoration_without_prefix_exclusions() {
        let exports = vec!["_probe_add".to_string(), "___api_guard".to_string()];
        check_registration(&inventory(), &exports, &BTreeSet::new(), Target::X86).expect("registration");
        let bad = vec!["_probe_add".to_string(), "___api_guard".to_string(), "_unregistered".to_string()];
        let error = check_registration(&inventory(), &bad, &BTreeSet::new(), Target::X86).expect_err("unregistered export");
        assert!(error.to_string().contains("unregistered export"));
    }
    #[ffi]
    pub struct Eight {
        pub first: u32,
        pub second: u32,
    }

    #[ffi]
    pub fn echo_eight(input: Eight) -> Eight {
        input
    }

    #[ffi]
    pub enum MixedPayload {
        Empty,
        Small(u32),
        Wide(u64),
    }

    #[test]
    fn emits_typed_bridge_and_payload_addresses() {
        let mut inv = inventory();
        let _ = inv.register(function!(echo_eight)).register(interoptopus::extra_type!(MixedPayload));
        let generated = generate_unit(&inv.validate(), DelphiConfig { x86_guard: Some(0x1234), ..DelphiConfig::default() }).unwrap();
        assert!(generated.unit.contains("echo_eight_Raw(input: Eight): UInt64"));
        assert!(generated.unit.contains("Move(RawResult, Result, SizeOf(Result))"));
        assert!(generated.unit.contains(&delphi_line_endings("{$IFDEF CPUX86}\nvar\n  RawResult")));
        assert!(generated.unit.contains("const RustExpectedApiGuard: UInt64 = $0000000000001234"));
        assert!(!generated.unit.contains("case Byte of"));
        assert!(generated.layout_check_program.contains(".SmallValueAddress"));
        let layout = generated.layout_x86.entries.iter().find(|x| x.name == "MixedPayload").unwrap();
        assert_eq!((layout.size, layout.alignment), (16, 8));
        assert_eq!(layout.fields.iter().find(|x| x.name == "SmallValue").unwrap().offset, 4);
        assert_eq!(layout.fields.iter().find(|x| x.name == "WideValue").unwrap().offset, 8);
    }
    #[test]
    fn default_generation_needs_only_the_compiled_target() {
        let inventory = inventory();
        let generated = generate_unit(&inventory, DelphiConfig::default()).expect("native-only generation");
        let cpu = if cfg!(target_arch = "x86") { "CPUX86" } else { "CPUX64" };
        let target = if cfg!(target_arch = "x86") { "Win32" } else { "Win64" };
        let restriction = format!("{{$IFNDEF {cpu}}}\r\n{{$MESSAGE ERROR 'Generated bindings target {target}'}}\r\n{{$ENDIF}}");
        let position = generated.unit.find(&restriction).expect("compile-time architecture restriction");
        assert!(position < generated.unit.find("\r\ninterface\r\n").expect("interface"));
        assert_eq!(generated.unit.matches("const RustExpectedApiGuard:").count(), 1);
        assert!(generated.unit.contains(&format!("const RustExpectedApiGuard: UInt64 = ${:016X};", generated.guard)));
    }

    #[test]
    fn explicit_win32_guard_retains_combined_win64_generation() {
        if cfg!(target_arch = "x86_64") {
            let generated = generate_unit(&inventory(), DelphiConfig { x86_guard: Some(0x1234), ..DelphiConfig::default() }).expect("combined generation");
            assert!(!generated.unit.contains("Generated bindings target"));
            assert_eq!(generated.unit.matches("const RustExpectedApiGuard:").count(), 2);
            assert!(generated.unit.contains("{$IFDEF CPUX86}\r\nconst RustExpectedApiGuard: UInt64 = $0000000000001234;"));
            assert!(
                generated
                    .unit
                    .contains(&format!("{{$IFDEF CPUX64}}\r\nconst RustExpectedApiGuard: UInt64 = ${:016X};", generated.guard))
            );
        }
    }
    #[ffi]
    pub struct CollisionFields {
        pub lower: u32,
        pub upper: u32,
    }

    #[test]
    fn rejects_case_insensitive_field_collisions() {
        let mut inv = inventory();
        let _ = inv.register(interoptopus::extra_type!(CollisionFields));
        let collision = inv.types.values_mut().find(|ty| ty.name == "CollisionFields").expect("collision fixture");
        let TypeKind::Struct(def) = &mut collision.kind else {
            panic!("collision fixture is not a struct");
        };
        def.fields[1].name = "LOWER".to_string();
        let error = generate_unit(&inv.validate(), DelphiConfig { x86_guard: Some(0x1234), ..DelphiConfig::default() }).expect_err("Pascal field collision");
        let message = error.to_string();
        assert!(message.contains("CollisionFields.lower"));
        assert!(message.contains("CollisionFields.LOWER"));
    }

    #[test]
    fn escapes_reserved_words_and_directives() {
        for name in ["absolute", "asm", "on", "operator", "protected", "public", "published", "resourcestring"] {
            assert_eq!(pascal_identifier(name), format!("&{name}"));
        }
    }
    #[ffi]
    pub struct ProceduralFields {
        pub callback: extern "C" fn(u32),
    }

    #[ffi(transparent)]
    pub struct ProceduralAlias {
        pub callback: extern "C" fn(u32),
    }

    callback!(StorageCallback(input: u32));
    callback!(VoidCallback(input: u32));

    #[ffi]
    pub fn void_callback_with_raw_result(raw_result: VoidCallback) {
        let _ = raw_result;
    }

    #[test]
    fn measures_procedural_variable_storage_addresses() {
        let mut inv = inventory();
        let _ = inv
            .register(interoptopus::extra_type!(ProceduralFields))
            .register(interoptopus::extra_type!(ProceduralAlias))
            .register(interoptopus::extra_type!(StorageCallback));
        let generated = generate_unit(&inv.validate(), DelphiConfig { x86_guard: Some(0x1234), ..DelphiConfig::default() }).unwrap();
        for (index, entry) in generated.layout_x64.entries.iter().enumerate() {
            if entry.procedural {
                assert!(generated.layout_check_program.contains(&format!("NativeUInt(@@Probe_{index}.Value)")));
            }
            for field in &entry.fields {
                if field.procedural && !field.transparent && !field.accessor {
                    assert!(
                        generated
                            .layout_check_program
                            .contains(&format!("NativeUInt(@@Probe_{index}.Value.{})", pascal_identifier(&field.name)))
                    );
                }
            }
        }
        let callback = generated.layout_x64.entries.iter().find(|e| e.name == "StorageCallback").unwrap();
        assert!(callback.fields.iter().find(|f| f.name == "Callback").unwrap().procedural);
        assert!(callback.fields.iter().find(|f| f.name == "Destructor").unwrap().procedural);
        assert!(generated.layout_x64.entries.iter().find(|e| e.name == "ProceduralAlias").unwrap().procedural);
        assert!(
            generated
                .unit
                .contains("StorageCallbackMethod = procedure(input: Cardinal; Data: Pointer) of object;")
        );
    }

    #[test]
    fn allows_void_callback_argument_named_raw_result() {
        let mut inv = inventory();
        let _ = inv
            .register(function!(void_callback_with_raw_result))
            .register(interoptopus::extra_type!(VoidCallback));
        let function = inv
            .functions
            .values_mut()
            .find(|function| function.name == "void_callback_with_raw_result")
            .expect("void callback function");
        function.signature.arguments[0].name = "RawResult".to_string();
        generate_unit(&inv.validate(), DelphiConfig { x86_guard: Some(0x1234), ..DelphiConfig::default() }).expect("RawResult is not emitted for a void callback return");
    }

    #[test]
    fn accepts_every_scalar_panic_boundary_result_type() {
        let inventory = scalar_panic_boundary_inventory();
        let names = SCALAR_PANIC_BOUNDARY_NAMES.iter().map(|name| (*name).to_string()).collect::<Vec<_>>();
        let config = DelphiConfig { x86_guard: Some(0x1234), panic_boundary_functions: names, ..DelphiConfig::default() };
        let generated = generate_unit(&inventory, config.clone()).expect("scalar panic-boundary result types");
        let writer = UnitWriter::new(&config, &inventory, 0x1234);

        for name in SCALAR_PANIC_BOUNDARY_NAMES {
            let function = inventory
                .functions
                .values()
                .find(|function| function.name == *name)
                .expect("scalar panic-boundary fixture");
            assert_eq!(panic_boundary_suffix_len(&inventory, function), Some(5));
            let result_type = panic_boundary_result_type(&inventory, function).expect("scalar panic-boundary result pointer");
            assert_eq!(function.signature.arguments[0].ty, result_type);
            let pascal_type = writer.public_type_name(result_type).expect("Delphi scalar result type");
            assert!(generated.unit.contains(&format!("function {name}(input: {pascal_type}): {pascal_type}; cdecl;")));
            assert!(generated.unit.contains(&format!("  PanicValue: {pascal_type};")));
        }
    }

    #[test]
    fn distinguishes_pointer_inputs_from_the_typed_result_suffix() {
        let mut inventory = inventory()
            .register(function!(panic_boundary_probe))
            .register(function!(panic_boundary_unit_many_probe))
            .validate();
        let value_id = *inventory
            .functions
            .iter()
            .find(|(_, function)| function.name == "panic_boundary_probe")
            .map(|(id, _)| id)
            .expect("value boundary function");
        let pointer_result = inventory.functions.get(&value_id).expect("value boundary function").signature.arguments[1].ty;
        inventory.functions.get_mut(&value_id).expect("value boundary function").signature.arguments[0].ty = pointer_result;

        let unit_id = *inventory
            .functions
            .iter()
            .find(|(_, function)| function.name == "panic_boundary_unit_many_probe")
            .map(|(id, _)| id)
            .expect("unit boundary function");
        let pointer_input = inventory.functions.get(&unit_id).expect("unit boundary function").signature.arguments[2].ty;
        inventory.functions.get_mut(&unit_id).expect("unit boundary function").signature.arguments[0].ty = pointer_input;

        let value_function = inventory.functions.get(&value_id).expect("value boundary function");
        assert_eq!(panic_boundary_suffix_len(&inventory, value_function), Some(5));
        assert!(matches!(
            panic_boundary_result_type(&inventory, value_function)
                .and_then(|id| inventory.types.get(&id))
                .map(|ty| &ty.kind),
            Some(TypeKind::Primitive(Primitive::I32))
        ));
        let unit_function = inventory.functions.get(&unit_id).expect("unit boundary function");
        assert_eq!(panic_boundary_suffix_len(&inventory, unit_function), Some(4));

        let generated = generate_unit(
            &inventory,
            DelphiConfig {
                x86_guard: Some(0x1234),
                panic_boundary_functions: vec!["panic_boundary_probe".into(), "panic_boundary_unit_many_probe".into()],
                ..DelphiConfig::default()
            },
        )
        .expect("pointer input boundaries");
        assert!(generated.unit.contains("function panic_boundary_probe(input: PRust_Integer): Integer; cdecl;"));
        assert!(
            generated
                .unit
                .contains("procedure panic_boundary_unit_many_probe(first: PRust_Byte; second: Integer); cdecl;")
        );

        let mut noncanonical = inventory;
        noncanonical.functions.get_mut(&value_id).expect("value boundary function").signature.arguments[5].name = "output".into();
        let error = generate_unit(
            &noncanonical,
            DelphiConfig { x86_guard: Some(0x1234), panic_boundary_functions: vec!["panic_boundary_probe".into()], ..DelphiConfig::default() },
        )
        .expect_err("typed result suffix name");
        assert!(error.to_string().contains("canonical typed-result or unit diagnostic suffix"));
    }

    #[test]
    fn qualifies_panic_locals_when_inputs_shadow_system_types() {
        let mut inventory = inventory().register(function!(panic_boundary_mixed_probe)).validate();
        let id = *inventory
            .functions
            .iter()
            .find(|(_, function)| function.name == "panic_boundary_mixed_probe")
            .map(|(id, _)| id)
            .expect("mixed panic-boundary function");
        inventory.functions.get_mut(&id).expect("mixed panic-boundary function").signature.arguments[1].name = "Cardinal".into();
        inventory.functions.get_mut(&id).expect("mixed panic-boundary function").signature.arguments[0].name = "Integer".into();
        inventory.functions.get_mut(&id).expect("mixed panic-boundary function").signature.arguments[2].name = "Exception".into();
        let generated = generate_unit(
            &inventory,
            DelphiConfig { x86_guard: Some(0x1234), panic_boundary_functions: vec!["panic_boundary_mixed_probe".into()], ..DelphiConfig::default() },
        )
        .expect("system type names shadowed by parameters");
        assert!(generated.unit.contains("Integer: Integer; Cardinal: Cardinal"));
        assert!(generated.unit.contains("PanicValue: System.Integer;"));
        assert!(generated.unit.contains("Cardinal: Cardinal"));
        assert!(generated.unit.contains("PanicWritten: System.Cardinal;"));
        assert!(generated.unit.contains("PanicStatus: System.Cardinal;"));
        assert!(generated.unit.contains("PanicWritten := High(System.Cardinal);"));
        assert!(generated.unit.contains("System.Integer(PanicWritten)"));
    }

    #[test]
    fn qualifies_exception_type_when_managed_cleanup_is_present() {
        let inventory = inventory()
            .register(builtins_string!())
            .register(function!(panic_boundary_exception_shadow_probe))
            .validate();
        let generated = generate_unit(
            &inventory,
            DelphiConfig { x86_guard: Some(0x1234), panic_boundary_functions: vec!["panic_boundary_exception_shadow_probe".into()], ..DelphiConfig::default() },
        )
        .expect("managed panic-boundary input named Exception");
        assert!(generated.unit.contains("on E: SysUtils.Exception do"));
        assert!(generated.unit.contains("raise SysUtils.Exception(PrimaryException)"));
    }

    #[test]
    fn panic_boundary_wire_conversion_uses_guarded_owned_cleanup() {
        let mut inventory = wire_inventory().register(function!(panic_boundary_probe)).validate();
        let wire_id = *inventory
            .types
            .iter()
            .find(|(_, ty)| matches!(ty.kind, TypeKind::TypePattern(TypePattern::Wire(_))))
            .map(|(id, _)| id)
            .expect("Wire type");
        let function_id = *inventory
            .functions
            .iter()
            .find(|(_, function)| function.name == "panic_boundary_probe")
            .map(|(id, _)| id)
            .expect("panic-boundary function");
        let function = inventory.functions.get_mut(&function_id).expect("panic-boundary function");
        function.signature.arguments[0].ty = wire_id;
        let result_pointer = function.signature.arguments[1].ty;
        inventory.types.get_mut(&result_pointer).expect("result pointer type").kind = TypeKind::ReadWritePointer(wire_id);
        assert_eq!(panic_boundary_suffix_len(&inventory, inventory.functions.get(&function_id).unwrap()), Some(5));

        let generated =
            generate_unit(&inventory, DelphiConfig { x86_guard: Some(0x1234), panic_boundary_functions: vec!["panic_boundary_probe".into()], ..DelphiConfig::default() })
                .expect("managed Wire panic boundary");
        assert!(generated.unit.contains("PanicValueInitialized"));
        assert!(generated.unit.contains("PrimaryException := AcquireExceptionObject"));
        assert!(generated.unit.contains("PanicStatus = 0 then begin"));
        assert!(generated.unit.contains("interoptopus_wire_destroy"));
        assert!(generated.unit.contains("PanicValueInitialized then begin"));
    }

    #[ffi]
    pub fn currency_echo(input: interoptopus_delphi_types::Currency) -> interoptopus_delphi_types::Currency {
        input
    }

    callback!(CurrencyCallback(input: interoptopus_delphi_types::Currency) -> interoptopus_delphi_types::Currency);
    callback!(EightCallback(input: Eight) -> Eight);

    #[ffi]
    pub struct ReturnCallbacks {
        pub currency: extern "C" fn(interoptopus_delphi_types::Currency) -> interoptopus_delphi_types::Currency,
        pub eight: extern "C" fn(Eight) -> Eight,
    }

    #[test]
    fn lowers_raw_procedural_returns_by_target() {
        let mut inv = inventory();
        let _ = inv
            .register(interoptopus::extra_type!(ReturnCallbacks))
            .register(interoptopus::extra_type!(CurrencyCallback))
            .register(interoptopus::extra_type!(EightCallback));
        let generated = generate_unit(&inv.validate(), DelphiConfig { x86_guard: Some(0x1234), ..DelphiConfig::default() }).unwrap();
        assert!(
            generated
                .unit
                .contains("CurrencyCallbackFunction = function(input: Currency; RustContext: Pointer): Int64; cdecl;")
        );
        assert!(
            generated
                .unit
                .contains("CurrencyCallbackFunction = function(input: Currency; RustContext: Pointer): Currency; cdecl;")
        );
        assert!(
            generated
                .unit
                .contains("EightCallbackFunction = function(input: Eight; RustContext: Pointer): UInt64; cdecl;")
        );
        assert!(
            generated
                .unit
                .contains("EightCallbackFunction = function(input: Eight; RustContext: Pointer): Eight; cdecl;")
        );
        for ty in inv.types.values() {
            if let TypeKind::FnPointer(signature) = &ty.kind {
                let name = pascal_identifier(&ty.name);
                if signature.rval == <interoptopus_delphi_types::Currency as interoptopus::lang::types::TypeInfo>::id() {
                    assert!(generated.unit.contains(&format!("{name} = function(")));
                    assert!(
                        generated
                            .unit
                            .contains(&format!("{{$IFDEF CPUX86}}\n  {name} = function(x0: Currency): Int64; cdecl;"))
                    );
                    assert!(
                        generated
                            .unit
                            .contains(&format!("{{$IFDEF CPUX64}}\n  {name} = function(x0: Currency): Currency; cdecl;"))
                    );
                } else if signature.rval == <Eight as interoptopus::lang::types::TypeInfo>::id() {
                    assert!(generated.unit.contains(&format!("{{$IFDEF CPUX86}}\n  {name} = function(x0: Eight): UInt64; cdecl;")));
                    assert!(generated.unit.contains(&format!("{{$IFDEF CPUX64}}\n  {name} = function(x0: Eight): Eight; cdecl;")));
                }
            }
        }
    }

    #[test]
    fn bridges_win32_currency_return_without_conversion() {
        let mut inv = inventory();
        let _ = inv.register(function!(currency_echo));
        let generated = generate_unit(&inv.validate(), DelphiConfig { x86_guard: Some(0x1234), ..DelphiConfig::default() }).unwrap();
        assert!(generated.unit.contains("function currency_echo(input: Currency): Currency; cdecl;"));
        assert!(generated.unit.contains("function currency_echo_Raw(input: Currency): Int64; cdecl;"));
        assert!(generated.unit.contains("function currency_echo_Raw(input: Currency): Currency; cdecl;"));
        assert!(generated.unit.contains("RawResult: Int64;"));
        assert!(generated.unit.contains("Move(RawResult, Result, SizeOf(Result))"));
    }

    #[test]
    fn emits_panic_boundary_only_when_explicitly_selected() {
        let inv = panic_boundary_inventory();
        let baseline = generate_unit(&inv, DelphiConfig { x86_guard: Some(0x1234), ..DelphiConfig::default() }).expect("default generation");
        assert!(!baseline.unit.contains("EDelphiRustPanic"));
        assert!(!baseline.unit.contains("{$I unwind_runtime.inc}"));

        let generated =
            generate_unit(&inv, DelphiConfig { x86_guard: Some(0x1234), panic_boundary_functions: vec!["panic_boundary_probe".into()], ..DelphiConfig::default() })
                .expect("selected panic boundary");
        assert!(generated.unit.contains("external name 'panic_boundary_probe'"));
        assert!(generated.unit.contains("function panic_boundary_probe_PanicRaw("));
        assert!(generated.unit.contains("function panic_boundary_probe(input: Integer): Integer; cdecl;"));
        assert!(generated.unit.contains("EDelphiRustPanic = class(Exception)"));
        assert!(generated.unit.contains("EDelphiRustPanicProtocol = class(Exception)"));
        assert!(generated.unit.contains(&delphi_line_endings("{$I unwind_runtime.inc}\n{$I typeinfo.inc}")));
        assert!(generated.unit.contains("PanicBuffer: array[0..1023] of Byte"));
        assert!(generated.unit.contains("Normal Rust call returned stale panic diagnostic"));
        assert!(generated.unit.contains("SetString(PanicText, PAnsiChar(@PanicBuffer[0]), Integer(PanicWritten))"));
        assert!(!generated.unit.contains("panic_boundary_probe_Raw("));
    }

    #[test]
    fn emits_bounded_token_service_lifecycle_in_order() {
        let generated = generate_unit(&token_service_inventory(), token_service_config()).expect("valid token service lifecycle");
        assert!(generated.unit.contains(
            &delphi_line_endings("TProofTokenService = class sealed\n  private\n    FToken: Integer;\n  public\n    constructor Create(Mode: Integer);\n    function Call(Mode: Integer): Integer;\n    procedure Close;\n    destructor Destroy; override;\n  end;")
        ));
        assert!(generated.unit.contains(&delphi_line_endings(
            "inherited Create;\n  FToken := 0;\n  Token := token_service_create_probe(Mode);\n  if Token <= 0 then\n    raise EDelphiRustService.CreateFmt"
        )));
        assert!(generated.unit.contains(&delphi_line_endings(
            "if FToken <= 0 then\n    raise EDelphiRustService.Create('Rust service is closed');\n  Result := token_service_call_probe(FToken, Mode);"
        )));
        assert!(generated.unit.contains(&delphi_line_endings(
            "Token := FToken;\n  FToken := 0;\n  Status := token_service_dispose_probe(Token);\n  if Status <> 0 then\n    raise EDelphiRustService.CreateFmt"
        )));
        assert!(
            generated
                .unit
                .contains(&delphi_line_endings("except\n      on E: EDelphiRustPanic do ;\n    end;\n  finally\n    inherited Destroy;\n  end;"))
        );
    }

    #[test]
    fn emits_opted_native_service_panic_boundary_companions() {
        let generated = generate_unit(&panic_boundary_service_inventory(), panic_boundary_service_config()).expect("valid native panic-boundary service");

        assert!(generated.unit.contains("EDelphiRustPanic.CreateDiagnostic"));
        assert!(generated.unit.contains("constructor EDelphiRustService.CreateStatus"));
        assert!(generated.unit.contains("procedure Close;"));
        assert!(generated.unit.contains("FCallDepth: Integer;"));
        assert!(generated.unit.contains("FDestroyPending: Boolean;"));
        assert!(generated.unit.contains("panic_boundary_service_probe_create_panic_boundary_PanicRaw"));
        assert!(generated.unit.contains("panic_boundary_service_probe_accumulate_panic_boundary_PanicRaw"));
        assert!(generated.unit.contains("panic_boundary_service_probe_reset_panic_boundary_PanicRaw"));
        assert!(generated.unit.contains("panic_boundary_service_probe_destroy_panic_boundary_PanicRaw"));
        assert!(generated.unit.contains("if FCallDepth <> 0 then raise EDelphiRustService.CreateStatus(5);"));
        let method = generated
            .unit
            .split_once("function TPanicBoundaryServiceProbe.Accumulate")
            .and_then(|(_, rest)| rest.split_once("procedure TPanicBoundaryServiceProbe.Reset").map(|(method, _)| method))
            .unwrap_or_else(|| {
                panic!(
                    "generated method headings: {:?}",
                    generated
                        .unit
                        .lines()
                        .filter(|line| line.contains("Accumulate") || line.contains("accumulate"))
                        .collect::<Vec<_>>()
                )
            });
        assert!(method.contains("panic_boundary_service_probe_accumulate_panic_boundary(FHandle, increment);"));
        assert!(
            generated
                .unit
                .contains("panic_boundary_service_probe_invoke_callback_panic_boundary(FHandle, callback);")
        );
        assert!(
            generated
                .unit
                .contains("function panic_boundary_service_probe_create_panic_boundary(input: Cardinal; on_create: ServiceCreationCallbackMethod):")
        );
        assert!(generated.unit.contains("procedure panic_boundary_service_probe_invoke_callback_panic_boundary("));
        assert!(
            generated
                .unit
                .contains("RawResult := panic_boundary_service_probe_create_panic_boundary(input, on_create);")
        );
        assert!(method.contains(&delphi_line_endings("try\r\n    ")));
        assert!(method.contains(&delphi_line_endings(
            "finally\n    Dec(FCallDepth);\n    if (FCallDepth = 0) and FDestroyPending then\n    begin\n      FDestroyPending := False;\n      Free;\n    end;\n  end;"
        )));
        assert!(generated.unit.contains(
            &delphi_line_endings("procedure TPanicBoundaryServiceProbe.FreeInstance;\nbegin\n  if (FCallDepth <> 0) or (FHandle <> nil) then\n  begin\n    FDestroyPending := True;\n    Exit;\n  end;\n  inherited FreeInstance;\nend;")
        ));
        assert!(generated.unit.contains("on E: EDelphiRustPanic do ;"));
        assert!(generated.unit.contains(
            &delphi_line_endings("if (PanicStatus = 0) and (CallbackPending.ExceptionObject <> nil) and (PanicValue.Tag = 0) then panic_boundary_service_probe_destroy_panic_boundary(PanicValue.OkValue);")
        ));
        assert!(
            generated
                .unit
                .contains(&delphi_line_endings("if FCallDepth <> 0 then\n  begin\n    FDestroyPending := True;\n    Exit;\n  end;\n  try\n    Clear;"))
        );
        assert_eq!(generated.unit.matches("destructor TPanicBoundaryServiceProbe.Destroy;").count(), 1);
        assert!(generated.unit.contains("panic_boundary_service_probe_reset_panic_boundary(FHandle);"));
        assert!(generated.unit.contains("panic_boundary_service_probe_destroy_panic_boundary_PanicRaw(Token"));
        assert!(generated.unit.contains(
            &delphi_line_endings("PanicStatus := panic_boundary_service_probe_invoke_callback_panic_boundary_PanicRaw(instance, callbackRaw, @PanicBuffer[0], SizeOf(PanicBuffer), @PanicWritten, @PanicRequired);")
        ));
    }

    #[test]
    fn disambiguates_same_named_service_result_types_by_ffi_payload() {
        let inventory = duplicate_service_result_inventory();
        let config = panic_boundary_service_config();
        let writer = UnitWriter::new(&config, &inventory, 0);
        let result_ids = inventory
            .types
            .iter()
            .filter_map(|(id, ty)| {
                let TypeKind::TypePattern(TypePattern::Result(ok, error)) = &ty.kind else {
                    return None;
                };
                let error_is_i32 = matches!(inventory.types.get(error).map(|error| &error.kind), Some(TypeKind::Primitive(Primitive::I32)));
                let ok_is_service_pointer = matches!(
                    inventory.types.get(ok).map(|ok| &ok.kind),
                    Some(TypeKind::ReadPointer(inner) | TypeKind::ReadWritePointer(inner))
                        if matches!(
                            inventory.types.get(inner).map(|inner| &inner.kind),
                            Some(TypeKind::Service)
                        )
                );
                (error_is_i32 && ok_is_service_pointer).then_some(*id)
            })
            .collect::<Vec<_>>();
        assert_eq!(result_ids.len(), 2);
        let names = result_ids.into_iter().map(|id| writer.type_name(id).unwrap()).collect::<BTreeSet<_>>();
        assert_eq!(names.len(), 2);
        assert!(names.iter().all(|name| name.starts_with("Result__")));

        let generated = generate_unit(&inventory, config).unwrap();
        for name in &names {
            assert!(generated.unit.contains(&format!("  {name} = record")));
            assert!(generated.unit.contains(&format!(": {name}; cdecl;")));
        }
    }

    #[test]
    fn ordinary_service_callback_wrapper_calls_raw_export_name() {
        let inventory = inventory().register(service!(PanicBoundaryAliasService)).validate();
        let generated = generate_unit(&inventory, DelphiConfig { x86_guard: Some(0x1234), ..DelphiConfig::default() }).unwrap();
        assert!(generated.unit.contains("panic_boundary_alias_service_invoke_callback_Raw(instance, callbackRaw);"));
        assert!(generated.unit.contains("panic_boundary_alias_service_invoke_callback_Managed(FHandle, callback);"));
    }

    #[test]
    fn rejects_incomplete_or_mismatched_native_service_companions() {
        let mut missing_service = panic_boundary_service_config();
        missing_service.panic_boundary_services = vec!["MissingService".into()];
        let error = generate_unit(&panic_boundary_service_inventory(), missing_service).expect_err("unknown service opt-in");
        assert!(error.to_string().contains("MissingService"));

        let mut duplicate_service = panic_boundary_service_config();
        duplicate_service.panic_boundary_services.push("PanicBoundaryServiceProbe".into());
        let error = generate_unit(&panic_boundary_service_inventory(), duplicate_service).expect_err("duplicate service opt-in");
        assert!(error.to_string().contains("duplicate panic-boundary service"));

        let mut missing_companion = panic_boundary_service_inventory();
        let missing_id = *missing_companion
            .functions
            .iter()
            .find(|(_, function)| function.name == "panic_boundary_service_probe_reset_panic_boundary")
            .map(|(id, _)| id)
            .expect("generated unit-method companion");
        missing_companion.functions.remove(&missing_id);
        let error = generate_unit(&missing_companion, panic_boundary_service_config()).expect_err("missing unit-method companion");
        assert!(
            error
                .to_string()
                .contains("requires exactly one companion export panic_boundary_service_probe_reset_panic_boundary")
        );

        let mut ambiguous_companion = panic_boundary_service_inventory();
        let duplicate_id = *ambiguous_companion
            .functions
            .iter()
            .find(|(_, function)| function.name == "panic_boundary_probe")
            .map(|(id, _)| id)
            .expect("unrelated function to duplicate a companion name");
        ambiguous_companion.functions.get_mut(&duplicate_id).expect("unrelated function").name = "panic_boundary_service_probe_accumulate_panic_boundary".into();
        let error = generate_unit(&ambiguous_companion, panic_boundary_service_config()).expect_err("ambiguous service companion");
        assert!(
            error
                .to_string()
                .contains("requires exactly one companion export panic_boundary_service_probe_accumulate_panic_boundary")
        );

        let mut reserved_input = panic_boundary_service_inventory();
        for function_name in ["panic_boundary_service_probe_create", "panic_boundary_service_probe_create_panic_boundary"] {
            let function_id = *reserved_input
                .functions
                .iter()
                .find(|(_, function)| function.name == function_name)
                .map(|(id, _)| id)
                .expect("constructor export");
            reserved_input.functions.get_mut(&function_id).expect("constructor export").signature.arguments[0].name = "buffer".into();
        }
        let error = generate_unit(&reserved_input, panic_boundary_service_config()).expect_err("reserved native service input name");
        assert!(error.to_string().contains("has reserved input identifier buffer"));

        let mut malformed = panic_boundary_service_inventory();
        let companion = malformed
            .functions
            .values_mut()
            .find(|function| function.name == "panic_boundary_service_probe_accumulate_panic_boundary")
            .expect("generated service companion");
        let u8_id = *malformed
            .types
            .iter()
            .find(|(_, ty)| matches!(ty.kind, TypeKind::Primitive(Primitive::U8)))
            .map(|(id, _)| id)
            .expect("u8 type");
        companion.signature.arguments[0].ty = u8_id;
        let error = generate_unit(&malformed, panic_boundary_service_config()).expect_err("mismatched service companion prefix");
        assert!(error.to_string().contains("does not match its ordinary native service member"));
    }

    #[test]
    fn rejects_invalid_token_service_descriptors() {
        let inventory = token_service_inventory();

        let mut missing = token_service_config();
        missing.token_service.as_mut().unwrap().create_function = "missing_token_service_create".into();
        let error = generate_unit(&inventory, missing).expect_err("missing lifecycle export");
        assert!(error.to_string().contains("missing_token_service_create"));

        let mut missing_opt_in = token_service_config();
        missing_opt_in.panic_boundary_functions.retain(|name| name != "token_service_call_probe");
        let error = generate_unit(&inventory, missing_opt_in).expect_err("missing opt-in");
        assert!(error.to_string().contains("explicitly opted into the panic boundary"));

        let mut duplicate = token_service_config();
        duplicate.token_service.as_mut().unwrap().call_function = "token_service_create_probe".into();
        let error = generate_unit(&inventory, duplicate).expect_err("duplicate lifecycle export");
        assert!(error.to_string().contains("duplicates another lifecycle function"));

        let mut wrong_arity = token_service_config();
        wrong_arity.token_service.as_mut().unwrap().create_function = "token_service_two_input_probe".into();
        wrong_arity.panic_boundary_functions.push("token_service_two_input_probe".into());
        let error = generate_unit(&inventory, wrong_arity).expect_err("wrong input arity");
        assert!(error.to_string().contains("exactly 1 i32 input"));

        let mut unsigned_lifecycle = token_service_inventory();
        let create_id = *unsigned_lifecycle
            .functions
            .iter()
            .find(|(_, function)| function.name == "token_service_create_probe")
            .map(|(id, _)| id)
            .expect("token create export");
        let u32_id = *unsigned_lifecycle
            .types
            .iter()
            .find(|(_, ty)| matches!(ty.kind, TypeKind::Primitive(Primitive::U32)))
            .map(|(id, _)| id)
            .expect("u32 type");
        unsigned_lifecycle.functions.get_mut(&create_id).expect("token create export").signature.arguments[0].ty = u32_id;
        let error = generate_unit(&unsigned_lifecycle, token_service_config()).expect_err("u32 lifecycle input rejected");
        assert!(error.to_string().contains("exactly 1 i32 input"));

        let mut unsigned_token_result = token_service_inventory();
        let create_id = *unsigned_token_result
            .functions
            .iter()
            .find(|(_, function)| function.name == "token_service_create_probe")
            .map(|(id, _)| id)
            .expect("token create export");
        let u32_pointer_id = *unsigned_token_result
            .types
            .iter()
            .find(|(_, ty)| {
                matches!(
                    ty.kind,
                    TypeKind::ReadWritePointer(inner)
                        if matches!(unsigned_token_result.types.get(&inner).map(|inner| &inner.kind), Some(TypeKind::Primitive(Primitive::U32)))
                )
            })
            .map(|(id, _)| id)
            .expect("mutable u32 pointer type");
        unsigned_token_result.functions.get_mut(&create_id).expect("token create export").signature.arguments[1].ty = u32_pointer_id;
        let error = generate_unit(&unsigned_token_result, token_service_config()).expect_err("u32 token-service result rejected");
        assert!(error.to_string().contains("i32 panic-boundary result"));

        let mut unit_inventory = token_service_inventory();
        let unit_result = unit_inventory.register(function!(token_service_unit_probe)).validate();
        let mut unit_config = token_service_config();
        unit_config.panic_boundary_functions.push("token_service_unit_probe".into());
        unit_config.token_service.as_mut().unwrap().create_function = "token_service_unit_probe".into();
        let error = generate_unit(&unit_result, unit_config).expect_err("unit result rejected");
        assert!(error.to_string().contains("i32 panic-boundary result"));

        let mut native_member = token_service_inventory();
        let _ = native_member.register(service!(TestService));
        let call_id = *native_member
            .functions
            .iter()
            .find(|(_, function)| function.name == "token_service_call_probe")
            .map(|(id, _)| id)
            .expect("token call export");
        native_member.services.values_mut().next().expect("registered native service").methods.push(call_id);
        let error = generate_unit(&native_member, token_service_config()).expect_err("native service member rejected");
        assert!(error.to_string().contains("cannot be a service member"));

        let mut collision = token_service_config();
        collision.token_service.as_mut().unwrap().class_name = "probe_add".into();
        let error = generate_unit(&inventory, collision).expect_err("generated name collision");
        assert!(error.to_string().contains("generated token service class"), "{error}");

        let mut reserved = token_service_config();
        reserved.token_service.as_mut().unwrap().class_name = "class".into();
        let error = generate_unit(&inventory, reserved).expect_err("reserved Delphi identifier");
        assert!(error.to_string().contains("not a Delphi identifier"));

        let mut member_collision = token_service_config();
        member_collision.token_service.as_mut().unwrap().class_name = "Close".into();
        let error = generate_unit(&inventory, member_collision).expect_err("generated member collision");
        assert!(error.to_string().contains("collides with generated member"));

        let mut builtin_collision = token_service_config();
        builtin_collision.token_service.as_mut().unwrap().class_name = "Integer".into();
        let error = generate_unit(&inventory, builtin_collision).expect_err("built-in type collision");
        assert!(error.to_string().contains("Delphi builtin Integer"));

        let mut ambiguous = token_service_inventory();
        let create_name = "token_service_create_probe";
        let duplicate_name = "token_service_call_probe";
        let duplicate_id = *ambiguous
            .functions
            .iter()
            .find(|(_, function)| function.name == duplicate_name)
            .map(|(id, _)| id)
            .expect("duplicate source export");
        ambiguous.functions.get_mut(&duplicate_id).expect("duplicate source function").name = create_name.into();
        let mut ambiguous_config = token_service_config();
        ambiguous_config.panic_boundary_functions.retain(|name| name != duplicate_name);
        let error = generate_unit(&ambiguous, ambiguous_config).expect_err("ambiguous export name");
        assert!(error.to_string().contains("ambiguous exports"));
    }

    #[test]
    fn emits_zero_and_multiple_input_panic_boundaries() {
        let inventory = inventory()
            .register(function!(panic_boundary_zero_probe))
            .register(function!(panic_boundary_many_probe))
            .register(function!(panic_boundary_unsigned_probe))
            .register(function!(panic_boundary_mixed_probe))
            .validate();
        let generated = generate_unit(
            &inventory,
            DelphiConfig {
                x86_guard: Some(0x1234),
                panic_boundary_functions: vec![
                    "panic_boundary_zero_probe".into(),
                    "panic_boundary_many_probe".into(),
                    "panic_boundary_unsigned_probe".into(),
                    "panic_boundary_mixed_probe".into(),
                ],
                ..DelphiConfig::default()
            },
        )
        .expect("zero and five-input panic boundaries");
        assert!(generated.unit.contains("function panic_boundary_zero_probe: Integer; cdecl;"));
        assert!(
            generated
                .unit
                .contains("panic_boundary_zero_probe_PanicRaw(@PanicValue, @PanicBuffer[0], SizeOf(PanicBuffer), @PanicWritten, @PanicRequired)")
        );
        assert!(
            generated
                .unit
                .contains("function panic_boundary_many_probe(first: Integer; second: Integer; third: Integer; fourth: Integer; fifth: Integer): Integer; cdecl;")
        );
        assert!(generated.unit.contains(&delphi_line_endings(
            "panic_boundary_many_probe_PanicRaw(first, second, third, fourth, fifth, @PanicValue, @PanicBuffer[0], SizeOf(PanicBuffer), @PanicWritten, @PanicRequired)"
        )));
        assert!(generated.unit.contains("function panic_boundary_unsigned_probe(input: Cardinal): Integer; cdecl;"));
        assert!(generated.unit.contains(
            &delphi_line_endings("function panic_boundary_unsigned_probe_PanicRaw(input: Cardinal; result_out: PRust_Integer; buffer: PRust_Byte; capacity: Cardinal; written: PRust_Cardinal; required_out: PRust_UInt64): Cardinal; cdecl;")
        ));
        assert!(
            generated
                .unit
                .contains("function panic_boundary_mixed_probe(first: Integer; second: Cardinal; third: Integer; fourth: Cardinal; fifth: Integer): Integer; cdecl;")
        );
        assert!(generated.unit.contains(&delphi_line_endings(
            "panic_boundary_mixed_probe_PanicRaw(first, second, third, fourth, fifth, @PanicValue, @PanicBuffer[0], SizeOf(PanicBuffer), @PanicWritten, @PanicRequired)"
        )));
    }

    #[test]
    fn emits_zero_and_multiple_input_unit_boundaries_as_procedures() {
        let inventory = inventory()
            .register(function!(panic_boundary_unit_zero_probe))
            .register(function!(panic_boundary_unit_many_probe))
            .register(function!(panic_boundary_unit_unsigned_probe))
            .register(function!(panic_boundary_unit_mixed_probe))
            .validate();
        let generated = generate_unit(
            &inventory,
            DelphiConfig {
                x86_guard: Some(0x1234),
                panic_boundary_functions: vec![
                    "panic_boundary_unit_zero_probe".into(),
                    "panic_boundary_unit_many_probe".into(),
                    "panic_boundary_unit_unsigned_probe".into(),
                    "panic_boundary_unit_mixed_probe".into(),
                ],
                ..DelphiConfig::default()
            },
        )
        .expect("unit-returning panic boundaries");
        assert!(generated.unit.contains("procedure panic_boundary_unit_zero_probe; cdecl;"));
        assert!(generated.unit.contains("function panic_boundary_unit_zero_probe_PanicRaw("));
        assert!(generated.unit.contains(": Cardinal; cdecl; external name 'panic_boundary_unit_zero_probe'"));
        assert!(
            generated
                .unit
                .contains("procedure panic_boundary_unit_many_probe(first: Integer; second: Integer); cdecl;")
        );
        assert!(
            generated
                .unit
                .contains("panic_boundary_unit_zero_probe_PanicRaw(@PanicBuffer[0], SizeOf(PanicBuffer), @PanicWritten, @PanicRequired)")
        );
        assert!(
            generated
                .unit
                .contains("panic_boundary_unit_many_probe_PanicRaw(first, second, @PanicBuffer[0], SizeOf(PanicBuffer), @PanicWritten, @PanicRequired)")
        );
        assert!(generated.unit.contains("procedure panic_boundary_unit_unsigned_probe(input: Cardinal); cdecl;"));
        assert!(generated.unit.contains(
            &delphi_line_endings("function panic_boundary_unit_unsigned_probe_PanicRaw(input: Cardinal; buffer: PRust_Byte; capacity: Cardinal; written: PRust_Cardinal; required_out: PRust_UInt64): Cardinal; cdecl;")
        ));
        assert!(
            generated
                .unit
                .contains("procedure panic_boundary_unit_mixed_probe(first: Integer; second: Cardinal; third: Integer; fourth: Cardinal; fifth: Integer); cdecl;")
        );
        assert!(generated.unit.contains(&delphi_line_endings(
            "panic_boundary_unit_mixed_probe_PanicRaw(first, second, third, fourth, fifth, @PanicBuffer[0], SizeOf(PanicBuffer), @PanicWritten, @PanicRequired)"
        )));
        assert!(!generated.unit.contains("Result := PanicValue"));
    }

    #[test]
    fn rejects_invalid_panic_boundary_opt_ins() {
        let inv = panic_boundary_inventory();
        let error =
            generate_unit(&inv, DelphiConfig { x86_guard: Some(0x1234), panic_boundary_functions: vec!["missing_panic_boundary".into()], ..DelphiConfig::default() })
                .expect_err("missing function");
        assert!(error.to_string().contains("missing_panic_boundary"));

        let mut invalid = panic_boundary_inventory();
        let id = *invalid
            .functions
            .iter()
            .find(|(_, function)| function.name == "panic_boundary_probe")
            .map(|(id, _)| id)
            .expect("boundary function");
        invalid.functions.get_mut(&id).unwrap().signature.arguments.pop();
        let error =
            generate_unit(&invalid, DelphiConfig { x86_guard: Some(0x1234), panic_boundary_functions: vec!["panic_boundary_probe".into()], ..DelphiConfig::default() })
                .expect_err("invalid ABI");
        assert!(error.to_string().contains("canonical typed-result or unit diagnostic suffix"));

        let mut malformed_unit = inventory().register(function!(panic_boundary_unit_zero_probe)).validate();
        let id = *malformed_unit
            .functions
            .iter()
            .find(|(_, function)| function.name == "panic_boundary_unit_zero_probe")
            .map(|(id, _)| id)
            .expect("unit boundary function");
        malformed_unit.functions.get_mut(&id).unwrap().signature.arguments.pop();
        let error = generate_unit(
            &malformed_unit,
            DelphiConfig { x86_guard: Some(0x1234), panic_boundary_functions: vec!["panic_boundary_unit_zero_probe".into()], ..DelphiConfig::default() },
        )
        .expect_err("malformed unit diagnostic suffix");
        assert!(error.to_string().contains("canonical typed-result or unit diagnostic suffix"));

        let mut unsupported_unit_prefix = wire_inventory()
            .register(function!(panic_boundary_unit_many_probe))
            .register(function!(panic_boundary_i64_type_probe))
            .validate();
        let id = *unsupported_unit_prefix
            .functions
            .iter()
            .find(|(_, function)| function.name == "panic_boundary_unit_many_probe")
            .map(|(id, _)| id)
            .expect("unit boundary function");
        let managed_record_id = *unsupported_unit_prefix
            .types
            .iter()
            .find(|(_, ty)| ty.name == "WireProbe")
            .map(|(id, _)| id)
            .expect("WireProbe type");
        unsupported_unit_prefix.functions.get_mut(&id).expect("unit boundary function").signature.arguments[0].ty = managed_record_id;
        let generated = generate_unit(
            &unsupported_unit_prefix,
            DelphiConfig { x86_guard: Some(0x1234), panic_boundary_functions: vec!["panic_boundary_unit_many_probe".into()], ..DelphiConfig::default() },
        )
        .expect("nested owned raw input retains its ordinary caller contract");
        assert!(generated.unit.contains("first: WireProbe"));

        let mut reserved_unit_input = inventory().register(function!(panic_boundary_unit_many_probe)).validate();
        let id = *reserved_unit_input
            .functions
            .iter()
            .find(|(_, function)| function.name == "panic_boundary_unit_many_probe")
            .map(|(id, _)| id)
            .expect("unit boundary function");
        reserved_unit_input.functions.get_mut(&id).unwrap().signature.arguments[0].name = "required_out".into();
        let error = generate_unit(
            &reserved_unit_input,
            DelphiConfig { x86_guard: Some(0x1234), panic_boundary_functions: vec!["panic_boundary_unit_many_probe".into()], ..DelphiConfig::default() },
        )
        .expect_err("unit input collides with reserved suffix");
        assert!(error.to_string().contains("required_out"));

        let unit_void_raw = inventory().register(function!(panic_boundary_unit_void_raw_probe)).validate();
        let error = generate_unit(
            &unit_void_raw,
            DelphiConfig { x86_guard: Some(0x1234), panic_boundary_functions: vec!["panic_boundary_unit_void_raw_probe".into()], ..DelphiConfig::default() },
        )
        .expect_err("raw unit boundary must retain its u32 status");
        assert!(error.to_string().contains("canonical typed-result or unit diagnostic suffix"));

        let mut invalid_i32_raw_status = panic_boundary_inventory();
        let id = *invalid_i32_raw_status
            .functions
            .iter()
            .find(|(_, function)| function.name == "panic_boundary_probe")
            .map(|(id, _)| id)
            .expect("boundary function");
        let i32_id = *invalid_i32_raw_status
            .types
            .iter()
            .find(|(_, ty)| matches!(ty.kind, TypeKind::Primitive(Primitive::I32)))
            .map(|(id, _)| id)
            .expect("i32 type");
        invalid_i32_raw_status.functions.get_mut(&id).expect("boundary function").signature.rval = i32_id;
        let error = generate_unit(
            &invalid_i32_raw_status,
            DelphiConfig { x86_guard: Some(0x1234), panic_boundary_functions: vec!["panic_boundary_probe".into()], ..DelphiConfig::default() },
        )
        .expect_err("i32-result boundary must retain u32 raw status");
        assert!(error.to_string().contains("panic-boundary function panic_boundary_probe"));
        assert!(error.to_string().contains("canonical typed-result or unit diagnostic suffix"));

        let mut unsupported_prefix = wire_inventory()
            .register(function!(panic_boundary_probe))
            .register(function!(panic_boundary_i64_type_probe))
            .validate();
        let id = *unsupported_prefix
            .functions
            .iter()
            .find(|(_, function)| function.name == "panic_boundary_probe")
            .map(|(id, _)| id)
            .expect("boundary function");
        let managed_record_id = *unsupported_prefix
            .types
            .iter()
            .find(|(_, ty)| ty.name == "WireProbe")
            .map(|(id, _)| id)
            .expect("WireProbe type");
        unsupported_prefix.functions.get_mut(&id).unwrap().signature.arguments[0].ty = managed_record_id;
        let generated = generate_unit(
            &unsupported_prefix,
            DelphiConfig { x86_guard: Some(0x1234), panic_boundary_functions: vec!["panic_boundary_probe".into()], ..DelphiConfig::default() },
        )
        .expect("nested owned raw input retains its ordinary caller contract");
        assert!(generated.unit.contains("input: WireProbe"));

        let error = generate_unit(
            &inv,
            DelphiConfig {
                x86_guard: Some(0x1234),
                panic_boundary_functions: vec!["panic_boundary_probe".into(), "panic_boundary_probe".into()],
                ..DelphiConfig::default()
            },
        )
        .expect_err("duplicate opt-in");
        assert!(error.to_string().contains("duplicate panic-boundary"));

        let mut raw_collision = panic_boundary_inventory();
        let _ = raw_collision.register(function!(panic_boundary_probe_panic_raw));
        let raw_id = *raw_collision
            .functions
            .iter()
            .find(|(_, function)| function.name == "panic_boundary_probe_panic_raw")
            .map(|(id, _)| id)
            .expect("raw collision function");
        raw_collision.functions.get_mut(&raw_id).unwrap().name = "panic_boundary_probe_PanicRaw".into();
        let raw_collision = raw_collision.validate();
        let error = generate_unit(
            &raw_collision,
            DelphiConfig { x86_guard: Some(0x1234), panic_boundary_functions: vec!["panic_boundary_probe".into()], ..DelphiConfig::default() },
        )
        .expect_err("raw name collision");
        assert!(error.to_string().contains("Pascal identifier collision"));

        let mut type_collision = panic_boundary_inventory();
        let _ = type_collision.register(interoptopus::extra_type!(PanicBoundaryRawCollision));
        let raw_type_id = *type_collision
            .types
            .iter()
            .find(|(_, ty)| ty.name == "PanicBoundaryRawCollision")
            .map(|(id, _)| id)
            .expect("raw collision type");
        type_collision.types.get_mut(&raw_type_id).unwrap().name = "panic_boundary_probe_PanicRaw".into();
        let type_collision = type_collision.validate();
        let error = generate_unit(
            &type_collision,
            DelphiConfig { x86_guard: Some(0x1234), panic_boundary_functions: vec!["panic_boundary_probe".into()], ..DelphiConfig::default() },
        )
        .expect_err("raw type collision");
        assert!(error.to_string().contains("Pascal identifier collision"));

        let mut support_type_collision = panic_boundary_inventory();
        let _ = support_type_collision.register(interoptopus::extra_type!(EDelphiRustPanic));
        let support_type_id = *support_type_collision
            .types
            .iter()
            .find(|(_, ty)| ty.name == "EDelphiRustPanic")
            .map(|(id, _)| id)
            .expect("support collision type");
        support_type_collision.types.get_mut(&support_type_id).unwrap().name = "EDelphiRustPanic".into();
        let support_type_collision = support_type_collision.validate();
        let error = generate_unit(
            &support_type_collision,
            DelphiConfig { x86_guard: Some(0x1234), panic_boundary_functions: vec!["panic_boundary_probe".into()], ..DelphiConfig::default() },
        )
        .expect_err("support type collision");
        assert!(error.to_string().contains("Pascal identifier collision"));

        let mut local_collision = panic_boundary_inventory();
        let id = *local_collision
            .functions
            .iter()
            .find(|(_, function)| function.name == "panic_boundary_probe")
            .map(|(id, _)| id)
            .expect("boundary function");
        local_collision.functions.get_mut(&id).unwrap().signature.arguments[0].name = "PanicValue".into();
        let error = generate_unit(
            &local_collision,
            DelphiConfig { x86_guard: Some(0x1234), panic_boundary_functions: vec!["panic_boundary_probe".into()], ..DelphiConfig::default() },
        )
        .expect_err("local argument collision");
        assert!(error.to_string().contains("PanicValue"));

        let mut reserved_prefix = panic_boundary_inventory();
        let id = *reserved_prefix
            .functions
            .iter()
            .find(|(_, function)| function.name == "panic_boundary_probe")
            .map(|(id, _)| id)
            .expect("boundary function");
        reserved_prefix.functions.get_mut(&id).unwrap().signature.arguments[0].name = "buffer".into();
        let error = generate_unit(
            &reserved_prefix,
            DelphiConfig { x86_guard: Some(0x1234), panic_boundary_functions: vec!["panic_boundary_probe".into()], ..DelphiConfig::default() },
        )
        .expect_err("prefix collides with diagnostic suffix");
        assert!(error.to_string().contains("buffer"));

        let mut later_reserved_prefix = inventory().register(function!(panic_boundary_many_probe)).validate();
        let id = *later_reserved_prefix
            .functions
            .iter()
            .find(|(_, function)| function.name == "panic_boundary_many_probe")
            .map(|(id, _)| id)
            .expect("many-input boundary function");
        later_reserved_prefix.functions.get_mut(&id).unwrap().signature.arguments[3].name = "BuFfEr".into();
        let error = generate_unit(
            &later_reserved_prefix,
            DelphiConfig { x86_guard: Some(0x1234), panic_boundary_functions: vec!["panic_boundary_many_probe".into()], ..DelphiConfig::default() },
        )
        .expect_err("case-insensitive later prefix collision");
        assert!(error.to_string().contains("BuFfEr"));

        let mut suffix_prefix_collision = inventory().register(function!(panic_boundary_many_probe)).validate();
        let id = *suffix_prefix_collision
            .functions
            .iter()
            .find(|(_, function)| function.name == "panic_boundary_many_probe")
            .map(|(id, _)| id)
            .expect("many-input boundary function");
        suffix_prefix_collision.functions.get_mut(&id).unwrap().signature.arguments[1].name = "FIRST".into();
        let error = generate_unit(
            &suffix_prefix_collision,
            DelphiConfig { x86_guard: Some(0x1234), panic_boundary_functions: vec!["panic_boundary_many_probe".into()], ..DelphiConfig::default() },
        )
        .expect_err("case-insensitive suffix-to-prefix collision");
        assert!(error.to_string().contains("FIRST"));

        let mut suffix_suffix_collision = inventory().register(function!(panic_boundary_many_probe)).validate();
        let id = *suffix_suffix_collision
            .functions
            .iter()
            .find(|(_, function)| function.name == "panic_boundary_many_probe")
            .map(|(id, _)| id)
            .expect("many-input boundary function");
        suffix_suffix_collision.functions.get_mut(&id).unwrap().signature.arguments[9].name = "BUFFER".into();
        let error = generate_unit(
            &suffix_suffix_collision,
            DelphiConfig { x86_guard: Some(0x1234), panic_boundary_functions: vec!["panic_boundary_many_probe".into()], ..DelphiConfig::default() },
        )
        .expect_err("noncanonical panic diagnostic suffix name");
        assert!(error.to_string().contains("canonical typed-result or unit diagnostic suffix"), "{error}");

        let mut custom_suffix_names = inventory().register(function!(panic_boundary_many_probe)).validate();
        let id = *custom_suffix_names
            .functions
            .iter()
            .find(|(_, function)| function.name == "panic_boundary_many_probe")
            .map(|(id, _)| id)
            .expect("many-input boundary function");
        let arguments = &mut custom_suffix_names.functions.get_mut(&id).unwrap().signature.arguments;
        for (argument, custom_name) in arguments[5..]
            .iter_mut()
            .zip(["custom_result", "custom_buffer", "custom_capacity", "custom_written", "custom_required"])
        {
            argument.name = custom_name.into();
        }
        let error = generate_unit(
            &custom_suffix_names,
            DelphiConfig { x86_guard: Some(0x1234), panic_boundary_functions: vec!["panic_boundary_many_probe".into()], ..DelphiConfig::default() },
        )
        .expect_err("custom diagnostic suffix names are not canonical");
        assert!(error.to_string().contains("canonical typed-result or unit diagnostic suffix"));
    }
}
