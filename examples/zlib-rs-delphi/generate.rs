use interoptopus_delphi::{DelphiBackend, DelphiConfig, Target};
use std::{env, fs, path::PathBuf};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = env::args().skip(1).collect::<Vec<_>>();
    if args.len() != 1 {
        return Err("usage: generate OUTPUT_DIRECTORY".into());
    }
    let output = PathBuf::from(&args[0]);
    let target = if cfg!(target_arch = "x86") { Target::X86 } else { Target::X64 };
    let mut config = DelphiConfig::for_target(target);
    config.unit_name = "ZlibRs".into();
    let arch = if matches!(target, Target::X86) { "win32" } else { "win64" };
    config.regeneration_command = Some(format!("cargo run -p zlib-rs-delphi -- {arch}"));
    let bindings = DelphiBackend::new(config).generate(&zlib_rs_delphi::ffi_inventory())?;
    fs::create_dir_all(&output)?;
    fs::write(output.join("ZlibRs.pas"), bindings.unit)?;
    Ok(())
}
