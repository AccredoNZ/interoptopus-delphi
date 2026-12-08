use std::{env, error::Error, ffi::OsString, fs, path::Path, process::Command};

fn run(command: &mut Command, log: &Path) -> Result<String, Box<dyn Error>> {
    let output = command.output()?;
    let mut bytes = output.stdout.clone();
    bytes.extend_from_slice(&output.stderr);
    fs::write(log, bytes)?;
    if !output.status.success() {
        return Err(format!("Command failed with {}. Log: {}", output.status, log.display()).into());
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = env::args_os().skip(1);
    let arch = args.next().unwrap_or_else(|| "--help".into());
    if arch == "--help" || arch == "-h" {
        println!("cargo run -p zlib-rs-delphi -- win32|win64 [--debug-symbols]");
        return Ok(());
    }
    let arch = match arch.to_str() {
        Some("win32") => "win32",
        Some("win64") => "win64",
        _ => return Err("Architecture must be win32 or win64".into()),
    };
    let mut tool = OsString::from("rust4delphi");
    let mut options = Vec::<OsString>::new();
    while let Some(arg) = args.next() {
        let key = arg.to_string_lossy().trim_start_matches('-').replace('-', "").to_ascii_lowercase();
        match key.as_str() {
            "debugsymbols" => options.push("--debug-symbols".into()),
            "rust4delphi" => tool = args.next().ok_or("Missing rust4delphi executable")?,
            "studio" | "msvctools" => {
                options.push(if key == "studio" { "--studio" } else { "--msvc-tools" }.into());
                options.push(args.next().ok_or("Missing toolchain path")?);
            }
            _ => return Err(format!("Unknown option: {}", arg.to_string_lossy()).into()),
        }
    }
    let example = Path::new(env!("CARGO_MANIFEST_DIR"));
    let repo = example.parent().and_then(Path::parent).ok_or("Missing repository root")?;
    let build = repo.join("target/zlib-rs-delphi").join(arch);
    let results = build.join("results");
    fs::create_dir_all(&results)?;
    let version = run(Command::new(&tool).arg("--version"), &results.join("version.log"))?;
    let numbers = version
        .strip_prefix("rust4delphi ")
        .ok_or("Unrecognized rust4delphi version")?
        .trim()
        .split('.')
        .map(str::parse::<u32>)
        .collect::<Result<Vec<_>, _>>()?;
    let [major, minor, patch] = numbers.as_slice() else {
        return Err("Unrecognized rust4delphi version".into());
    };
    if (*major, *minor, *patch) < (0, 1, 2) {
        return Err("rust4delphi 0.1.2 or later is required".into());
    }
    let guard = build.join("x86-api-guard.txt");
    let targets = if arch == "win32" {
        &["i686-pc-windows-msvc"][..]
    } else {
        &["i686-pc-windows-msvc", "x86_64-pc-windows-msvc"][..]
    };
    for target in targets {
        run(
            Command::new("cargo")
                .current_dir(repo)
                .args(["+1.97.0", "run", "--locked", "--manifest-path"])
                .arg(example.join("Cargo.toml"))
                .args(["--target", target, "--bin", "generate", "--"])
                .arg(&build)
                .arg(&guard),
            &results.join(format!("generate-{target}.log")),
        )?;
    }
    let bindings = fs::read(build.join("ZlibRs.pas"))?;
    if bindings
        .iter()
        .enumerate()
        .any(|(i, byte)| (*byte == b'\n' && (i == 0 || bindings[i - 1] != b'\r')) || (*byte == b'\r' && bindings.get(i + 1) != Some(&b'\n')))
    {
        return Err("Generated Pascal line endings are not CRLF".into());
    }
    let project = build.join("ZlibDemo.dpr");
    fs::copy(example.join("delphi/ZlibDemo.dpr"), &project)?;
    let output = run(
        Command::new(tool)
            .current_dir(repo)
            .arg("build")
            .arg(example)
            .args(["--arch", arch, "--build-root"])
            .arg(&build)
            .arg("--delphi-project")
            .arg(project)
            .arg("--run")
            .args(options),
        &results.join("build.log"),
    )?;
    print!("{output}");
    Ok(())
}
