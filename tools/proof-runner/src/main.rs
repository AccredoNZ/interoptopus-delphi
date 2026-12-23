mod checks;
mod disk;
mod panic_host;

use regex::Regex;
use serde_json::Value;
use std::{
    env,
    error::Error,
    ffi::OsString,
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    process::Command,
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;
const UNIT: &str = "InteroptopusDelphiProof";
const ASYNC_DIAGNOSTIC: &str = "Error: UnsupportedType(\"AsyncCallback<u32>\")";
const FULL_MARKERS: &[&str] = &[
    "AC2 raw declarations passed",
    "AC4 managed wrappers passed",
    "AC5 managed Result and nil service passed",
    "AC6 callback containment and Drop passed",
    "AC8 Wire ownership and record keys passed",
    "AC9 same-bits Wire values passed",
    "PASS service constructor names Create World FromInput",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Arch {
    Win32,
    Win64,
}
impl Arch {
    fn name(self) -> &'static str {
        match self {
            Self::Win32 => "win32",
            Self::Win64 => "win64",
        }
    }
    fn target(self) -> &'static str {
        match self {
            Self::Win32 => "i686-pc-windows-msvc",
            Self::Win64 => "x86_64-pc-windows-msvc",
        }
    }
    fn compiler(self) -> &'static str {
        match self {
            Self::Win32 => "dcc32.exe",
            Self::Win64 => "dcc64.exe",
        }
    }
}

struct Proof {
    root: PathBuf,
    build: PathBuf,
    kit: PathBuf,
    studio: PathBuf,
    tool: OsString,
    rustc: Option<OsString>,
    arch: Arch,
    full: bool,
    unwind: bool,
}

impl Proof {
    fn results(&self) -> PathBuf {
        self.build.join("results")
    }

    fn run(&self, name: &str, command: &mut Command, failure: Option<(Option<i32>, &str)>) -> Result<String> {
        if let Some(rustc) = &self.rustc {
            command.env("RUSTC", rustc);
        }
        let log = self.results().join(format!("{name}.log"));
        let mut commands = OpenOptions::new().create(true).append(true).open(self.results().join("proof-commands.log"))?;
        writeln!(commands, "COMMAND {name}: {command:?}")?;
        println!("{name}");
        let output = command.output().map_err(|e| format!("{name}: {e}"))?;
        let mut bytes = output.stdout;
        bytes.extend_from_slice(&output.stderr);
        fs::write(&log, &bytes)?;
        writeln!(commands, "EXIT {name}: {}", output.status)?;
        let text = String::from_utf8_lossy(&bytes).into_owned();
        match failure {
            Some((code, diagnostic)) => {
                if output.status.success() {
                    return Err(format!("{name} unexpectedly passed").into());
                }
                if let Some(code) = code
                    && output.status.code() != Some(code)
                {
                    return Err(format!("{name} returned {}, expected {code}", output.status).into());
                }
                require(&text, diagnostic)?;
            }
            None if !output.status.success() => return Err(format!("{name} failed with {}. Log: {}", output.status, log.display()).into()),
            None => {}
        }
        Ok(text)
    }

    fn check(&self, name: &str, result: Result<String>, failure: Option<&str>) -> Result<()> {
        let text = match (result, failure) {
            (Ok(_), Some(_)) => return Err(format!("{name} unexpectedly passed").into()),
            (Ok(text), None) => text,
            (Err(error), expected) => {
                let text = error.to_string();
                fs::write(self.results().join(format!("{name}.log")), &text)?;
                if let Some(marker) = expected {
                    require(&text, marker)?;
                    text
                } else {
                    return Err(error);
                }
            }
        };
        fs::write(self.results().join(format!("{name}.log")), text)?;
        println!("{name}");
        Ok(())
    }
    fn cargo(&self) -> Command {
        let mut command = Command::new("cargo");
        command.arg("+1.99.1").current_dir(&self.root);
        command
    }

