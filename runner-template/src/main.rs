//! Phase 1 runner. It runs the proof inventory for both Windows targets.

use interoptopus_delphi::{DelphiBackend, DelphiConfig, Target};
use interoptopus_delphi_proof::ffi_inventory;
use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let options = parse_options(env::args().skip(1))?;
    let target = match options.get("target").map(String::as_str) {
        Some("i686-pc-windows-msvc") | Some("win32") => Target::X86,
        Some("x86_64-pc-windows-msvc") | Some("win64") => Target::X64,
        Some(value) => return Err(format!("unsupported target: {value}").into()),
        None => return Err("missing --target".into()),
    };
    let unit_name = options.get("unit-name").cloned().unwrap_or_else(|| "RustBindings".to_string());
    let output_unit = PathBuf::from(options.get("output-unit").ok_or("missing --output-unit")?);
    let actual_target = if cfg!(target_arch = "x86") {
        Target::X86
    } else if cfg!(target_arch = "x86_64") {
        Target::X64
    } else {
        return Err("runner requires an x86 or x86_64 Windows target".into());
    };
    if target != actual_target {
        return Err("--target does not match the compiled runner architecture".into());
    }
    let inventory = ffi_inventory();
    let mut config = DelphiConfig::for_target(target);
    config.unit_name = unit_name.clone();
    config.regeneration_command = options.get("regeneration-command").cloned();
    config.panic_boundary_functions = options
        .get("panic-boundary-function")
        .map(|names| names.split(',').map(str::trim).map(str::to_string).collect())
        .unwrap_or_default();
    config.panic_boundary_services = parse_panic_boundary_services(options.get("panic-boundary-service").map(String::as_str))?;
    match options.get("proof-token-service").map(String::as_str) {
        Some("enabled") => {
            config.token_service = Some(interoptopus_delphi::TokenService {
                class_name: "TProofTokenService".into(),
                create_function: "proof_service_create".into(),
                call_function: "proof_service_call".into(),
                dispose_function: "proof_service_dispose".into(),
            });
        }
        Some(value) => {
            return Err(format!("unsupported --proof-token-service value: {value}").into());
        }
        None => {}
    }
    if matches!(target, Target::X64) {
        let path = options.get("guard-input").ok_or("x86 guard input is required before x64 emission")?;
        let text = fs::read_to_string(path)?;
        let parts: Vec<_> = text.split_whitespace().collect();
        if parts.len() != 2 || parts[0] != "i686-pc-windows-msvc" || parts[1].len() != 16 {
            return Err("invalid i686 guard file".into());
        }
        config.x86_guard = Some(u64::from_str_radix(parts[1], 16)?);
    }
    if let Some(fixture) = options.get("fixture") {
        let compiled = match fixture.as_str() {
            "stale-guard" => cfg!(feature = "stale-api"),
            "unregistered-export" => cfg!(feature = "unregistered-export"),
            "async-type" => cfg!(feature = "async-type"),
            "normal" => true,
            _ => return Err(format!("unsupported runner fixture: {fixture}").into()),
        };
        if !compiled {
            return Err(format!("runner was not compiled for fixture: {fixture}").into());
        }
    }
    let backend = DelphiBackend::new(config);
    let backend = match options.get("extra-native-declarations") {
        Some(path) => backend.with_native_declarations(fs::read_to_string(path)?),
        None => backend,
    };
    let generated = backend.generate(&inventory)?;
    fs::create_dir_all(output_unit.parent().unwrap_or_else(|| Path::new(".")))?;
    fs::write(&output_unit, generated.unit.replace("\n", "\r\n"))?;
    if let Some(path) = options.get("layout-manifest") {
        let manifest = if matches!(target, Target::X64) {
            generated.layout_x64.to_json()
        } else {
            generated.layout_x86.to_json()
        };
        fs::write(path, manifest)?;
    }
    if let Some(path) = options.get("layout-check-program") {
        let manifest = if matches!(target, Target::X64) {
            &generated.layout_x64
        } else {
            &generated.layout_x86
        };
        fs::write(path, interoptopus_delphi::generate_layout_check_program(&unit_name, manifest, manifest).replace("\n", "\r\n"))?;
    }
    if let Some(path) = options.get("guard-output") {
        fs::write(path, format!("{} {:016X}\n", if target == Target::X86 { "i686-pc-windows-msvc" } else { "x86_64-pc-windows-msvc" }, generated.guard))?;
    }
    if let Some(path) = options.get("rust-layout-report") {
        fs::write(path, interoptopus_delphi_proof::compiler_layout_report())?;
    }
    if let Some(path) = options.get("registration-report") {
        let mut names: Vec<_> = inventory.functions.values().map(|function| function.name.as_str()).collect();
        names.sort_unstable();
        fs::write(path, names.join("\n") + "\n")?;
    }
    Ok(())
}

