use crate::{Arch, Result};
use regex::Regex;
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

fn read(path: &Path) -> Result<String> {
    Ok(fs::read_to_string(path)?.trim_start_matches('\u{feff}').to_owned())
}
fn number(value: &Value, key: &str) -> Result<u64> {
    value[key].as_u64().ok_or_else(|| format!("Missing numeric field {key}").into())
}
fn label<'a>(value: &'a Value, key: &str) -> Result<&'a str> {
    value[key].as_str().ok_or_else(|| format!("Missing text field {key}").into())
}
fn array<'a>(value: &'a Value, key: &str) -> Result<&'a Vec<Value>> {
    value[key].as_array().ok_or_else(|| format!("Missing array {key}").into())
}

pub fn delphi(manifest: &Path, actual: &Path) -> Result<String> {
    let manifest: Value = serde_json::from_str(&read(manifest)?)?;
    delphi_text(&manifest, &read(actual)?)?;
    Ok("PASS Delphi layout sizes, field offsets and enclosing-record alignment".into())
}
fn delphi_text(manifest: &Value, actual: &str) -> Result<()> {
    for entry in array(manifest, "types")? {
        let name = label(entry, "name")?;
        let prefix = format!("{name}#{}", label(entry, "id")?);
        for (key, expected) in [("size", "size"), ("alignment", "enclosing_value_offset"), ("enclosing_size", "enclosing_size")] {
            measured(actual, &format!(r"(?m)^LAYOUT {} {key}=(\d+)\s*$", regex::escape(&prefix)), number(entry, expected)?, &format!("layout mismatch {name} {key}"))?;
        }
        for field in array(entry, "fields")? {
            let name = format!("{prefix}.{}", label(field, "name")?);
            measured(actual, &format!(r"(?m)^LAYOUT {} offset=(\d+)\s*$", regex::escape(&name)), number(field, "offset")?, &format!("layout mismatch {name}"))?;
        }
    }
    Ok(())
}
fn measured(text: &str, pattern: &str, expected: u64, diagnostic: &str) -> Result<()> {
    let pattern = Regex::new(pattern)?;
    let measured = pattern.captures(text).and_then(|c| c.get(1)).map(|v| v.as_str().parse::<u64>()).transpose()?;
    if measured != Some(expected) {
        return Err(format!("{diagnostic}: expected {expected}, measured {measured:?}").into());
    }
    Ok(())
}

pub fn registration(symbols: &Path, inventory: &Path, exclusions: &Path, arch: Arch) -> Result<String> {
    let inventory: BTreeSet<_> = read(inventory)?.lines().map(str::to_owned).collect();
    let exclusions: Value = serde_json::from_str(&read(exclusions)?)?;
    registration_text(&read(symbols)?, &inventory, &exclusions, arch)
}
fn registration_text(symbols: &str, inventory: &BTreeSet<String>, exclusions: &Value, arch: Arch) -> Result<String> {
    let identifier = Regex::new(r"^[A-Za-z_][A-Za-z0-9_]*$")?;
    let mut excluded = BTreeSet::new();
    for item in exclusions.as_array().ok_or("Exclusions must be an array")? {
        let symbol = label(item, "symbol")?;
        if label(item, "source")?.is_empty() || !identifier.is_match(symbol) {
            return Err("Each exact exclusion requires its source attribution".into());
        }
        excluded.insert(symbol.to_owned());
    }
    let pattern = Regex::new(r"^\s*[0-9A-Fa-f]+ T (\S+)\s*$")?;
    let exports: BTreeSet<String> = symbols
        .lines()
        .filter_map(|line| pattern.captures(line))
        .map(|c| {
            let symbol = &c[1];
            if arch == Arch::Win32 { symbol.strip_prefix('_').unwrap_or(symbol) } else { symbol }.to_owned()
        })
        .collect();
    let mut errors = Vec::new();
    for symbol in inventory.difference(&exports) {
        errors.push(format!("registered export missing from object: {symbol}"));
    }
    for symbol in exports.difference(inventory).filter(|s| !excluded.contains(*s)) {
        errors.push(format!("unregistered export: {symbol}"));
    }
    if !errors.is_empty() {
        return Err(errors.join("\n").into());
    }
    Ok(format!("PASS registration exports={} registered={} exact_exclusions={}", exports.len(), inventory.len(), excluded.len()))
}