    fn generate(&self, arch: Arch, prefix: &str, feature: Option<&str>, panic: bool) -> Result<()> {
        let files = Generated::new(&self.build, prefix);
        // Force fresh compiler evidence rather than accepting a cached generator run.
        self.run(
            &format!("refresh-layout-{}-{prefix}", arch.name()),
            self.cargo()
                .args(["clean", "--locked", "--manifest-path"])
                .arg(self.root.join("runner-template/Cargo.toml"))
                .args(["--package", "interoptopus-delphi-proof", "--target", arch.target()]),
            None,
        )?;
        let mut command = self.cargo();
        command
            .args(["run", "--jobs", "1", "--locked", "--manifest-path"])
            .arg(self.root.join("runner-template/Cargo.toml"))
            .args(["--target", arch.target()]);
        if let Some(feature) = feature {
            command.args(["--features", feature]);
        }
        command
            .args(["--", "--target", arch.target(), "--unit-name", UNIT, "--output-unit"])
            .arg(files.unit(arch))
            .arg("--layout-manifest")
            .arg(files.layout(arch))
            .arg("--layout-check-program")
            .arg(files.program(arch))
            .arg("--registration-report")
            .arg(files.registration(arch));
        if arch == Arch::Win32 {
            command.arg("--guard-output").arg(files.guard());
        } else {
            command.arg("--guard-input").arg(if feature == Some("async-type") {
                Generated::new(&self.build, "primary").guard()
            } else {
                files.guard()
            });
        }
        let mut regeneration = format!("cargo run -p delphi-proof-runner -- win64 --suite {}", if self.full { "full" } else { "declarations" });
        if panic {
            command.args([
                "--panic-boundary-function",
                include_str!("panic_functions.txt").trim(),
                "--panic-boundary-service",
                "CallbackCtorService,UniqueZstService,SharedZstService",
                "--proof-token-service",
                "enabled",
            ]);
            regeneration.push_str(" --panic-unwind");
        }
        command.args(["--regeneration-command", &regeneration]);
        if feature != Some("async-type") {
            command.arg("--rust-layout-report").arg(files.layout(arch).with_extension("json.rust.txt"));
        }
        command
            .env("RUSTC_BOOTSTRAP", "1")
            .env("RUSTFLAGS", format!("{} -Z print-type-sizes", env::var("RUSTFLAGS").unwrap_or_default()));
        self.run(&format!("runner-{}-{prefix}", arch.name()), &mut command, (feature == Some("async-type")).then_some((None, ASYNC_DIAGNOSTIC)))?;
        if feature == Some("async-type") {
            for file in [files.unit(arch), files.layout(arch)] {
                if file.exists() {
                    return Err(format!("Rejected AsyncCallback generation emitted {}", file.display()).into());
                }
            }
        } else {
            for file in [files.unit(arch), files.program(arch)] {
                check_crlf(&fs::read(file)?)?;
            }
        }
        Ok(())
    }

    fn native_build(&self, manifest: &Path, project: &Path, directory: &Path, name: &str) -> Result<NativeBuild> {
        let mut command = Command::new(&self.tool);
        command
            .current_dir(&self.root)
            .args(["build", "--arch", self.arch.name(), "--crate-manifest"])
            .arg(manifest)
            .arg("--delphi-project")
            .arg(project)
            .args([
                "--library-name",
                "interoptopus_delphi_proof",
                "--entry-symbol",
                "rust_add",
                "--delphi-allocator",
                "--build-root",
            ])
            .arg(directory)
            .arg("--studio")
            .arg(&self.studio);
        if self.unwind {
            command.arg("--panic-unwind");
        }
        self.run(name, &mut command, None)?;
        NativeBuild::read(directory)
    }

    fn registration(&self, native: &NativeBuild, report: &Path, name: &str, rejected: bool) -> Result<()> {
        self.run(
            &format!("{name}-defined-symbols"),
            Command::new(self.studio.join("bin64/llvm-nm.exe"))
                .args(["--defined-only", "--extern-only"])
                .arg(&native.main),
            None,
        )?;
        self.check(
            &format!("{name}-registration"),
            checks::registration(&self.results().join(format!("{name}-defined-symbols.log")), report, &self.root.join("proof/registration-exclusions.json"), self.arch),
            rejected.then_some("proof_omitted_export"),
        )?;
        Ok(())
    }

