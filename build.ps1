[CmdletBinding()]
param(
  [Parameter(Mandatory)][ValidateSet('win32','win64')][string]$Arch,
  [Parameter(Mandatory)][ValidateSet('declarations','full')][string]$Suite,
  [switch]$DelphiAllocator,
  [switch]$PanicUnwind,
  [string]$Rustc,
  [Parameter(Mandatory)][string]$BuildRoot,
  [string]$KitRoot = (Join-Path $PSScriptRoot '..\rust4delphi'),
  [string]$CrateManifest = (Join-Path $PSScriptRoot 'proof/Cargo.toml'),
  [string]$RunnerManifest = (Join-Path $PSScriptRoot 'runner-template/Cargo.toml'),
  [string]$HostProject = (Join-Path $PSScriptRoot 'proof/host/ProofHost.dpr'),
  [string]$UnitName = 'InteroptopusDelphiProof',
  [string]$LibraryName = 'interoptopus_delphi_proof',
  [string]$RegistrationExclusions = (Join-Path $PSScriptRoot 'proof/registration-exclusions.json'),
  [string]$CargoTargetRoot = (Join-Path ([IO.Path]::GetDirectoryName([IO.Path]::GetFullPath($BuildRoot))) 'cargo-suite'),
  [switch]$ProofAcceptance,
  [string]$Rust4Delphi,
  [string]$Python = 'python'
)

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
$root = (Resolve-Path $PSScriptRoot).Path
$proof = (Resolve-Path (Join-Path $root 'proof')).Path
$kit = (Resolve-Path -LiteralPath $KitRoot).Path
$runnerRoot = Join-Path $root 'runner-template'