#[derive(Debug, Default)]
struct Layout {
    size: u64,
    alignment: u64,
    fields: BTreeMap<String, u64>,
}
fn parse_sizes(text: &str) -> Result<BTreeMap<String, Layout>> {
    let header = Regex::new(r"^print-type-size type: `(.+)`: (\d+) bytes, alignment: (\d+) bytes")?;
    let discriminant_pattern = Regex::new(r"^print-type-size\s+discriminant: (\d+) bytes")?;
    let variant_pattern = Regex::new(r"^print-type-size\s+variant `(.+)`:")?;
    let padding_pattern = Regex::new(r"^print-type-size\s+padding: (\d+) bytes")?;
    let field_pattern = Regex::new(r"^print-type-size\s+field `\.(.+)`: (\d+) bytes")?;
    let mut types = BTreeMap::<String, Layout>::new();
    let mut current = None;
    let mut offset: u64 = 0;
    let mut variant = None;
    let mut discriminant = 0;
    for line in text.lines() {
        if let Some(c) = header.captures(line) {
            let name = c[1].to_owned();
            types
                .entry(name.clone())
                .or_insert(Layout { size: c[2].parse()?, alignment: c[3].parse()?, fields: BTreeMap::new() });
            current = Some(name);
            offset = 0;
            discriminant = 0;
            variant = None;
            continue;
        }
        let Some(layout) = current.as_ref().and_then(|name| types.get_mut(name)) else {
            continue;
        };
        if let Some(c) = discriminant_pattern.captures(line) {
            discriminant = c[1].parse()?;
            layout.fields.insert("Tag".into(), 0);
            offset = discriminant;
        }
        if let Some(c) = variant_pattern.captures(line) {
            variant = Some(c[1].to_owned());
            offset = discriminant;
        }
        if let Some(c) = padding_pattern.captures(line) {
            offset = offset.checked_add(c[1].parse()?).ok_or("Compiler padding overflow")?;
        }
        if let Some(c) = field_pattern.captures(line) {
            let mut member = c[1].to_owned();
            if member == "0"
                && let Some(variant) = &variant
            {
                member = match variant.as_str() {
                    "Some" => "Value".into(),
                    "Ok" => "OkValue".into(),
                    "Err" => "ErrValue".into(),
                    other => format!("{other}Value"),
                };
            }
            layout.fields.insert(member, offset);
            offset = offset.checked_add(c[2].parse()?).ok_or("Compiler field size overflow")?;
        }
    }
    Ok(types)
}
fn split_generic(name: &str) -> Option<(&str, Vec<&str>)> {
    let opening = name.find('<')?;
    if !name.ends_with('>') {
        return None;
    }
    let mut depth = 0_u32;
    let mut start = opening + 1;
    let mut args = Vec::new();
    for (index, c) in name.char_indices().skip_while(|(index, _)| *index < opening) {
        match c {
            '<' => depth += 1,
            '>' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 && index != name.len() - 1 {
                    return None;
                }
            }
            ',' if depth == 1 => {
                args.push(name[start..index].trim());
                start = index + 1;
            }
            _ => {}
        }
    }
    if depth != 0 {
        return None;
    }
    args.push(name[start..name.len() - 1].trim());
    Some((&name[..opening], args))
}
fn rust_name(name: &str, wire_inner: bool) -> String {
    let known = match name {
        "String" if wire_inner => Some("std::string::String"),
        "String" => Some("interoptopus::ffi::String"),
        "Version" => Some("interoptopus::pattern::guard::Version"),
        "Currency" => Some("interoptopus_delphi_types::Currency"),
        "TDateTime" => Some("interoptopus_delphi_types::TDateTime"),
        "ByteBool" => Some("interoptopus_delphi_types::ByteBool"),
        "WordBool" => Some("interoptopus_delphi_types::WordBool"),
        "LongBool" => Some("interoptopus_delphi_types::LongBool"),
        "Bool" => Some("interoptopus::ffi::Bool"),
        "CChar" => Some("interoptopus::ffi::CChar"),
        "CStrPtr" => Some("interoptopus::ffi::CStrPtr<'_>"),
        "ServiceCreationCallback" => Some("service_disposal::ServiceCreationCallback"),
        "c_void" => Some("std::ffi::c_void"),
        "*const T" => Some("*const u8"),
        "*mut T" => Some("*mut u8"),
        _ => None,
    };
    if let Some(name) = known {
        return name.into();
    }
    if let Some((outer, args)) = split_generic(name) {
        if outer == "Wire" {
            return format!("interoptopus::wire::Wire<{}>", rust_name(args[0], true));
        }
        if wire_inner && ["Vec", "Option", "HashMap"].contains(&outer) {
            let qualified = match outer {
                "Vec" => "std::vec::Vec",
                "Option" => "std::option::Option",
                _ => "std::collections::HashMap",
            };
            return format!("{qualified}<{}>", args.iter().map(|arg| rust_name(arg, true)).collect::<Vec<_>>().join(", "));
        }
        let args: Vec<_> = args
            .iter()
            .map(|arg| {
                rust_name(
                    &if outer == "Result" {
                        arg.replace("*const T", "*const ProbeService")
                    } else {
                        (*arg).to_owned()
                    },
                    false,
                )
            })
            .collect();
        if ["Result", "Option", "Vec"].contains(&outer) {
            return format!("interoptopus::ffi::{outer}<{}>", if outer == "Result" { args.join(", ") } else { args[0].clone() });
        }
        if ["Slice", "SliceMut"].contains(&outer) {
            return format!("interoptopus::ffi::{outer}<'_, {}>", args[0]);
        }
    }
    if name.starts_with("extern \"C\" fn(") {
        return name.strip_suffix(" -> ()").unwrap_or(name).into();
    }
    name.into()
}