    fn compile_layout(&self, directory: &Path, name: &str) -> Result<()> {
        self.run(
            &format!("{name}-compile"),
            Command::new(self.studio.join("bin").join(self.arch.compiler()))
                .current_dir(directory)
                .args(["--no-config", "-B", "-DDELPHI_RUST_ALLOCATOR"])
                .arg(format!("-U{}/lib/{}/release", self.studio.display(), self.arch.name()))
                .arg("RustLayoutCheck.dpr"),
            None,
        )?;
        // The kit completes thread-local storage after the Delphi link.
        let completed = directory.join("RustLayoutCheck-completed.exe");
        self.run(
            &format!("{name}-thread-local"),
            Command::new(&self.tool)
                .arg("exe")
                .arg(directory.join("RustLayoutCheck.exe"))
                .arg(&completed)
                .arg("0"),
            None,
        )?;
        self.run(&format!("{name}-run"), &mut Command::new(completed), None)?;
        Ok(())
    }

    fn layouts(&self, files: &Generated, native: &NativeBuild) -> Result<()> {
        let directory = self.build.join("layout");
        fs::create_dir_all(&directory)?;
        fs::copy(files.unit(Arch::Win64), directory.join(format!("{UNIT}.pas")))?;
        for include in ["runtime.inc", "bindings.inc"] {
            fs::copy(self.build.join(include), directory.join(include))?;
        }
        fs::copy(&native.final_object, directory.join("rust.obj"))?;
        fs::copy(files.program(self.arch), directory.join("RustLayoutCheck.dpr"))?;
        self.compile_layout(&directory, "layout")?;
        self.check("layout-compare", checks::delphi(&files.layout(self.arch), &self.results().join("layout-run.log")), None)?;
        self.check(
            "independent-rust-layout-compare",
            checks::rust(
                &files.layout(self.arch),
                &files.layout(self.arch).with_extension("json.rust.txt"),
                &self.results().join(format!("runner-{}-primary.log", self.arch.name())),
            ),
            None,
        )?;
        let unit = directory.join(format!("{UNIT}.pas"));
        let original = fs::read_to_string(&unit)?;
        fs::write(&unit, mutate_layout(&original, self.arch)?)?;
        self.compile_layout(&directory, "negative-layout")?;
        let result =
            self.check("negative-layout-offset", checks::delphi(&files.layout(self.arch), &self.results().join("negative-layout-run.log")), Some("layout mismatch"));
        fs::write(unit, original)?;
        result?;
        Ok(())
    }

    fn control(&self, feature: &str, unit: &Path) -> Result<NativeBuild> {
        let directory = self.build.join("controls").join(feature);
        fs::create_dir_all(&directory)?;
        let text = fs::read_to_string(self.root.join("proof/Cargo.toml"))?
            .replace("path = \"src/lib.rs\"", &format!("path = {:?}", self.root.join("proof/src/lib.rs").to_string_lossy().replace('\\', "/")))
            .replace("interoptopus = { workspace = true, features = [\"macros\"] }", "interoptopus = { version = \"=0.16.7\", features = [\"macros\"] }")
            .replace(
                "interoptopus_delphi_types.workspace = true",
                &format!("interoptopus_delphi_types = {{ path = {:?} }}", self.root.join("crates/delphi_types").to_string_lossy().replace('\\', "/")),
            )
            .replace("[features]", &format!("[features]\ndefault = [\"{feature}\"]"));
        let manifest = directory.join("Cargo.toml");
        fs::write(&manifest, format!("{text}\n[workspace]\n"))?;
        for file in ["ProofHost.dpr", "ProofStartupDiagnostics.pas"] {
            fs::copy(self.root.join("proof/host").join(file), directory.join(file))?;
        }
        fs::copy(unit, directory.join(format!("{UNIT}.pas")))?;
        self.native_build(&manifest, &directory.join("ProofHost.dpr"), &directory, &format!("control-{feature}-build"))
    }