. (Join-Path $root 'build-common.ps1')
$studio = 'C:\Program Files (x86)\Embarcadero\Studio\37.0'
$python = (Get-Command $Python -ErrorAction Stop).Source
$target = if ($Arch -eq 'win64') { 'x86_64-pc-windows-msvc' } else { 'i686-pc-windows-msvc' }
$targetShort = $Arch
if (-not $DelphiAllocator) { throw 'The proof driver requires -DelphiAllocator' }
$BuildRoot = [IO.Path]::GetFullPath($BuildRoot)
$volume = Get-PSDrive -Name ([IO.Path]::GetPathRoot($BuildRoot).TrimEnd('\',':'))
$reserve = [Math]::Max(50GB,($volume.Free + $volume.Used)/10)
if ($volume.Free - 3GB -lt $reserve) { throw 'Insufficient free space for proof builds' }
$results = Join-Path $BuildRoot 'results'
New-Item -ItemType Directory -Force -Path $results | Out-Null
$commands = Join-Path $results 'commands.log'
Set-Content -LiteralPath $commands -Value ''
Remove-Item -LiteralPath (Join-Path $results 'PASS.txt') -ErrorAction SilentlyContinue
$ProofAcceptance = $true
if (-not $Rust4Delphi) {
  Invoke-Checked 'Build native kit tools' 'cargo' @('+1.97.0','build','--locked',
    '--manifest-path',(Join-Path $kit 'Cargo.toml'),'--target-dir',(Join-Path $kit 'target'),
    '--bin','rust4delphi') (Join-Path $results 'kit-tools-build.log')
  $Rust4Delphi = Join-Path $kit 'target/debug/rust4delphi.exe'
}
$tool = Get-Rust4Delphi $Rust4Delphi
function Invoke-ProofCommand {
  param([string]$Name,[string]$Exe,[string[]]$Arguments,[string]$Log,[switch]$ExpectFailure,[string]$FailureText)
  if (-not $Log) { $Log = Join-Path $results (($Name -replace '[^A-Za-z0-9]+','-').Trim('-').ToLowerInvariant() + '.log') }
  Add-Content -LiteralPath $commands -Value ("COMMAND {0}: exe={1} args={2}" -f $Name,($Exe|ConvertTo-Json -Compress),(@($Arguments)|ConvertTo-Json -Compress))
  if ([IO.Path]::IsPathRooted($Exe) -and -not (Test-Path -LiteralPath $Exe -PathType Leaf)) { throw "$Name executable missing: $Exe" }
  $saved = $ErrorActionPreference
  try { $global:LASTEXITCODE = $null; $ErrorActionPreference = 'Continue'; & $Exe @Arguments *> $Log; $code = $LASTEXITCODE }
  finally { $ErrorActionPreference = $saved }
  Add-Content -LiteralPath $commands -Value ("EXIT {0}: {1}" -f $Name,$code)
  if ($null -eq $code) { throw "$Name produced no exit code" }
  if ($ExpectFailure) {
    if ($code -eq 0) { throw "$Name unexpectedly passed" }
    if ($FailureText -and -not (Select-String -LiteralPath $Log -SimpleMatch $FailureText -Quiet)) { throw "$Name failure did not name $FailureText" }
  } elseif ($code -ne 0) { throw "$Name failed with exit $code; see $Log" }
}

function Invoke-Runner {
  param([string]$TargetName,[string]$GuardInput,[string]$GuardOutput,[string]$OutputUnit,[string]$LayoutManifest,[string]$LayoutProgram,[string]$Feature,[string]$RegistrationReport,[string]$PanicBoundaryFunction,[string]$PanicBoundaryService,[switch]$ProofTokenService,[switch]$ExpectFailure)
  if (-not (Test-Path -LiteralPath $runnerManifest -PathType Leaf)) { throw "Runner template is missing: $runnerManifest" }
  $runnerTargetDir = Join-Path $root 'target/proof-runner'
  if (Test-Path -LiteralPath $runnerTargetDir) {
    Invoke-ProofCommand 'refresh compiler layout evidence' 'cargo' @('+1.97.0','clean','--locked','--manifest-path',$runnerManifest,'--package','interoptopus-delphi-proof','--target',$TargetName,'--target-dir',$runnerTargetDir)
  }

  $args = @('+1.97.0','run','--jobs','1','--locked','--manifest-path',$runnerManifest,'--target',$TargetName,'--target-dir',$runnerTargetDir)
  if ($Feature) { $args += @('--features',$Feature) }
  $args += @('--','--target',$TargetName,'--unit-name',$UnitName,'--output-unit',$OutputUnit,'--layout-manifest',$LayoutManifest)
  if ($PanicBoundaryFunction) { $args += @('--panic-boundary-function',$PanicBoundaryFunction) }
  if ($PanicBoundaryService) { $args += @('--panic-boundary-service',$PanicBoundaryService) }
  if ($ProofTokenService) {
    if (-not $PanicBoundaryFunction) { throw '--ProofTokenService requires a panic-boundary function list' }
    $args += @('--proof-token-service','enabled')
  }
  if ($ProofAcceptance) {
    $regenerationCommand = "pwsh -NoProfile -File proof\build-and-test.ps1 -Arch win64 -Suite $Suite -DelphiAllocator -BuildRoot <new-or-empty-directory>"
    if ($PanicBoundaryFunction) {
      $regenerationCommand += ' -PanicUnwind'
    }
    if ($PanicBoundaryService) {
      $regenerationCommand += " -PanicBoundaryService $PanicBoundaryService"
    }
    $args += @('--regeneration-command',$regenerationCommand)
  }
  if ($GuardInput) { $args += @('--guard-input',$GuardInput) }
  if ($GuardOutput) { $args += @('--guard-output',$GuardOutput) }
  if ($LayoutProgram) { $args += @('--layout-check-program',$LayoutProgram) }
  if ($ProofAcceptance -and $LayoutManifest -and -not $ExpectFailure) { $args += @('--rust-layout-report',"$LayoutManifest.rust.txt") }
  if ($RegistrationReport) { $args += @('--registration-report',$RegistrationReport) }
  $oldRustFlags = $env:RUSTFLAGS
  $oldBootstrap = $env:RUSTC_BOOTSTRAP
  try {
    if ($ProofAcceptance) {
      $env:RUSTC_BOOTSTRAP = '1'
      $env:RUSTFLAGS = (($oldRustFlags + ' -Z print-type-sizes').Trim())
    }
    Invoke-ProofCommand "runner $TargetName $Feature" 'cargo' $args (Join-Path $results "runner-$TargetName-$Feature.log") -ExpectFailure:$ExpectFailure -FailureText $(if ($ExpectFailure) {'Error: UnsupportedType("AsyncCallback<'})
    if ($ExpectFailure) {
      foreach ($output in @($OutputUnit,$LayoutManifest)) {
        if (Test-Path -LiteralPath $output) { throw "Rejected AsyncCallback generation emitted an output: $output" }
      }
    }
  } finally { $env:RUSTFLAGS = $oldRustFlags; $env:RUSTC_BOOTSTRAP = $oldBootstrap }
}

function Invoke-LayoutChecks {
  param([string]$UnitPath,[string]$Program32,[string]$Program64,[string]$Manifest32,[string]$Manifest64)
  $layoutRoot = Join-Path $BuildRoot 'layout'
  New-Item -ItemType Directory -Force -Path $layoutRoot | Out-Null
  Copy-Item -LiteralPath $UnitPath -Destination (Join-Path $layoutRoot "$UnitName.pas")
  foreach ($include in @('runtime.inc','bindings.inc')) {
    $includeSource = if ($include -eq 'bindings.inc') { Join-Path $BuildRoot $include } else { Join-Path $BuildRoot $include }
    Copy-Item -LiteralPath $includeSource -Destination (Join-Path $layoutRoot $include) -Force
  }
  Copy-Item -LiteralPath $objectForLink -Destination (Join-Path $layoutRoot 'rust.obj') -Force
  foreach ($item in @(@('win32',$Program32,$Manifest32,(Join-Path $studio 'bin\dcc32.exe'),(Join-Path $studio 'lib\win32\release')),@('win64',$Program64,$Manifest64,(Join-Path $studio 'bin\dcc64.exe'),(Join-Path $studio 'lib\win64\release')))) {
    $name,$program,$manifest,$dcc,$lib = $item
    if ($name -ne $Arch) { continue }
    Copy-Item -LiteralPath $program -Destination (Join-Path $layoutRoot 'RustLayoutCheck.dpr')
    Push-Location $layoutRoot
    try {
      Invoke-ProofCommand "layout $name compile" $dcc @('--no-config','-B','-DDELPHI_RUST_ALLOCATOR',"-U$lib",'RustLayoutCheck.dpr') (Join-Path $results "layout-$name-compile.log")
      Invoke-ProofCommand "layout $name run" '.\RustLayoutCheck.exe' @() (Join-Path $results "layout-$name-run.log")
    } finally { Pop-Location }
    Invoke-ProofCommand "layout $name compare" $python @((Join-Path $proof 'check-layout.py'),$manifest,(Join-Path $results "layout-$name-run.log")) (Join-Path $results "layout-$name-compare.log")
  }
}

function Test-Registration {
  param([string]$ObjectPath,[string]$Inventory,[string]$Name,[switch]$ExpectFailure)
  $symbols = Join-Path $results "$Name-defined-symbols.log"
  Invoke-ProofCommand "$Name inspect exports" (Join-Path $studio 'bin64/llvm-nm.exe') @('--defined-only','--extern-only',$ObjectPath) $symbols
  Invoke-ProofCommand "$Name registration" $python @((Join-Path $proof 'check-registration.py'),$symbols,$Inventory,$RegistrationExclusions,$Arch) (Join-Path $results "$Name-registration.log") -ExpectFailure:$ExpectFailure -FailureText $(if ($ExpectFailure) {'proof_omitted_export'})
}

function Invoke-NativeBuild {
  param([string]$Manifest,[string]$Project,[string]$Destination)
  $arguments = @('build','--arch',$Arch,'--crate-manifest',$Manifest,'--delphi-project',$Project,
    '--library-name',$LibraryName,'--entry-symbol','rust_add','--delphi-allocator',
    '--build-root',$Destination,'--studio',$studio)
  if ($PanicUnwind) { $arguments += '--panic-unwind' }
  Invoke-ProofCommand 'native kit build' $tool $arguments (Join-Path $results ((Split-Path $Destination -Leaf) + '-build.log'))
  $script:inputsPath = Join-Path $Destination 'results/delphi-build-inputs.json'
  $script:inputs = Get-Content -Raw -LiteralPath $script:inputsPath | ConvertFrom-Json
  return (Get-Content -Raw -LiteralPath (Join-Path $Destination 'results/application-output.json') | ConvertFrom-Json).Application
}

function New-ControlManifest {
  param([string]$Feature)
  $directory = Join-Path $BuildRoot "controls/$Feature"
  New-Item -ItemType Directory -Force -Path $directory | Out-Null
  $text = [IO.File]::ReadAllText($CrateManifest)
  $text = $text.Replace('path = "src/lib.rs"',('path = "' + (Join-Path $proof 'src/lib.rs').Replace('\','/') + '"'))
  $text = $text.Replace('interoptopus = { workspace = true, features = ["macros"] }','interoptopus = { version = "=0.16.7", features = ["macros"] }')
  $text = $text.Replace('interoptopus_delphi_types.workspace = true',('interoptopus_delphi_types = { path = "' + (Join-Path $root 'crates/delphi_types').Replace('\','/') + '" }'))
  $text = $text.Replace('[features]',('[features]' + "`n" + 'default = ["' + $Feature + '"]'))
  $text += "`n[workspace]`n"
  $manifest = Join-Path $directory 'Cargo.toml'
  [IO.File]::WriteAllText($manifest,$text)
  return $manifest
}

function Build-ProofLibrary {
  param([string]$Name,[string]$Feature)
  $manifest = New-ControlManifest $Feature
  $directory = Split-Path -Parent $manifest
  foreach ($file in @('ProofHost.dpr','ProofStartupDiagnostics.pas')) {
    Copy-Item -LiteralPath (Join-Path (Split-Path -Parent $HostProject) $file) -Destination $directory -Force
  }
  Copy-Item -LiteralPath $unit64 -Destination (Join-Path $directory "$UnitName.pas") -Force
  $null = Invoke-NativeBuild $manifest (Join-Path $directory 'ProofHost.dpr') $directory
  return $script:inputs.prepared.MainObject
}

function Prepare-ControlObject {
  param([string]$OriginalObject,[string]$Name)
  if ($OriginalObject -ne $script:inputs.prepared.MainObject) { throw 'Control object does not match the native build inputs' }
  return @{ Object=$script:inputs.prepared.FinalObject }
}

function Invoke-DelphiHost {
  param([string]$UnitPath,[string]$ObjectPath,[string]$DirectoryName = 'host',[switch]$NoAllocator)
  $directory = Join-Path $BuildRoot $DirectoryName
  New-Item -ItemType Directory -Force -Path $directory | Out-Null
  foreach ($file in Get-ChildItem -LiteralPath (Split-Path -Parent $HostProject) -File | Where-Object Extension -in '.pas','.dpr','.inc') {
    Copy-Item -LiteralPath $file.FullName -Destination $directory -Force
  }
  Copy-Item -LiteralPath $UnitPath -Destination (Join-Path $directory "$UnitName.pas") -Force
  Copy-Item -LiteralPath $ObjectPath -Destination (Join-Path $directory 'rust.obj') -Force
  foreach ($include in @('runtime.inc','bindings.inc')) {
    Copy-Item -LiteralPath (Join-Path (Split-Path -Parent $ObjectPath) $include) -Destination $directory -Force
  }
  $dcc = Join-Path $studio $(if ($Arch -eq 'win64') {'bin/dcc64.exe'} else {'bin/dcc32.exe'})
  Push-Location $directory
  try {
    $arguments = @('--no-config','-B','-GD',"-U$studio/lib/$Arch/release",'ProofHost.dpr')
    if (-not $NoAllocator) { $arguments += '-DDELPHI_RUST_ALLOCATOR' }
    Invoke-ProofCommand "$DirectoryName compile" $dcc $arguments -ExpectFailure:$NoAllocator -FailureText $(if ($NoAllocator) {'DELPHI_RUST_ALLOCATOR'})
  } finally { Pop-Location }
  if ($NoAllocator) { return }
  Invoke-ProofCommand "$DirectoryName native completion" $tool @('complete',$script:inputsPath,(Join-Path $directory 'ProofHost.exe'))
  return (Get-Content -Raw -LiteralPath (Join-Path $script:inputs.root 'results/application-output.json') | ConvertFrom-Json).Application
}

$priorRustc = $env:RUSTC
try {
  if ($Rustc) { $env:RUSTC = $Rustc }
  $panicFunctions = $null
  if ($PanicUnwind) {
  $panicFunctions = 'proof_panic_boundary,proof_panic_boundary_zero,proof_panic_boundary_zero_panic,proof_panic_boundary_pair,proof_panic_boundary_five,proof_panic_boundary_unsigned,proof_panic_boundary_mixed,proof_panic_boundary_unit_zero,proof_panic_boundary_unit_zero_panic,proof_panic_boundary_unit_pair,proof_panic_boundary_unit_unsigned,proof_panic_boundary_unit_mixed,proof_panic_boundary_unit_protocol,proof_panic_boundary_protocol,proof_panic_boundary_scalar_bool,proof_panic_boundary_scalar_u8,proof_panic_boundary_scalar_u16,proof_panic_boundary_scalar_u32,proof_panic_boundary_scalar_u64,proof_panic_boundary_scalar_usize,proof_panic_boundary_scalar_i8,proof_panic_boundary_scalar_i16,proof_panic_boundary_scalar_i32,proof_panic_boundary_scalar_i64,proof_panic_boundary_scalar_isize,proof_panic_boundary_scalar_f32,proof_panic_boundary_scalar_f64,proof_panic_boundary_scalar_mixed,proof_panic_boundary_scalar_unit_mixed,proof_panic_boundary_scalar_unit_panic,proof_panic_boundary_scalar_panic_bool,proof_panic_boundary_scalar_panic_u8,proof_panic_boundary_scalar_panic_u16,proof_panic_boundary_scalar_panic_u32,proof_panic_boundary_scalar_panic_u64,proof_panic_boundary_scalar_panic_usize,proof_panic_boundary_scalar_panic_i8,proof_panic_boundary_scalar_panic_i16,proof_panic_boundary_scalar_panic_i32,proof_panic_boundary_scalar_panic_i64,proof_panic_boundary_scalar_panic_isize,proof_panic_boundary_scalar_panic_f32,proof_panic_boundary_scalar_panic_f64,proof_panic_boundary_samebits_currency,proof_panic_boundary_samebits_datetime,proof_panic_boundary_samebits_byte_bool,proof_panic_boundary_samebits_word_bool,proof_panic_boundary_samebits_long_bool,proof_panic_boundary_samebits_record,proof_panic_boundary_pod_r1,proof_panic_boundary_pod_r8,proof_panic_boundary_pod_r12,proof_panic_boundary_pod_r16,proof_panic_boundary_pod_r24,proof_panic_boundary_pod_r32,proof_panic_boundary_pod_fixed_array,proof_panic_boundary_pod_fieldless,proof_panic_boundary_pod_payload,proof_panic_boundary_pod_option,proof_panic_boundary_pod_result,proof_panic_boundary_matrix_cstr_input,proof_panic_boundary_matrix_cstr_output,proof_panic_boundary_matrix_slice_input,proof_panic_boundary_matrix_slice_output,proof_panic_boundary_matrix_slice_mut,proof_panic_boundary_matrix_pointer,proof_panic_boundary_matrix_string,proof_panic_boundary_matrix_vec,proof_panic_boundary_matrix_wire_string,proof_panic_boundary_matrix_result_string,proof_panic_boundary_matrix_callback,proof_panic_boundary_matrix_fnptr,proof_panic_boundary_wire_nested,proof_panic_boundary_wire_vec_map,proof_panic_boundary_wire_option,proof_panic_boundary_wire_same_bits,proof_panic_boundary_wire_record_key,proof_panic_boundary_wire_malformed,proof_panic_boundary_setup_two_strings,proof_service_create,proof_service_call,proof_service_dispose'
  }
  $guard32 = Join-Path $BuildRoot 'guard32.txt'
  $unit32 = Join-Path $BuildRoot "$UnitName-win32.pas"
  $unit64 = Join-Path $BuildRoot "$UnitName.pas"
  $layout32 = Join-Path $BuildRoot 'layout-win32.json'
  $layout64 = Join-Path $BuildRoot 'layout-win64.json'
  $layoutProgram32 = Join-Path $BuildRoot 'layout-check-win32.dpr'
  $layoutProgram64 = Join-Path $BuildRoot 'layout-check-win64.dpr'
  $registration32 = Join-Path $BuildRoot 'registration-win32.txt'
  $registration64 = Join-Path $BuildRoot 'registration-win64.txt'
  $services = if ($PanicUnwind) { 'CallbackCtorService,UniqueZstService,SharedZstService' } else { $null }
  Invoke-Runner 'i686-pc-windows-msvc' $null $guard32 $unit32 $layout32 $layoutProgram32 $null $registration32 $panicFunctions -PanicBoundaryService $services -ProofTokenService:$PanicUnwind
  Invoke-Runner 'x86_64-pc-windows-msvc' $guard32 $null $unit64 $layout64 $layoutProgram64 $null $registration64 $panicFunctions -PanicBoundaryService $services -ProofTokenService:$PanicUnwind
  foreach ($file in @($unit32,$unit64,$layoutProgram32,$layoutProgram64)) { Test-DelphiLineEndings $file }
  $project = Join-Path $BuildRoot 'ProofHost.dpr'
  Copy-Item -LiteralPath $HostProject -Destination $project -Force
  Copy-Item -LiteralPath (Join-Path (Split-Path -Parent $HostProject) 'ProofStartupDiagnostics.pas') -Destination $BuildRoot -Force
  if ($PanicUnwind) {
    $text = [IO.File]::ReadAllText($project).Replace('{$APPTYPE CONSOLE}',"{`$APPTYPE CONSOLE}`r`n{`$DEFINE DELPHI_RUST_PANIC_BOUNDARY}")
    [IO.File]::WriteAllText($project,$text,[Text.UTF8Encoding]::new($true))
  }
  $hostExe = Invoke-NativeBuild $CrateManifest $project $BuildRoot
  $object = $script:inputs.prepared.MainObject
  $objectForLink = $script:inputs.prepared.FinalObject
  $primaryInputsPath = $script:inputsPath
  if ($PanicUnwind -and $Arch -eq 'win64') {
    Invoke-ProofCommand 'generated panic-boundary required .data corruption control' $tool @(
      'validate-unwind','--require-data-relocation','--corrupt-demo',$script:inputs.prepared.CombinedObject,
      $hostExe,[IO.Path]::ChangeExtension($project,'linker.map'),[IO.Path]::ChangeExtension($project,'exe')
    ) (Join-Path $results 'data-relocation-control.log')
  }
  $registration = if ($Arch -eq 'win64') { $registration64 } else { $registration32 }
  Test-Registration $object $registration 'normal'
  $hostArguments = if ($Suite -eq 'full') { @('--full') } else { @() }
  Invoke-ProofCommand 'generated host run' $hostExe $hostArguments (Join-Path $results 'generated-host-run.log')
  $markers = @('AC2 raw declarations passed')
  if ($Suite -eq 'full') {
    $markers += @('AC4 managed wrappers passed','AC5 managed Result and nil service passed','AC6 callback containment and Drop passed',
      'AC8 Wire ownership and record keys passed','AC9 same-bits Wire values passed','PASS service constructor names Create World FromInput')
    $line = Select-String -LiteralPath (Join-Path $results 'generated-host-run.log') -Pattern '^ALLOC counts allocs=([0-9]+) deallocs=([0-9]+)$' | Select-Object -Last 1
    if ($null -eq $line -or $line.Matches[0].Groups[1].Value -eq '0' -or $line.Matches[0].Groups[1].Value -ne $line.Matches[0].Groups[2].Value) { throw 'Allocator counts must be positive and balanced' }
  }
  foreach ($marker in $markers) {
    if (-not (Select-String -LiteralPath (Join-Path $results 'generated-host-run.log') -SimpleMatch $marker -Quiet)) { throw "Missing host assertion: $marker" }
  }
  if ($PanicUnwind) { & (Join-Path $proof 'check-panic-host.ps1') $hostExe $results $commands }
  Invoke-LayoutChecks $unit64 $layoutProgram32 $layoutProgram64 $layout32 $layout64
  $selectedManifest = if ($Arch -eq 'win64') { $layout64 } else { $layout32 }
  Invoke-ProofCommand 'independent Rust layout compare' $python @((Join-Path $proof 'check-rust-layout.py'),$selectedManifest,"$selectedManifest.rust.txt",(Join-Path $results "runner-$target-.log"))
  $negativeRoot = Join-Path $BuildRoot 'negative'
  New-Item -ItemType Directory -Force -Path $negativeRoot | Out-Null
  $layoutUnit = Join-Path $BuildRoot "layout/$UnitName.pas"
  $layoutText = Get-Content -Raw -LiteralPath $layoutUnit
  $mutation = [regex]::new('(?s)(function Result_u32__IxError_\.OkValueAddress: Pointer;\s*begin\s*Result := Pointer\(NativeUInt\(@Self\) \+ )(\d+)(\);)')
  $matches = $mutation.Matches($layoutText)
  if ($matches.Count -ne 2) { throw 'Layout control cannot find both emitted Result OkValue addresses' }
  $match = $matches[$(if ($Arch -eq 'win32') { 0 } else { 1 })]
  $replacement = $match.Groups[1].Value + ([int]$match.Groups[2].Value + 1) + $match.Groups[3].Value
  $mutated = $layoutText.Remove($match.Index,$match.Length).Insert($match.Index,$replacement)
  [IO.File]::WriteAllText($layoutUnit,$mutated)
  $layoutDcc = Join-Path $studio $(if ($Arch -eq 'win64') {'bin/dcc64.exe'} else {'bin/dcc32.exe'})
  $layoutLib = Join-Path $studio "lib/$Arch/release"
  Push-Location (Join-Path $BuildRoot 'layout')
  try {
    Invoke-ProofCommand 'layout-offset compile' $layoutDcc @('--no-config','-B','-DDELPHI_RUST_ALLOCATOR',"-U$layoutLib",'RustLayoutCheck.dpr')
    Invoke-ProofCommand 'layout-offset run' './RustLayoutCheck.exe' @() (Join-Path $results 'negative-layout-run.log')
  } finally { Pop-Location }
  $selectedManifest = if ($Arch -eq 'win64') { $layout64 } else { $layout32 }
  Invoke-ProofCommand 'layout-offset compare' $python @((Join-Path $proof 'check-layout.py'),$selectedManifest,(Join-Path $results 'negative-layout-run.log')) (Join-Path $results 'negative-layout-offset.log') -ExpectFailure -FailureText 'layout mismatch'
  [IO.File]::WriteAllText($layoutUnit,$layoutText)

  $unregistered = Build-ProofLibrary -Name 'unregistered' -Feature 'unregistered-export'
  Test-Registration $unregistered $registration 'unregistered-export' -ExpectFailure
  $registered = Build-ProofLibrary -Name 'registered-export' -Feature 'registered-export'
  $registeredUnit = Join-Path $negativeRoot "$UnitName-registered.pas"
  $registeredGuard = Join-Path $negativeRoot 'registered-guard32.txt'
  $registeredReport32 = Join-Path $negativeRoot 'registered-exports32.txt'
  $registeredReport64 = Join-Path $negativeRoot 'registered-exports64.txt'
  Invoke-Runner 'i686-pc-windows-msvc' $null $registeredGuard $registeredUnit (Join-Path $negativeRoot 'registered32.json') $null 'registered-export' $registeredReport32
  Invoke-Runner 'x86_64-pc-windows-msvc' $registeredGuard $null $registeredUnit (Join-Path $negativeRoot 'registered64.json') $null 'registered-export' $registeredReport64
  Test-Registration $registered $(if ($Arch -eq 'win64') {$registeredReport64} else {$registeredReport32}) 'registered-export'
  Invoke-Runner $target $guard32 $null (Join-Path $negativeRoot 'async.pas') (Join-Path $negativeRoot 'async.json') $null 'async-type' $null -ExpectFailure

  $staleOriginal = Build-ProofLibrary -Name 'stale-api' -Feature 'stale-api'
  $stalePrepared = Prepare-ControlObject $staleOriginal 'stale-api'
  $staleExe = Invoke-DelphiHost $unit64 $stalePrepared.Object 'stale-host'
  if ((Get-FileHash -Algorithm SHA256 -LiteralPath $unit64).Hash -ne (Get-FileHash -Algorithm SHA256 -LiteralPath (Join-Path $BuildRoot "stale-host/$UnitName.pas")).Hash) { throw 'Stale control modified the original generated unit' }
  Invoke-ProofCommand 'stale guard child' $staleExe @('--guard-diagnostic') (Join-Path $results 'negative-stale-guard.log') -ExpectFailure -FailureText 'Rust API guard mismatch'
  $guardText = Get-Content -Raw -LiteralPath (Join-Path $results 'negative-stale-guard.log')
  if ($guardText.Contains('AC2 raw declarations passed')) { throw 'Stale guard child reached raw declarations' }
  $guardMatch = [regex]::Match($guardText,('Rust API guard mismatch in {0}: unit \$([0-9A-Fa-f]{{16}}), object \$([0-9A-Fa-f]{{16}})' -f [regex]::Escape($UnitName)))
  if (-not $guardMatch.Success -or $guardMatch.Groups[1].Value -eq $guardMatch.Groups[2].Value) { throw 'Stale guard control did not report differing unit and object guard values' }
  $matchingUnit = Join-Path $negativeRoot "$UnitName.pas"
  $matchingGuard = Join-Path $negativeRoot 'guard32.txt'
  Invoke-Runner 'i686-pc-windows-msvc' $null $matchingGuard $matchingUnit (Join-Path $negativeRoot 'matching32.json') $null 'stale-api' $null
  Invoke-Runner 'x86_64-pc-windows-msvc' $matchingGuard $null $matchingUnit (Join-Path $negativeRoot 'matching64.json') $null 'stale-api' $null
  $matchingExe = Invoke-DelphiHost $matchingUnit $stalePrepared.Object 'matching-host'
  Invoke-ProofCommand 'matching guard child' $matchingExe @('--guard-diagnostic') (Join-Path $results 'matching-guard.log')
  if (-not (Select-String -LiteralPath (Join-Path $results 'matching-guard.log') -SimpleMatch 'AC2 raw declarations passed' -Quiet)) { throw 'Matching guard child did not report AC2 assertions' }
  $script:inputsPath = $primaryInputsPath
  $script:inputs = Get-Content -Raw -LiteralPath $script:inputsPath | ConvertFrom-Json
  $null = Invoke-DelphiHost $unit64 $objectForLink 'no-allocator-host' -NoAllocator
  $script:inputsPath = $primaryInputsPath
  $script:inputs = Get-Content -Raw -LiteralPath $script:inputsPath | ConvertFrom-Json
  $null = Invoke-DelphiHost $unit64 $objectForLink 'allocator-control-host'

  $priorTestBin = $env:RUST4DELPHI_TEST_BIN
  try {
    $env:RUST4DELPHI_TEST_BIN = $tool
    Invoke-ProofCommand 'native runtime kit gates' 'cargo' @('+1.97.0','test','--locked','--manifest-path',(Join-Path $kit 'Cargo.toml'),'--lib',"runtime_proofs_$Arch",'--','--ignored','--test-threads=1')
    if (-not (Select-String -LiteralPath (Join-Path $results 'native-runtime-kit-gates.log') -SimpleMatch 'test result: ok. 1 passed; 0 failed; 0 ignored' -Quiet)) { throw 'Native runtime gate did not execute its test' }
  } finally { $env:RUST4DELPHI_TEST_BIN = $priorTestBin }
  "PASS proof=$Arch suite=$Suite delphi_allocator=1 panic_unwind=$([int][bool]$PanicUnwind)" | Set-Content -LiteralPath (Join-Path $results 'PASS.txt')
} finally { $env:RUSTC = $priorRustc }
