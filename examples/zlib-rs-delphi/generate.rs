use interoptopus_delphi::{DelphiBackend, DelphiConfig, Target};
use std::{env, fs, path::PathBuf};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = env::args().skip(1).collect::<Vec<_>>();
    if args.len() != 2 {
        return Err("usage: generate OUTPUT_DIRECTORY X86_GUARD_FILE".into());
    }
    let output = PathBuf::from(&args[0]);
    let guard_path = PathBuf::from(&args[1]);
    let target = if cfg!(target_arch = "x86") { Target::X86 } else { Target::X64 };
    let mut config = DelphiConfig::for_target(target);
    config.unit_name = "ZlibRs".into();
    let arch = if matches!(target, Target::X86) { "win32" } else { "win64" };
    config.regeneration_command = Some(format!(r"pwsh -NoProfile -File examples\zlib-rs-delphi\build.ps1 -Arch {arch}"));
    if matches!(target, Target::X64) {
        config.x86_guard = Some(u64::from_str_radix(fs::read_to_string(&guard_path)?.trim(), 16)?);
    }
    let bindings = DelphiBackend::new(config).generate(&zlib_rs_delphi::ffi_inventory())?;
    fs::create_dir_all(&output)?;
    fs::write(output.join("ZlibRs.pas"), bindings.unit.replace('\n', "\r\n"))?;
    if matches!(target, Target::X86) {
        fs::write(guard_path, format!("{:016X}\n", bindings.guard))?;
    }
    Ok(())
}