    fn host(&self, unit: &Path, native: &NativeBuild, name: &str, allocator: bool) -> Result<PathBuf> {
        let directory = self.build.join(name);
        fs::create_dir_all(&directory)?;
        for entry in fs::read_dir(self.root.join("proof/host"))? {
            let entry = entry?;
            if entry.path().extension().and_then(|x| x.to_str()).is_some_and(|x| ["pas", "dpr", "inc"].contains(&x)) {
                fs::copy(entry.path(), directory.join(entry.file_name()))?;
            }
        }
        fs::copy(unit, directory.join(format!("{UNIT}.pas")))?;
        fs::copy(&native.final_object, directory.join("rust.obj"))?;
        for include in ["runtime.inc", "bindings.inc"] {
            fs::copy(native.final_object.parent().ok_or("Missing object directory")?.join(include), directory.join(include))?;
        }
        let mut command = Command::new(self.studio.join("bin").join(self.arch.compiler()));
        command
            .current_dir(&directory)
            .args(["--no-config", "-B", "-GD"])
            .arg(format!("-U{}/lib/{}/release", self.studio.display(), self.arch.name()))
            .arg("ProofHost.dpr");
        if allocator {
            command.arg("-DDELPHI_RUST_ALLOCATOR");
        }
        self.run(&format!("{name}-compile"), &mut command, (!allocator).then_some((None, "DELPHI_RUST_ALLOCATOR")))?;
        if !allocator {
            return Ok(directory.join("ProofHost.exe"));
        }
        self.run(&format!("{name}-complete"), Command::new(&self.tool).arg("complete").arg(&native.inputs).arg(directory.join("ProofHost.exe")), None)?;
        NativeBuild::read(&native.root).map(|build| build.application)
    }