fn parse_options<I>(args: I) -> Result<BTreeMap<String, String>, Box<dyn std::error::Error>>
where
    I: IntoIterator<Item = String>,
{
    let values: Vec<String> = args.into_iter().collect();
    let mut options = BTreeMap::new();
    let mut index = 0;
    while index < values.len() {
        let key = values[index].strip_prefix("--").ok_or("runner options must start with --")?.to_string();
        if ![
            "target",
            "unit-name",
            "output-unit",
            "extra-native-declarations",
            "guard-input",
            "guard-output",
            "layout-manifest",
            "layout-check-program",
            "registration-report",
            "rust-layout-report",
            "fixture",
            "regeneration-command",
            "panic-boundary-function",
            "panic-boundary-service",
            "proof-token-service",
        ]
        .contains(&key.as_str())
        {
            return Err(format!("unknown runner option: --{key}").into());
        }
        let value = values.get(index + 1).ok_or_else(|| format!("missing value for --{key}"))?.clone();
        if options.insert(key.clone(), value).is_some() {
            return Err(format!("duplicate runner option: --{key}").into());
        }
        index += 2;
    }
    Ok(options)
}

fn parse_panic_boundary_services(value: Option<&str>) -> Result<Vec<String>, String> {
    match value {
        None => Ok(Vec::new()),
        Some(names) if !names.is_empty() && names.trim() == names => {
            let parsed: Vec<_> = names.split(',').collect();
            if parsed.iter().any(|name| name.is_empty() || name.trim() != *name) {
                return Err("--panic-boundary-service requires exact comma-separated service names".to_string());
            }
            let mut unique = parsed.clone();
            unique.sort_unstable();
            if unique.windows(2).any(|pair| pair[0] == pair[1]) {
                return Err("--panic-boundary-service contains a duplicate service name".to_string());
            }
            Ok(parsed.into_iter().map(str::to_string).collect())
        }
        Some(_) => Err("--panic-boundary-service requires exact comma-separated service names".to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::{parse_options, parse_panic_boundary_services};

    #[test]
    fn panic_boundary_service_selection_is_exact_and_optional() {
        assert_eq!(parse_panic_boundary_services(None).unwrap(), Vec::<String>::new());
        assert_eq!(parse_panic_boundary_services(Some("CallbackCtorService")).unwrap(), vec!["CallbackCtorService".to_string()]);
        assert_eq!(
            parse_panic_boundary_services(Some("CallbackCtorService,UniqueZstService")).unwrap(),
            vec!["CallbackCtorService".to_string(), "UniqueZstService".to_string()]
        );
    }

    #[test]
    fn malformed_panic_boundary_service_selection_is_rejected() {
        for value in ["", " CallbackCtorService", "CallbackCtorService ", "A,,B", ",A", "A,", "A, B", "A,A"] {
            assert!(parse_panic_boundary_services(Some(value)).is_err());
        }
    }

    #[test]
    fn duplicate_or_missing_panic_boundary_service_selection_is_rejected() {
        assert!(
            parse_options([
                "--panic-boundary-service".to_string(),
                "CallbackCtorService".to_string(),
                "--panic-boundary-service".to_string(),
                "CallbackCtorService".to_string(),
            ])
            .is_err()
        );
        assert!(parse_options(["--panic-boundary-service".to_string()]).is_err());
    }

    #[test]
    fn optional_native_declaration_file_is_accepted_once() {
        let options = parse_options(["--extra-native-declarations".to_string(), "native.inc".to_string()]).expect("native declaration option");
        assert_eq!(options.get("extra-native-declarations").unwrap(), "native.inc");
        assert!(
            parse_options([
                "--extra-native-declarations".to_string(),
                "one.inc".to_string(),
                "--extra-native-declarations".to_string(),
                "two.inc".to_string(),
            ])
            .is_err()
        );
    }
}