pub fn rust(manifest: &Path, report: &Path, compiler: &Path) -> Result<String> {
    let manifest: Value = serde_json::from_str(&read(manifest)?)?;
    rust_text(&manifest, &read(report)?, &parse_sizes(&read(compiler)?)?)?;
    Ok("PASS model, compiled Rust, print-type-sizes and enclosing-record layouts".into())
}
fn rust_text(manifest: &Value, report: &str, sizes: &BTreeMap<String, Layout>) -> Result<()> {
    for entry in array(manifest, "types")? {
        let name = label(entry, "name")?;
        let pattern = Regex::new(&format!(r"(?m)^RUST {} size=(\d+) alignment=(\d+) enclosing_value_offset=(\d+) enclosing_size=(\d+)\r?$", regex::escape(name)))?;
        let measured = pattern.captures(report).ok_or_else(|| format!("Rust layout report omitted {name}"))?;
        for (index, key) in ["size", "alignment", "enclosing_value_offset", "enclosing_size"].iter().enumerate() {
            if measured[index + 1].parse::<u64>()? != number(entry, key)? {
                return Err(format!("Rust layout mismatch {name}.{key}").into());
            }
        }
        let reference_name = rust_name(name, false);
        let enclosing_name = format!("compiler_layout::Enclosing<{reference_name}>");
        let enclosing = sizes.get(&enclosing_name).ok_or_else(|| format!("-Zprint-type-sizes omitted {enclosing_name}"))?;
        if enclosing.size != number(entry, "enclosing_size")?
            || enclosing.alignment != number(entry, "alignment")?
            || enclosing.fields.get("payload") != Some(&number(entry, "enclosing_value_offset")?)
        {
            return Err(format!("Compiler enclosing layout mismatch {name}").into());
        }
        let reference = sizes.get(&reference_name);
        let fields = array(entry, "fields")?;
        let callback_fields = fields.iter().any(|f| f["name"] == "Callback") && fields.iter().any(|f| f["name"] == "Destructor");
        let wire = name.starts_with("Wire<");
        let field_reference = if wire {
            sizes
                .get("interoptopus::wire::buffer::WireBuffer")
                .or_else(|| sizes.get("interoptopus::wire::WireBuffer"))
        } else {
            reference
        };
        for field in fields {
            let field_name = label(field, "name")?;
            let pattern = Regex::new(&format!(r"(?m)^FIELD {} offset=(\d+)\r?$", regex::escape(&format!("{name}.{field_name}"))))?;
            if let Some(c) = pattern.captures(report)
                && c[1].parse::<u64>()? != number(field, "offset")?
            {
                return Err(format!("Rust field offset mismatch {name}.{field_name}").into());
            }
            let layout = field_reference.ok_or_else(|| format!("-Zprint-type-sizes omitted record {reference_name}"))?;
            let member = match field_name {
                "Data" if callback_fields || wire || name.starts_with("Slice<") || name.starts_with("SliceMut<") => "data",
                "Data" => "ptr",
                "Len" => "len",
                "Capacity" => "capacity",
                "Callback" => "callback",
                "Destructor" => "destructor",
                other => other,
            };
            if layout.fields.get(member) != Some(&number(field, "offset")?) {
                return Err(format!("Compiler field offset mismatch {name}.{field_name}").into());
            }
        }
        if let Some(reference) = reference
            && (reference.size != number(entry, "size")? || reference.alignment != number(entry, "alignment")?)
        {
            return Err(format!("Compiler type layout mismatch {name}").into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn registration_checks_missing_extra_decorated_and_excluded_exports() {
        let inventory = BTreeSet::from(["registered".into()]);
        let exclusions = json!([{"symbol":"runtime", "source":"runtime.rs:1"}]);
        assert!(registration_text("00 T _registered\n01 T _runtime", &inventory, &exclusions, Arch::Win32).is_ok());
        assert!(registration_text("00 T registered", &inventory, &json!([]), Arch::Win64).is_ok());
        assert!(
            registration_text("00 T extra", &inventory, &exclusions, Arch::Win64)
                .unwrap_err()
                .to_string()
                .contains("registered export missing")
        );
        assert!(
            registration_text("00 T registered\n01 T proof_omitted_export", &inventory, &exclusions, Arch::Win64)
                .unwrap_err()
                .to_string()
                .contains("unregistered export: proof_omitted_export")
        );
        assert!(registration_text("00 T registered", &inventory, &json!([{"symbol":"bad", "source":""}]), Arch::Win64).is_err());
    }
    #[test]
    fn delphi_layout_rejects_wrong_sizes_fields_alignment_and_missing_measurements() {
        let model = json!({"types":[{"name":"R", "id":"1", "size":4, "enclosing_value_offset":4, "enclosing_size":8, "fields":[{"name":"X", "offset":0}]}]});
        let actual = "LAYOUT R#1 size=4\nLAYOUT R#1 alignment=4\nLAYOUT R#1 enclosing_size=8\nLAYOUT R#1.X offset=0\n";
        assert!(delphi_text(&model, actual).is_ok());
        for mutation in [
            actual.replace("size=4", "size=5"),
            actual.replace("alignment=4", "alignment=8"),
            actual.replace("offset=0", "offset=1"),
            actual.replace("enclosing_size=8", "enclosing_size=9"),
            String::new(),
        ] {
            assert!(delphi_text(&model, &mutation).is_err());
        }
    }
    #[test]
    fn compiler_layout_parses_padding_enum_variants_and_rejects_corruption() {
        let evidence = "print-type-size type: `compiler_layout::Enclosing<R>`: 8 bytes, alignment: 4 bytes\nprint-type-size field `.before`: 1 bytes\nprint-type-size padding: 3 bytes\nprint-type-size field `.payload`: 4 bytes\nprint-type-size type: `R`: 4 bytes, alignment: 4 bytes\nprint-type-size field `.X`: 4 bytes\nprint-type-size type: `Result`: 8 bytes, alignment: 4 bytes\nprint-type-size discriminant: 1 bytes\nprint-type-size variant `Ok`:\nprint-type-size padding: 3 bytes\nprint-type-size field `.0`: 4 bytes\n";
        let sizes = parse_sizes(evidence).expect("compiler evidence");
        assert_eq!(sizes["Result"].fields["OkValue"], 4);
        let model =
            json!({"types":[{"name":"R", "id":"1", "size":4, "alignment":4, "enclosing_value_offset":4, "enclosing_size":8, "fields":[{"name":"X", "offset":0}]}]});
        let report = "RUST R size=4 alignment=4 enclosing_value_offset=4 enclosing_size=8\nFIELD R.X offset=0\n";
        assert!(rust_text(&model, report, &sizes).is_ok());
        assert!(rust_text(&model, &report.replace("offset=0", "offset=1"), &sizes).is_err());
        assert!(rust_text(&model, report, &parse_sizes(&evidence.replace("padding: 3", "padding: 2")).expect("mutated evidence")).is_err());
        assert!(rust_text(&model, report, &BTreeMap::new()).is_err());
        assert!(rust_text(&model, &report.replace("size=4", "size=8"), &sizes).is_err());
    }
    #[test]
    fn compiler_names_cover_wire_nested_generics_slices_and_service_pointers() {
        assert_eq!(
            rust_name("Wire<HashMap<String, Vec<Option<u32>>>>", false),
            "interoptopus::wire::Wire<std::collections::HashMap<std::string::String, std::vec::Vec<std::option::Option<u32>>>>"
        );
        assert_eq!(rust_name("Slice<u8>", false), "interoptopus::ffi::Slice<'_, u8>");
        assert_eq!(rust_name("Result<*const T, IxError>", false), "interoptopus::ffi::Result<*const ProbeService, IxError>");
        assert_eq!(rust_name("extern \"C\" fn(u32) -> ()", false), "extern \"C\" fn(u32)");
    }
}