    fn execute(&mut self) -> Result<()> {
        fs::create_dir_all(self.results())?;
        let pass = self.results().join("PASS.txt");
        if pass.exists() {
            fs::remove_file(&pass)?;
        }
        disk::check_space(&self.build)?;
        fs::write(self.results().join("proof-commands.log"), "")?;
        if self.tool.is_empty() {
            self.run(
                "kit-tools-build",
                self.cargo()
                    .args(["build", "--locked", "--manifest-path"])
                    .arg(self.kit.join("Cargo.toml"))
                    .arg("--target-dir")
                    .arg(self.kit.join("target"))
                    .args(["--bin", "rust4delphi"]),
                None,
            )?;
            self.tool = self.kit.join("target/debug/rust4delphi.exe").into_os_string();
        }
        let version = self.run("kit-version", Command::new(&self.tool).arg("--version"), None)?;
        let version = version.trim().strip_prefix("rust4delphi ").ok_or("Unrecognized kit version")?;
        let parts = version.split('.').map(str::parse::<u32>).collect::<std::result::Result<Vec<_>, _>>()?;
        if parts.as_slice() < [0, 1, 3].as_slice() {
            return Err("rust4delphi 0.1.3 or later is required".into());
        }
        let files = Generated::new(&self.build, "primary");
        self.generate(Arch::Win32, "primary", None, self.unwind)?;
        self.generate(Arch::Win64, "primary", None, self.unwind)?;
        fs::copy(files.unit(Arch::Win64), self.build.join(format!("{UNIT}.pas")))?;
        let project = self.build.join("ProofHost.dpr");
        let mut host = fs::read_to_string(self.root.join("proof/host/ProofHost.dpr"))?;
        if self.unwind {
            host = host.replace("{$APPTYPE CONSOLE}", "{$APPTYPE CONSOLE}\r\n{$DEFINE DELPHI_RUST_PANIC_BOUNDARY}");
        }
        fs::write(&project, host)?;
        fs::copy(self.root.join("proof/host/ProofStartupDiagnostics.pas"), self.build.join("ProofStartupDiagnostics.pas"))?;
        let native = self.native_build(&self.root.join("proof/Cargo.toml"), &project, &self.build, "primary-build")?;
        if self.unwind && self.arch == Arch::Win64 {
            self.run(
                "data-relocation-control",
                Command::new(&self.tool)
                    .args(["validate-unwind", "--require-data-relocation", "--corrupt-demo"])
                    .arg(&native.combined)
                    .arg(&native.application)
                    .arg(project.with_extension("linker.map"))
                    .arg(project.with_extension("exe")),
                None,
            )?;
        }
        self.registration(&native, &files.registration(self.arch), "normal", false)?;
        let mut command = Command::new(&native.application);
        if self.full {
            command.arg("--full");
        }
        let text = self.run("generated-host-run", &mut command, None)?;
        if self.full {
            for marker in FULL_MARKERS {
                require(&text, marker)?;
            }
            balanced(&text, "ALLOC counts")?;
        } else {
            require(&text, "AC2 raw declarations passed")?;
        }
        if self.unwind {
            panic_host::check(self, &native.application)?;
        }
        self.layouts(&files, &native)?;
        let unregistered = self.control("unregistered-export", &files.unit(Arch::Win64))?;
        self.registration(&unregistered, &files.registration(self.arch), "unregistered-export", true)?;
        let registered = self.control("registered-export", &files.unit(Arch::Win64))?;
        self.generate(Arch::Win32, "registered", Some("registered-export"), false)?;
        self.generate(Arch::Win64, "registered", Some("registered-export"), false)?;
        self.registration(&registered, &Generated::new(&self.build, "registered").registration(self.arch), "registered-export", false)?;
        self.generate(self.arch, "async", Some("async-type"), false)?;
        let stale = self.control("stale-api", &files.unit(Arch::Win64))?;
        let stale_host = self.host(&files.unit(Arch::Win64), &stale, "stale-host", true)?;
        if fs::read(files.unit(Arch::Win64))? != fs::read(self.build.join(format!("stale-host/{UNIT}.pas")))? {
            return Err("Stale control modified the generated unit".into());
        }
        let stale_text = self.run("negative-stale-guard", Command::new(stale_host).arg("--guard-diagnostic"), Some((None, "Rust API guard mismatch")))?;
        check_stale_guard(&stale_text)?;
        self.generate(Arch::Win32, "matching", Some("stale-api"), false)?;
        self.generate(Arch::Win64, "matching", Some("stale-api"), false)?;
        let matching_host = self.host(&Generated::new(&self.build, "matching").unit(Arch::Win64), &stale, "matching-host", true)?;
        let text = self.run("matching-guard", Command::new(matching_host).arg("--guard-diagnostic"), None)?;
        require(&text, "AC2 raw declarations passed")?;
        self.host(&files.unit(Arch::Win64), &native, "no-allocator-host", false)?;
        self.host(&files.unit(Arch::Win64), &native, "allocator-control-host", true)?;
        let text = self.run(
            "native-runtime-kit-gates",
            self.cargo()
                .args(["test", "--locked", "--manifest-path"])
                .arg(self.kit.join("Cargo.toml"))
                .args(["--lib", &format!("runtime_proofs_{}", self.arch.name()), "--", "--ignored", "--test-threads=1"])
                .env("RUST4DELPHI_TEST_BIN", &self.tool),
            None,
        )?;
        require(&text, "test result: ok. 1 passed; 0 failed; 0 ignored")?;
        fs::write(
            pass,
            format!(
                "PASS proof={} suite={} delphi_allocator=1 panic_unwind={}\n",
                self.arch.name(),
                if self.full { "full" } else { "declarations" },
                u8::from(self.unwind)
            ),
        )?;
        println!("PASS {} panic_unwind={}", self.arch.name(), self.unwind);
        Ok(())
    }
}

struct NativeBuild {
    root: PathBuf,
    inputs: PathBuf,
    application: PathBuf,
    main: PathBuf,
    final_object: PathBuf,
    combined: PathBuf,
}
impl NativeBuild {
    fn read(root: &Path) -> Result<Self> {
        let inputs = root.join("results/delphi-build-inputs.json");
        let data: Value = serde_json::from_slice(&fs::read(&inputs)?)?;
        let output: Value = serde_json::from_slice(&fs::read(root.join("results/application-output.json"))?)?;
        let field = |key: &str| -> Result<PathBuf> { Ok(PathBuf::from(data["prepared"][key].as_str().ok_or_else(|| format!("Missing prepared.{key}"))?)) };
        Ok(Self {
            root: root.to_path_buf(),
            application: PathBuf::from(output["Application"].as_str().ok_or("Missing application path")?),
            main: field("MainObject")?,
            final_object: field("FinalObject")?,
            combined: field("CombinedObject")?,
            inputs,
        })
    }
}

struct Generated {
    root: PathBuf,
    prefix: String,
}
impl Generated {
    fn new(root: &Path, prefix: &str) -> Self {
        Self { root: root.to_path_buf(), prefix: prefix.to_owned() }
    }
    fn unit(&self, arch: Arch) -> PathBuf {
        self.root.join(format!("{}-{}.pas", self.prefix, arch.name()))
    }
    fn layout(&self, arch: Arch) -> PathBuf {
        self.root.join(format!("{}-{}.json", self.prefix, arch.name()))
    }
    fn program(&self, arch: Arch) -> PathBuf {
        self.root.join(format!("{}-{}.dpr", self.prefix, arch.name()))
    }
    fn registration(&self, arch: Arch) -> PathBuf {
        self.root.join(format!("{}-{}-registration.txt", self.prefix, arch.name()))
    }
    fn guard(&self) -> PathBuf {
        self.root.join(format!("{}-guard32.txt", self.prefix))
    }
}

fn require(text: &str, marker: &str) -> Result<()> {
    if !text.contains(marker) {
        return Err(format!("Missing assertion: {marker}").into());
    }
    Ok(())
}
fn balanced(text: &str, prefix: &str) -> Result<()> {
    let pattern = Regex::new(&format!(r"(?m)^{} allocs=([0-9]+) deallocs=([0-9]+)\r?$", regex::escape(prefix)))?;
    let counts = pattern.captures_iter(text).last().ok_or_else(|| format!("Missing allocator counts: {prefix}"))?;
    let allocated: u64 = counts[1].parse()?;
    let freed: u64 = counts[2].parse()?;
    if allocated == 0 || allocated != freed {
        return Err(format!("Allocator counts must be positive and balanced: {allocated}/{freed}").into());
    }
    Ok(())
}
fn check_crlf(bytes: &[u8]) -> Result<()> {
    if !bytes.windows(2).any(|pair| pair == b"\r\n")
        || bytes
            .iter()
            .enumerate()
            .any(|(i, byte)| (*byte == b'\n' && (i == 0 || bytes[i - 1] != b'\r')) || (*byte == b'\r' && bytes.get(i + 1) != Some(&b'\n')))
    {
        return Err("Generated Pascal output has invalid line endings".into());
    }
    Ok(())
}
fn check_stale_guard(text: &str) -> Result<()> {
    if text.contains("AC2 raw declarations passed") {
        return Err("Stale guard child reached raw declarations".into());
    }
    let pattern = Regex::new(r"Rust API guard mismatch in InteroptopusDelphiProof: unit \$([0-9A-Fa-f]{16}), object \$([0-9A-Fa-f]{16})")?;
    let values = pattern.captures(text).ok_or("Stale control did not report both guard values")?;
    if values[1] == values[2] {
        return Err("Stale control reported equal guard values".into());
    }
    Ok(())
}
fn mutate_layout(text: &str, arch: Arch) -> Result<String> {
    let pattern = Regex::new(r"(?s)(function Result_u32__IxError_\.OkValueAddress: Pointer;\s*begin\s*Result := Pointer\(NativeUInt\(@Self\) \+ )(\d+)(\);)")?;
    let matches: Vec<_> = pattern.captures_iter(text).collect();
    if matches.len() != 2 {
        return Err("Layout control cannot find both emitted Result OkValue addresses".into());
    }
    let matched = &matches[usize::from(arch == Arch::Win64)];
    let offset: usize = matched[2].parse()?;
    let range = matched.get(2).ok_or("Missing layout offset")?.range();
    let mut result = text.to_owned();
    result.replace_range(range, &offset.checked_add(1).ok_or("Layout offset overflow")?.to_string());
    Ok(result)
}

fn main() -> Result<()> {
    let mut args = env::args_os().skip(1);
    let arch = match args.next().as_deref().and_then(|s| s.to_str()) {
        Some("win32") => Arch::Win32,
        Some("win64") => Arch::Win64,
        None | Some("--help" | "-h") => {
            println!(
                "cargo run -p delphi-proof-runner -- win32|win64 [--panic-unwind] [--suite full|declarations] [--build-root PATH] [--kit-root PATH] [--rust4delphi EXE] [--studio PATH] [--rustc EXE]"
            );
            return Ok(());
        }
        _ => return Err("Architecture must be win32 or win64".into()),
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .ok_or("Missing repository root")?
        .to_path_buf();
    let mut proof = Proof {
        kit: root.parent().ok_or("Missing kit parent")?.join("rust4delphi"),
        root,
        build: PathBuf::new(),
        studio: PathBuf::from(r"C:\Program Files (x86)\Embarcadero\Studio\37.0"),
        tool: OsString::new(),
        rustc: None,
        arch,
        full: true,
        unwind: false,
    };
    while let Some(arg) = args.next() {
        if arg == "--panic-unwind" {
            proof.unwind = true;
            continue;
        }
        let value = args.next().ok_or_else(|| format!("Missing value for {}", arg.to_string_lossy()))?;
        match arg.to_str() {
            Some("--suite") => {
                proof.full = match value.to_str() {
                    Some("full") => true,
                    Some("declarations") => false,
                    _ => return Err("Suite must be full or declarations".into()),
                }
            }
            Some("--build-root") => proof.build = value.into(),
            Some("--kit-root") => proof.kit = value.into(),
            Some("--rust4delphi") => proof.tool = value,
            Some("--studio") => proof.studio = value.into(),
            Some("--rustc") => proof.rustc = Some(value),
            _ => return Err(format!("Unknown option: {}", arg.to_string_lossy()).into()),
        }
    }
    if proof.build.as_os_str().is_empty() {
        proof.build = proof
            .root
            .join("build-proof-rust")
            .join(arch.name())
            .join(if proof.unwind { "unwind" } else { "normal" });
    }
    proof.build = std::path::absolute(&proof.build)?;
    proof.kit = proof.kit.canonicalize()?;
    proof.execute()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn allocator_checks_reject_missing_zero_and_unbalanced_counts() {
        for text in ["", "ALLOC counts allocs=0 deallocs=0", "ALLOC counts allocs=2 deallocs=1"] {
            assert!(balanced(text, "ALLOC counts").is_err());
        }
        assert!(balanced("ALLOC counts allocs=7 deallocs=7\r\n", "ALLOC counts").is_ok());
    }
    #[test]
    fn line_endings_reject_lone_cr_lf_and_empty_files() {
        for bytes in [b"".as_slice(), b"unit X;\n", b"a\r\nb\r", b"a\r\nb\n"] {
            assert!(check_crlf(bytes).is_err());
        }
        assert!(check_crlf(b"unit X;\r\n").is_ok());
    }
    #[test]
    fn stale_guard_requires_distinct_values_and_no_raw_calls() {
        let text = "Rust API guard mismatch in InteroptopusDelphiProof: unit $0000000000000001, object $0000000000000002";
        assert!(check_stale_guard(text).is_ok());
        assert!(check_stale_guard(&text.replace("0000000000000002", "0000000000000001")).is_err());
        assert!(check_stale_guard(&format!("{text}\nAC2 raw declarations passed")).is_err());
        assert!(check_stale_guard("Rust API guard mismatch").is_err());
    }
    #[test]
    fn layout_control_mutates_only_selected_architecture() {
        let record = "function Result_u32__IxError_.OkValueAddress: Pointer;\nbegin\nResult := Pointer(NativeUInt(@Self) + 4);";
        let text = format!("{record}\n{record}");
        let first = mutate_layout(&text, Arch::Win32).expect("win32 mutation");
        let second = mutate_layout(&text, Arch::Win64).expect("win64 mutation");
        assert_eq!(first, format!("{}\n{record}", record.replace("+ 4", "+ 5")));
        assert_eq!(second, format!("{record}\n{}", record.replace("+ 4", "+ 5")));
        assert!(mutate_layout(record, Arch::Win32).is_err());
    }
}
