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
  [switch]$ProofAcceptance
)

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
$root = (Resolve-Path $PSScriptRoot).Path
$proof = (Resolve-Path (Join-Path $root 'proof')).Path
$kit = (Resolve-Path -LiteralPath $KitRoot).Path
$runnerRoot = Join-Path $root 'runner-template'

function Resolve-KitInput {
  param([string]$Relative)
  $relativePath = $Relative.Replace('\','/')
  $name = ($relativePath -split '/')[-1]
  if ($relativePath.Contains('unwind/') -and $name -eq 'check_distinct_rdata_refs.py') { $name = 'check_unwind_rdata_refs.py' }
  foreach ($directory in @('src','tests','tools/python')) {
    $candidate = Join-Path $kit "$directory/$name"
    if (Test-Path -LiteralPath $candidate -PathType Leaf) { return $candidate }
  }
  throw "Rust kit input missing: $Relative"
}

$studio = 'C:\Program Files (x86)\Embarcadero\Studio\37.0'
$python = 'C:\Python314\python.exe'
$cdb = 'C:\Program Files (x86)\Windows Kits\10\Debuggers\x86\cdb.exe'
$dumpbinHost = if ($Arch -eq 'win64') { 'x64' } else { 'x86' }
$dumpbin = "C:\Program Files (x86)\Microsoft Visual Studio\2019\BuildTools\VC\Tools\MSVC\14.29.30133\bin\Hostx64\$dumpbinHost\dumpbin.exe"
$target = if ($Arch -eq 'win64') { 'x86_64-pc-windows-msvc' } else { 'i686-pc-windows-msvc' }
$targetShort = if ($Arch -eq 'win64') { 'win64' } else { 'win32' }

if (-not $DelphiAllocator) { throw 'The proof driver requires -DelphiAllocator' }
if ($PanicUnwind -and -not $ProofAcceptance) { throw '-PanicUnwind requires -ProofAcceptance' }
if ($PanicUnwind -and -not $Rustc) { throw '-PanicUnwind requires an absolute -Rustc path pinned to Rust 1.97.0' }
if ($Rustc) {
  if (-not [IO.Path]::IsPathRooted($Rustc) -or -not (Test-Path -LiteralPath $Rustc -PathType Leaf)) { throw '-Rustc must be an existing absolute path' }
  $Rustc = (Resolve-Path -LiteralPath $Rustc).Path
}
$allocationEstimate = if ($PanicUnwind) { 3GB } else { 1GB }
$volume = Get-PSDrive -Name ([IO.Path]::GetPathRoot([IO.Path]::GetFullPath($BuildRoot)).TrimEnd('\',':'))
$reserve = [Math]::Max(50GB,($volume.Free + $volume.Used) / 10)
if ($volume.Free - $allocationEstimate -lt $reserve) { throw "Disk reserve would be crossed: free=$($volume.Free) reserve=$reserve estimate=$allocationEstimate" }
$scratchRoot = Split-Path -Parent ([IO.Path]::GetFullPath($CargoTargetRoot))
$scratchBytes = if (Test-Path -LiteralPath $scratchRoot) { (Get-ChildItem -LiteralPath $scratchRoot -File -Recurse | Measure-Object Length -Sum).Sum } else { 0 }
if ($scratchBytes + $allocationEstimate -gt 5GB) { throw "Scratch budget would be crossed: existing=$scratchBytes estimate=$allocationEstimate budget=$([long]5GB)" }
if (Test-Path -LiteralPath $BuildRoot) {
  if (@(Get-ChildItem -Force -LiteralPath $BuildRoot).Count -ne 0) { throw "BuildRoot must be new or empty: $BuildRoot" }
} else { New-Item -ItemType Directory -Force -Path $BuildRoot | Out-Null }
$BuildRoot = (Resolve-Path $BuildRoot).Path
$results = Join-Path $BuildRoot 'results'
New-Item -ItemType Directory -Force -Path $results | Out-Null
$commands = Join-Path $results 'commands.log'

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

function Write-ProofSourceHashes {
  $files = @($CrateManifest,$RunnerManifest,$HostProject,$RegistrationExclusions)
  $artifactDirectories = [Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
  foreach ($directory in @($BuildRoot,$CargoTargetRoot) | Where-Object { $_ }) { [void]$artifactDirectories.Add([IO.Path]::GetFullPath($directory)) }
  foreach ($manifest in @($CrateManifest,$RunnerManifest) | Select-Object -Unique) {
    $workspaceLog = Join-Path $results ('workspace-' + [IO.Path]::GetFileName((Split-Path -Parent $manifest)) + '.log')
    Invoke-ProofCommand 'locate input workspace' 'cargo' @('locate-project','--workspace','--manifest-path',$manifest,'--message-format','plain') $workspaceLog
    $workspaceManifest = (Get-Content -Raw -LiteralPath $workspaceLog).Trim()
    if (-not (Test-Path -LiteralPath $workspaceManifest -PathType Leaf)) { throw "Workspace manifest missing: $workspaceManifest" }
    $files += $workspaceManifest
    [void]$artifactDirectories.Add([IO.Path]::GetFullPath((Join-Path (Split-Path -Parent $workspaceManifest) 'target')))
    $workspaceLock = Join-Path (Split-Path -Parent $workspaceManifest) 'Cargo.lock'
    if (Test-Path -LiteralPath $workspaceLock -PathType Leaf) { $files += $workspaceLock }
  }
  $directories = [Collections.Generic.Queue[string]]::new()
  foreach ($directory in @($root,$kit,(Split-Path -Parent $CrateManifest),(Split-Path -Parent $RunnerManifest)) | Select-Object -Unique) {
    $directories.Enqueue($directory)
    foreach ($name in @('target','.git','node_modules','build-evidence')) { [void]$artifactDirectories.Add([IO.Path]::GetFullPath((Join-Path $directory $name))) }
  }
  $visited = [Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
  while ($directories.Count -gt 0) {
    $directory = [IO.Path]::GetFullPath($directories.Dequeue())
    if (-not $visited.Add($directory)) { continue }
    foreach ($entry in Get-ChildItem -LiteralPath $directory -Force) {
      if ($entry.PSIsContainer) {
        if (-not $artifactDirectories.Contains($entry.FullName) -and -not ($entry.Attributes -band [IO.FileAttributes]::ReparsePoint)) { $directories.Enqueue($entry.FullName) }
      } elseif ($entry.Extension -notin '.obj','.o','.lib','.exe','.dll','.dcu','.pdb','.map','.rmeta','.rlib') { $files += $entry.FullName }
    }
  }
  $files += @(Get-ChildItem -LiteralPath (Split-Path -Parent $HostProject) -File | Where-Object Extension -in '.pas','.dpr','.inc','.res','.rc','.dfm','.fmx','.dproj','.cfg','.opt' | ForEach-Object FullName)
  $files = @($files | Sort-Object -Unique)
  $hashes = foreach ($file in $files) { Get-FileHash -LiteralPath $file -Algorithm SHA256 }
  $hashes | Select-Object Path,Hash | ConvertTo-Csv -NoTypeInformation | Set-Content -Encoding ascii -LiteralPath (Join-Path $results 'source-hashes.csv')
}

function Build-ProofLibrary {
  param([switch]$FramePointers,[switch]$PanicUnwind,[string]$Name = 'proof',[string]$Feature)
  if ($ProofAcceptance) {
    foreach ($file in @('stack.rs','useful.rs')) {
      if ((Get-FileHash -LiteralPath (Join-Path $proof "src/kit/$file")).Hash -ne (Get-FileHash -LiteralPath (Resolve-KitInput "source/$file")).Hash) { throw "Embedded proof kit source differs: $file" }
    }
  }
  $cargoTargetName = if ($PanicUnwind) { 'staticlib-panic-unwind' } else { 'staticlib' }
  $cargoTarget = Join-Path $CargoTargetRoot $cargoTargetName
  if ($ProofAcceptance) { Clear-ProofCompilerArtifacts $target $cargoTarget "staticlib-$Name" }
  $cargoArgs = @('rustc','--jobs','1','--lib','--release','--locked','--manifest-path',$crateManifest,'--target',$target,'--target-dir',$cargoTarget,'--crate-type','staticlib')
  if ($Feature) { $cargoArgs += @('--features',$Feature) }
  $cargoArgs += @('--','--print','native-static-libs')
  $panicStrategy = if ($PanicUnwind) { 'unwind' } else { 'abort' }
  $envArgs = @('-C','opt-level=2','-C','target-feature=+crt-static','-Z','tls-model=emulated','-C',"panic=$panicStrategy",'-C','lto=fat','-C','codegen-units=1','-Z','print-type-sizes','--cfg','delphi_allocator')
  if ($FramePointers) { $envArgs += @('-C','force-frame-pointers=yes') }
  $oldRustFlags = $env:RUSTFLAGS
  $oldBootstrap = $env:RUSTC_BOOTSTRAP
  try {
    $env:RUSTC_BOOTSTRAP = '1'
    $env:RUSTFLAGS = ($envArgs -join ' ')
    Invoke-ProofCommand "cargo $Name staticlib" 'cargo' $cargoArgs (Join-Path $results "cargo-$Name-staticlib.log")
  } finally { $env:RUSTFLAGS = $oldRustFlags; $env:RUSTC_BOOTSTRAP = $oldBootstrap }
  $lib = Join-Path $cargoTarget "$target\release\$LibraryName.lib"
  if (-not (Test-Path -LiteralPath $lib -PathType Leaf)) { throw "Proof static library missing: $lib" }
  $archive = Join-Path $BuildRoot "$Name.lib"
  Copy-Item -LiteralPath $lib -Destination $archive
  Push-Location $BuildRoot
  try {
    $object = Join-Path $BuildRoot "$Name-original.obj"
    $codegenParams = @{
      ArchiveTool=(Join-Path $studio 'bin64\llvm-ar.exe'); Archive=$archive
      MemberPattern=("^{0}[-.].*-cgu\.0\.rcgu\.o$" -f [regex]::Escape($LibraryName)); OriginalObject=$object
      ListLog=(Join-Path $results "$Name-archive-members.log"); ExtractLog=(Join-Path $results "$Name-extract-object.log")
      ListName="$Name archive members"; ExtractName="extract $Name codegen object"; Commands=$commands; Results=$results
    }
    $null = Get-RustCodegenObject @codegenParams
  } finally { Pop-Location }
  Write-ProofSourceHashes
  return $object
}

function Copy-KitProbeInputs {
  param([string]$Directory,[string]$ObjectPath)
  New-Item -ItemType Directory -Force -Path $Directory | Out-Null
  foreach ($file in @('stack.rs','useful.rs','stackprobe.dpr','extendedprobe.dpr','runtime.inc','bindings.inc')) {
    $source = if ($file -eq 'bindings.inc') { Join-Path $BuildRoot $file } else { Resolve-KitInput "source\$file" }
    Copy-Item -LiteralPath $source -Destination (Join-Path $Directory $file) -Force
  }
  Copy-Item -LiteralPath $ObjectPath -Destination (Join-Path $Directory 'rust.obj') -Force
}

function Set-ProofImportBindings {
  param([string]$Bindings)
  $text = Get-Content -Raw -LiteralPath $Bindings
  $text = $text.Replace("Module := GetModuleHandle('kernel32.dll');" + [Environment]::NewLine + "  __imp_ProcessPrng :=", "Module := LoadLibrary('bcryptprimitives.dll');" + [Environment]::NewLine + "  __imp_ProcessPrng :=")
  [IO.File]::WriteAllText($Bindings,$text)
}

function Invoke-ProofWin32Variant {
  param([string]$Name, [bool]$FramePointers, [string]$OriginalObject)
  $dir = Join-Path $BuildRoot $Name
  New-Item -ItemType Directory $dir | Out-Null
  foreach ($file in @('stack.rs','useful.rs','runtime.inc','extendedprobe.dpr','stackprobe.dpr')) { Copy-Item (Resolve-KitInput $file) $dir }
  Push-Location $dir
  try {
    if ($DelphiAllocator) {
      Test-AllocatorSource -SourceDir $dir -HostFile (Join-Path $dir 'extendedprobe.dpr')
      Test-AllocatorSource -SourceDir $dir -HostFile (Join-Path $dir 'stackprobe.dpr')
    }
    Copy-Item -LiteralPath $OriginalObject -Destination rust-original.obj
    $stripped = @('_memcpy','_memcmp','_memset','_memmove','_strlen','___emutls_get_address','___CxxFrameHandler3')
    if ($DelphiAllocator) { $stripped += @('_DelphiRustAlloc','_DelphiRustAllocZeroed','_DelphiRustDealloc','_DelphiRustRealloc') }
    Convert-Win32RustSymbols -Nm "$studio\bin64\llvm-nm.exe" -Objcopy "$studio\bin64\llvm-objcopy.exe" -OriginalObject 'rust-original.obj' -Object 'rust.obj' -RenameFile 'rename-symbols.txt' -OriginalUndefinedLog (Join-Path $results "$Name-undefined-original.log") -UndefinedLog (Join-Path $results "$Name-undefined.log") -Bindings 'bindings.inc' -Name $Name -StrippedSymbols $stripped -Commands $commands -Results $results
    Set-ProofImportBindings (Join-Path $dir 'bindings.inc')
    $shortObject = Shorten-PrivateSymbols (Join-Path $dir 'rust.obj') "kit-$Name"
    if ($shortObject -ne (Join-Path $dir 'rust.obj')) { Copy-Item -LiteralPath $shortObject -Destination (Join-Path $dir 'rust.obj') -Force }
    Invoke-ProofCommand -Name "$Name disassemble probes" -Exe "$studio\bin64\llvm-objdump.exe" -Arguments @('-d','--disassemble-symbols=_rust_stack_inner,_rust_stack_outer','rust.obj') -Log (Join-Path $results "$Name-disassembly.log")
    $disasm = Get-Content -Raw (Join-Path $results "$Name-disassembly.log")
    if (-not $disasm.Contains('calll')) { throw "$Name nonleaf call absent" }
    if ($FramePointers) {
      $innerExtent = 0x15; $outerExtent = 0x1d
      if (($disasm -notmatch 'pushl\s+%ebp') -or ($disasm -notmatch '(?m)^\s+14:\s+c3') -or ($disasm -notmatch '(?m)^\s+1c:\s+c3')) { throw "$Name frame-pointer layout changed" }
    } else {
      $innerExtent = 0x0f; $outerExtent = 0x17
      if (($disasm -notmatch '(?m)^\s+e:\s+c3') -or ($disasm -notmatch '(?m)^\s+16:\s+c3')) { throw "$Name control function extents changed" }
    }
    Invoke-ProofCommand -Name "$Name Delphi stack link" -Exe "$studio\bin\dcc32.exe" -Arguments (@('--no-config','-B','-GD') + @('-DDELPHI_RUST_ALLOCATOR') + @("-U$studio\lib\win32\release",'stackprobe.dpr')) -Log (Join-Path $results "$Name-delphi-stack-link.log")
    Invoke-ProofCommand -Name "$Name stack walk" -Exe '.\stackprobe.exe' -Arguments @() -Log (Join-Path $results "$Name-stackwalk.log")
    $text = Get-Content -Raw (Join-Path $results "$Name-stackwalk.log")
    $inner = [Convert]::ToUInt32(([regex]::Match($text, 'rust_stack_inner=RVA 0x([0-9A-F]+)')).Groups[1].Value, 16)
    $outer = [Convert]::ToUInt32(([regex]::Match($text, 'rust_stack_outer=RVA 0x([0-9A-F]+)')).Groups[1].Value, 16)
    $frames = @([regex]::Matches($text, 'frame\[\d+\]=RVA 0x([0-9A-F]+)') | ForEach-Object { [Convert]::ToUInt32($_.Groups[1].Value, 16) })
    $innerIndex = [array]::FindIndex($frames, [Predicate[UInt32]]{ param($x) $x -gt $inner -and $x -lt ($inner + $innerExtent) })
    $outerIndex = [array]::FindIndex($frames, [Predicate[UInt32]]{ param($x) $x -gt $outer -and $x -lt ($outer + $outerExtent) })
    if ($FramePointers) {
      if (($innerIndex -lt 0) -or ($outerIndex -le $innerIndex)) { throw "$Name did not capture both Rust frames in order" }
    } elseif (($innerIndex -lt 0) -or ($outerIndex -ne -1)) {
      throw "$Name no-frame-pointer control did not lose only the outer frame"
    }
    "inner_index=$innerIndex outer_index=$outerIndex" | Set-Content (Join-Path $results "$Name-frame-result.txt")

    Invoke-ProofCommand -Name "$Name Delphi allocation link" -Exe "$studio\bin\dcc32.exe" -Arguments (@('--no-config','-B') + @('-DDELPHI_RUST_ALLOCATOR') + @("-U$studio\lib\win32\release",'extendedprobe.dpr')) -Log (Join-Path $results "$Name-delphi-allocation-link.log")
    Invoke-ProofCommand -Name "$Name allocation and TLS" -Exe '.\extendedprobe.exe' -Arguments @() -Log (Join-Path $results "$Name-allocation-tls.log")
    $normal = Get-Content -Raw (Join-Path $results "$Name-allocation-tls.log")
    foreach ($required in @('Delphi 32-bit: 900 String/Vec cycles passed','8 worker threads: TLS isolation and 64-byte alignment passed','Emulated TLS allocations=9, freed=9','Float probe passed: scale=3 half=4.5 measure=12.5,37')) {
      if (-not $normal.Contains($required)) { throw "$Name runtime evidence missing: $required" }
    }
    if ($DelphiAllocator) { Test-AllocatorCounts $normal "$Name runtime" }
    Invoke-PanicGate -WorkingDirectory $dir -Executable '.\stackprobe.exe' -ExecutableLabel 'stackprobe.exe' -CommandLabel $Name -LogPrefix "$Name-panic" -Results $results -Commands $commands -RequireNumericFrame -IncludePanicWord
    Invoke-PanicGate -WorkingDirectory $dir -Executable '.\extendedprobe.exe' -ExecutableLabel 'extendedprobe.exe' -CommandLabel "$Name final EXE" -LogPrefix "$Name-final-exe-panic" -Results $results -Commands $commands -RequireNumericFrame -IncludePanicWord
    Invoke-ProofCommand -Name "$Name stack dependencies" -Exe $dumpbin -Arguments @('/dependents','stackprobe.exe') -Log (Join-Path $results "$Name-stack-dependencies.log")
    Check-Dependencies (Join-Path $results "$Name-stack-dependencies.log") -AllowAdvapi32
    Invoke-ProofCommand -Name "$Name allocation dependencies" -Exe $dumpbin -Arguments @('/dependents','extendedprobe.exe') -Log (Join-Path $results "$Name-allocation-dependencies.log")
    Check-Dependencies (Join-Path $results "$Name-allocation-dependencies.log")
  } finally { Pop-Location }
}

function Invoke-Win32ProofKitGates {
  param([string]$ObjectPath,[string]$FrameObjectPath)
  Invoke-ProofWin32Variant 'frame-pointer' $true $FrameObjectPath
  Invoke-ProofWin32Variant 'no-frame-pointer-control' $false $ObjectPath
  $fp = Join-Path $BuildRoot 'frame-pointer'
  @('sxn bpe','g','.echo ===STACK===','kb','.echo ===EXCEPTION===','!analyze -v','q') | Set-Content -Encoding ascii (Join-Path $fp 'cdb-commands.txt')
  $env:RUST_BACKTRACE = 'full'
  Invoke-ProofCommand -Name 'frame-pointer CDB panic' -Exe $cdb -Arguments @('-o','-G','-cf',(Join-Path $fp 'cdb-commands.txt'),(Join-Path $fp 'stackprobe.exe'),'--panic') -Log (Join-Path $results 'frame-pointer-cdb-panic.log')
  foreach ($required in @('intentional Rust panic from Delphi integration test','ExceptionCode: c0000409','FAST_FAIL_FATAL_APP_EXIT','Stack unwind information not available. Following frames may be wrong.')) {
    if (-not (Select-String -LiteralPath (Join-Path $results 'frame-pointer-cdb-panic.log') -SimpleMatch $required -Quiet)) { throw "CDB evidence missing: $required" }
  }
}
function Invoke-Win64ProofKitGates {
  param([string]$ObjectPath,[string]$OriginalObject,[int]$DerivedPdata)
  $directory = Join-Path $BuildRoot 'kit-proof-win64'
  Copy-KitProbeInputs $directory $ObjectPath
  $dcc = Join-Path $studio 'bin\dcc64.exe'
  Push-Location $directory
  try {
    Invoke-ProofCommand 'independent validator symbol self-test' $python @((Resolve-KitInput 'source\independent_validate.py'),'--self-test-map-symbols') (Join-Path $results 'independent-validator-self-test.log')
    Test-AllocatorSource -SourceDir $directory -HostFile (Join-Path $directory 'extendedprobe.dpr')
    if (Select-String -LiteralPath (Join-Path $directory 'extendedprobe.dpr') -SimpleMatch 'RtlAddFunctionTable' -Quiet) { throw 'Static proof kit host must not register function tables dynamically' }
    Invoke-ProofCommand 'proof Win64 kit final link' $dcc @('--no-config','-B','-GD','-DDELPHI_RUST_ALLOCATOR',"-U$(Join-Path $studio 'lib\win64\release')",'extendedprobe.dpr')
    $aliasMap = New-HostAliasMap $directory (Join-Path $directory 'extendedprobe.map') $OriginalObject 'proof' 'kit-host'
    Invoke-Win64HostGate -WorkingDirectory $directory -Python $python -PrepareScript (Resolve-KitInput 'source\prepare_rust.py') -OriginalObject $OriginalObject -InputExe 'extendedprobe.exe' -MergedExe 'merged.exe' -Map $aliasMap -DerivedPdata $DerivedPdata -RdataCheck (Resolve-KitInput 'source\check_distinct_rdata_refs.py') -MetadataCheck (Resolve-KitInput 'source\independent_validate.py') -Results $results -Commands $commands
    Invoke-ProofCommand 'proof Win64 kit normal integration' '.\merged.exe' @() (Join-Path $results 'kit-normal-integration.log')
    $normal = Get-Content -Raw -LiteralPath (Join-Path $results 'kit-normal-integration.log')
    foreach ($required in @("Static Rust unwind records=$DerivedPdata",'Static unwind stack walk passed:','Delphi 64-bit: 900 String/Vec cycles passed','8 worker threads: TLS isolation and 64-byte alignment passed','Emulated TLS allocations=9, freed=9','Float probe passed: scale=3 half=4.5 measure=12.5,37')) {
      if (-not $normal.Contains($required)) { throw "Proof Win64 kit evidence missing: $required" }
    }
    Test-AllocatorCounts -Text $normal -Name 'Proof Win64 runtime'
    Invoke-ProofCommand 'proof Win64 disassemble stack probes' (Join-Path $studio 'bin64/llvm-objdump.exe') @('-d','--disassemble-symbols=rust_stack_inner,rust_stack_outer',$OriginalObject) (Join-Path $results 'kit-stack-disassembly.log')
    Invoke-ProofCommand 'proof Win64 check stack offsets' $python @((Resolve-KitInput 'source/check_stack_offsets.py'),(Join-Path $results 'kit-stack-disassembly.log'),(Join-Path $results 'kit-normal-integration.log'))
    Invoke-Win64ImageReport -Dumpbin $dumpbin -Image (Join-Path $directory 'merged.exe') -Results $results -Commands $commands
    Invoke-PanicGate -WorkingDirectory $directory -Executable '.\merged.exe' -ExecutableLabel 'proof merged.exe' -CommandLabel 'proof Win64 merged' -LogPrefix 'proof-win64-merged-panic' -Results $results -Commands $commands -RequireTenFrames
  } finally { Pop-Location }
}

function New-HostAliasMap {
  param([string]$Directory,[string]$Map,[string]$OriginalObject,[string]$ObjectName,[string]$HostName)
  $symbolLog = Join-Path $results "$HostName-alias-symbols.log"
  Invoke-ProofCommand "$HostName alias original symbols" (Join-Path $studio 'bin64/llvm-nm.exe') @('--defined-only','--format=posix',$OriginalObject) $symbolLog
  $aliasMap = Join-Path $Directory "$HostName-aliases.map"
  $args = @((Join-Path $proof 'map-aliases.py'),'--map',$Map,'--output',$aliasMap,'--report',(Join-Path $results "$HostName-map-aliases.json"),'--symbols',$symbolLog)
  $renames = Join-Path $BuildRoot "$ObjectName-private-renames.txt"
  if (Test-Path -LiteralPath $renames) { $args += @('--renames',$renames) }
  foreach ($source in Get-ChildItem -LiteralPath $Directory -File | Where-Object Extension -in '.pas','.dpr') { $args += @('--source',$source.FullName) }
  Invoke-ProofCommand "$HostName source-backed map aliases" $python $args
  return $aliasMap
}

function Invoke-Runner {
  param([string]$TargetName,[string]$GuardInput,[string]$GuardOutput,[string]$OutputUnit,[string]$LayoutManifest,[string]$LayoutProgram,[string]$Feature,[string]$RegistrationReport,[string]$PanicBoundaryFunction,[string]$PanicBoundaryService,[switch]$ProofTokenService,[switch]$ExpectFailure)
  if (-not (Test-Path -LiteralPath $runnerManifest -PathType Leaf)) { throw "Runner template is missing: $runnerManifest" }
  $runnerTargetDir = Join-Path $CargoTargetRoot 'runner'
  if ($ProofAcceptance) { Clear-ProofCompilerArtifacts $TargetName $runnerTargetDir "runner-$TargetName-$Feature" }
  $args = @('run','--jobs','1','--release','--locked','--manifest-path',$runnerManifest,'--target',$TargetName,'--target-dir',$runnerTargetDir)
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
      $regenerationCommand += ' -PanicUnwind -Rustc <absolute-rust-1.97-rustc-path>'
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

function Clear-ProofCompilerArtifacts {
  param([string]$TargetName,[string]$TargetDirectory,[string]$Name)
  $cacheRoot = [IO.Path]::GetFullPath($CargoTargetRoot).TrimEnd('\','/')
  $resolvedTarget = [IO.Path]::GetFullPath($TargetDirectory)
  if (-not $resolvedTarget.StartsWith($cacheRoot + [IO.Path]::DirectorySeparatorChar,[StringComparison]::OrdinalIgnoreCase)) { throw "Compiler cleanup target is outside the owning cache: $resolvedTarget" }
  Invoke-ProofCommand "fresh compiler evidence $Name" 'cargo' @('clean','--locked','--manifest-path',$CrateManifest,'--package','interoptopus-delphi-proof','--release','--target',$TargetName,'--target-dir',$resolvedTarget) (Join-Path $results "$Name-package-clean.log")
}

function Invoke-DelphiHost {
  param([string]$UnitPath,[string]$ObjectPath,[string]$DirectoryName = 'host',[switch]$NoAllocator)
  $hostDir = Join-Path $BuildRoot $DirectoryName
  New-Item -ItemType Directory -Force -Path $hostDir | Out-Null
  foreach ($file in Get-ChildItem -LiteralPath (Split-Path -Parent $HostProject) -File | Where-Object Extension -in '.pas','.dpr','.inc') { Copy-Item -LiteralPath $file.FullName -Destination $hostDir -Force }
  Copy-Item -LiteralPath $UnitPath -Destination (Join-Path $hostDir "$UnitName.pas")
  Copy-Item -LiteralPath $ObjectPath -Destination (Join-Path $hostDir 'rust.obj')
  foreach ($runtimeFile in @('runtime.inc','bindings.inc')) {
    $runtimeSource = if ($runtimeFile -eq 'bindings.inc') { Join-Path $BuildRoot $runtimeFile } else { Resolve-KitInput "source\$runtimeFile" }
    if (Test-Path -LiteralPath $runtimeSource -PathType Leaf) { Copy-Item -LiteralPath $runtimeSource -Destination (Join-Path $hostDir $runtimeFile) -Force }
  }
  $dcc = if ($Arch -eq 'win64') { Join-Path $studio 'bin\dcc64.exe' } else { Join-Path $studio 'bin\dcc32.exe' }
  $lib = if ($Arch -eq 'win64') { Join-Path $studio 'lib\win64\release' } else { Join-Path $studio 'lib\win32\release' }
  Push-Location $hostDir
  try {
    $dccArgs = @('--no-config','-B','-GD',"-U$lib",(Split-Path -Leaf $HostProject))
    if (-not $NoAllocator) { $dccArgs += '-DDELPHI_RUST_ALLOCATOR' }
    Invoke-ProofCommand "$DirectoryName compile" $dcc $dccArgs (Join-Path $results "$DirectoryName-compile.log") -ExpectFailure:$NoAllocator -FailureText $(if ($NoAllocator) {'DELPHI_RUST_ALLOCATOR'})
  }
  finally { Pop-Location }
  return (Join-Path $hostDir (([IO.Path]::GetFileNameWithoutExtension($HostProject)) + '.exe'))
}

function Invoke-LayoutChecks {
  param([string]$UnitPath,[string]$Program32,[string]$Program64,[string]$Manifest32,[string]$Manifest64)
  $layoutRoot = Join-Path $BuildRoot 'layout'
  New-Item -ItemType Directory -Force -Path $layoutRoot | Out-Null
  Copy-Item -LiteralPath $UnitPath -Destination (Join-Path $layoutRoot "$UnitName.pas")
  foreach ($include in @('runtime.inc','bindings.inc')) {
    $includeSource = if ($include -eq 'bindings.inc') { Join-Path $BuildRoot $include } else { Resolve-KitInput "source\$include" }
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

function Test-LongPrivateSymbol {
  param([string]$Symbol,[string]$SymbolType)
  if ($Symbol -match '^_+R') { return $true }
  if ($SymbolType -ceq 'r') {
    foreach ($prefix in @('$cppxdata$','$ip2state$','$stateUnwindMap$')) {
      if ($Symbol.StartsWith($prefix,[StringComparison]::Ordinal) -and $Symbol.Substring($prefix.Length) -cmatch '^_+R') { return $true }
    }
  }
  if (($SymbolType -ceq 't') -and $Symbol.StartsWith('___ehhandler$',[StringComparison]::Ordinal) -and $Symbol.Substring('___ehhandler$'.Length) -cmatch '^_+R') { return $true }
  if (($SymbolType -ceq 't') -and ($Symbol -cmatch '^\?dtor\$[0-9]+@\?0\?_+R.*@4HA$')) { return $true }
  return $false
}

function Test-PrivateSymbolClassification {
  param([string]$Log)
  $cases = @(
    @{ Name='ordinary Rust symbol'; Symbol=('_R' + ('A' * 260)); Type='t'; Allowed=$true },
    @{ Name='cppxdata local read-only metadata'; Symbol=('$cppxdata$_R' + ('A' * 260)); Type='r'; Allowed=$true },
    @{ Name='ip2state local read-only metadata'; Symbol=('$ip2state$_R' + ('A' * 260)); Type='r'; Allowed=$true },
    @{ Name='state unwind map local read-only metadata'; Symbol=('$stateUnwindMap$_R' + ('A' * 260)); Type='r'; Allowed=$true },
    @{ Name='Rust destructor funclet'; Symbol=('?dtor$12@?0?_R' + ('A' * 260) + '@4HA'); Type='t'; Allowed=$true },
    @{ Name='Rust exception handler label'; Symbol=('___ehhandler$_R' + ('A' * 260)); Type='t'; Allowed=$true },
    @{ Name='arbitrary long symbol'; Symbol=('$unrelated$' + ('A' * 260)); Type='r'; Allowed=$false },
    @{ Name='nonlocal cppxdata'; Symbol=('$cppxdata$_R' + ('A' * 260)); Type='R'; Allowed=$false },
    @{ Name='wrong cppxdata suffix'; Symbol=('$cppxdata$not_R' + ('A' * 260)); Type='r'; Allowed=$false },
    @{ Name='nonlocal destructor funclet'; Symbol=('?dtor$12@?0?_R' + ('A' * 260) + '@4HA'); Type='T'; Allowed=$false },
    @{ Name='wrong destructor suffix'; Symbol=('?dtor$12@?0?_R' + ('A' * 260) + '@4HAX'); Type='t'; Allowed=$false },
    @{ Name='nonlocal exception handler'; Symbol=('___ehhandler$_R' + ('A' * 260)); Type='T'; Allowed=$false },
    @{ Name='non-Rust exception handler'; Symbol=('___ehhandler$not_R' + ('A' * 260)); Type='t'; Allowed=$false }
  )
  foreach ($case in $cases) {
    if ($case.Symbol.Length -le 255) { throw "Private-symbol control was not overlong: $($case.Name)" }
    $actual = Test-LongPrivateSymbol $case.Symbol $case.Type
    if ($actual -ne $case.Allowed) { throw "Private-symbol classification mismatch: $($case.Name) type=$($case.Type)" }
  }
  "PASS private-symbol classification controls=$($cases.Count)" | Set-Content -Encoding ascii -LiteralPath $Log
}

function Shorten-PrivateSymbols {
  param([string]$ObjectPath,[string]$Name)
  $symbolLog = Join-Path $results "$Name-private-symbols.log"
  Invoke-ProofCommand "$Name inspect private symbols" (Join-Path $studio 'bin64/llvm-nm.exe') @('--format=posix',$ObjectPath) $symbolLog
  $renames = foreach ($line in Get-Content -LiteralPath $symbolLog) {
    $fields = @($line -split '\s+' | Where-Object { $_.Length -gt 0 })
    if ($fields.Count -eq 0) { continue }
    $symbol = $fields[0]
    $symbolType = if ($fields.Count -gt 1) { $fields[1] } else { '' }
    if ($symbol.Length -gt 255) {
      if (-not (Test-LongPrivateSymbol $symbol $symbolType)) { throw "Unsupported long non-Rust symbol: $symbol" }
      $hash = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData([Text.Encoding]::UTF8.GetBytes($symbol)))
      "$symbol __delphi_private_$hash"
    }
  }
  if (@($renames).Count -eq 0) { return $ObjectPath }
  $renameFile = Join-Path $BuildRoot "$Name-private-renames.txt"
  $renames | Set-Content -LiteralPath $renameFile -Encoding ascii
  $shortObject = Join-Path $BuildRoot "$Name-short.obj"
  Invoke-ProofCommand "$Name shorten private symbols" (Join-Path $studio 'bin64/llvm-objcopy.exe') @("--redefine-syms=$renameFile",$ObjectPath,$shortObject)
  return $shortObject
}

function Prepare-ControlObject {
  param([string]$Original,[string]$Name)
  $objectPath = Join-Path $BuildRoot "$Name-link.obj"
  if ($Arch -eq 'win64') {
    $prepareLog = Join-Path $results "$Name-prepare.log"
    Invoke-ProofCommand "$Name prepare" $python @((Resolve-KitInput 'source/prepare_rust.py'),'object',$Original,$objectPath) $prepareLog
    $count = [int](Get-Content -Raw -LiteralPath $prepareLog).Trim()
  } else {
    Convert-Win32RustSymbols -Nm (Join-Path $studio 'bin64/llvm-nm.exe') -Objcopy (Join-Path $studio 'bin64/llvm-objcopy.exe') -OriginalObject $Original -Object $objectPath -RenameFile (Join-Path $BuildRoot "$Name-renames.txt") -OriginalUndefinedLog (Join-Path $results "$Name-undefined-original.log") -UndefinedLog (Join-Path $results "$Name-undefined.log") -Bindings (Join-Path $BuildRoot "$Name-bindings.inc") -Name $Name -StrippedSymbols @('_memcpy','_memcmp','_memset','_memmove','_strlen','___emutls_get_address','___CxxFrameHandler3','_DelphiRustAlloc','_DelphiRustAllocZeroed','_DelphiRustDealloc','_DelphiRustRealloc') -Commands $commands -Results $results
    $count = 0
  }
  return @{ Object=(Shorten-PrivateSymbols $objectPath $Name); Pdata=$count }
}

function Write-GeneratedNativeInputHashes {
  param([string]$Libcmt,[string]$Directory,[string]$Results)
  $files = @($Libcmt) + @(Get-ChildItem -LiteralPath $Directory -File | Where-Object Name -in @('typeinfo.obj','sizeddelete.obj','delete.obj','delete-original.obj'))
  $hashes = foreach ($file in $files) { Get-FileHash -LiteralPath $file -Algorithm SHA256 }
  $hashes | Select-Object Path,Hash | ConvertTo-Csv -NoTypeInformation | Set-Content -Encoding ascii -LiteralPath (Join-Path $Results 'native-unwind-input-hashes.csv')
}

function Invoke-GeneratedPanicBoundaryLane {
  if ($Arch -notin @('win32','win64')) { throw "Unsupported generated panic-unwind architecture: $Arch" }
  $lane = Join-Path $BuildRoot 'generated-panic-unwind'
  $laneResults = Join-Path $results 'generated-panic-unwind'
  New-Item -ItemType Directory -Force -Path $lane | Out-Null
  New-Item -ItemType Directory -Force -Path $laneResults | Out-Null
  Test-PrivateSymbolClassification (Join-Path $laneResults 'private-symbol-classification.log')
  # Unwind inputs are resolved from the kit's src, tests, and tools folders.
  foreach ($file in @('prepare_rust.py','validate_bindings.py')) {
    Copy-Item -LiteralPath (Resolve-KitInput "source/$file") -Destination (Join-Path $lane $file) -Force
  }
  foreach ($file in @('unwind_runtime.inc','typeinfo.inc','extract_typeinfo.py','independent_validate_unwind.py','check_distinct_rdata_refs.py')) {
    Copy-Item -LiteralPath (Resolve-KitInput "unwind/$file") -Destination (Join-Path $lane $file) -Force
  }
  if ($Arch -eq 'win32') {
    foreach ($file in @('merge_xdata.py','check_xdata_merge.py')) {
      Copy-Item -LiteralPath (Resolve-KitInput "unwind/$file") -Destination (Join-Path $lane $file) -Force
    }
  }

  $originalObject = Build-ProofLibrary -Name 'generated-panic-unwind' -PanicUnwind
  Copy-Item -LiteralPath $originalObject -Destination (Join-Path $lane 'rust-original.obj') -Force
  $laneObject = Join-Path $lane 'rust.obj'
  $pdata = 0
  if ($Arch -eq 'win32') {
    $libcmt = 'C:\Program Files (x86)\Microsoft Visual Studio\2019\BuildTools\VC\Tools\MSVC\14.29.30133\lib\x86\libcmt.lib'
    Invoke-ProofCommand 'generated unwind Win32 extract genuine CRT type info' $python @((Join-Path $lane 'extract_typeinfo.py'),'--arch','win32','--libcmt',$libcmt,'--llvm-ar',"$studio\bin64\llvm-ar.exe",'--build-root',$lane) (Join-Path $laneResults 'typeinfo-extract.log')
    Write-GeneratedNativeInputHashes $libcmt $lane $laneResults
    Copy-Item -LiteralPath (Join-Path $lane 'delete.obj') -Destination (Join-Path $lane 'delete-original.obj') -Force
    Invoke-ProofCommand 'generated unwind Win32 normalize CRT free import' (Join-Path $studio 'bin64\llvm-objcopy.exe') @('--redefine-sym=_free=free',(Join-Path $lane 'delete.obj'),(Join-Path $lane 'delete-normalized.obj')) (Join-Path $laneResults 'delete-normalize.log')
    Move-Item -LiteralPath (Join-Path $lane 'delete-normalized.obj') -Destination (Join-Path $lane 'delete.obj') -Force
    Invoke-ProofCommand 'generated unwind Win32 merge xdata contributions' $python @((Join-Path $lane 'merge_xdata.py'),(Join-Path $lane 'rust-original.obj'),(Join-Path $lane 'rust-xdata-merged.obj')) (Join-Path $laneResults 'merge-xdata.log')
    Get-FileHash -LiteralPath (Join-Path $lane 'rust-xdata-merged.obj') -Algorithm SHA256 | Select-Object Path,Hash | Format-List | Out-String | Set-Content (Join-Path $laneResults 'merged-object-hash.txt')
    Invoke-ProofCommand 'generated unwind Win32 xdata preservation and corruption controls' $python @((Join-Path $lane 'check_xdata_merge.py'),'--corrupt-demo',(Join-Path $lane 'rust-original.obj'),(Join-Path $lane 'rust-xdata-merged.obj')) (Join-Path $laneResults 'xdata-controls.log')
    @('__CxxThrowException@8 RustCxxThrowException') | Set-Content -LiteralPath (Join-Path $lane 'panic-renames.txt') -Encoding ascii
    $panicRenameArguments = @(('--redefine-syms=' + (Join-Path $lane 'panic-renames.txt')),(Join-Path $lane 'rust-xdata-merged.obj'),(Join-Path $lane 'rust-panic.obj'))
    if ($panicRenameArguments.Count -ne 3) { throw 'Generated unwind Win32 objcopy rename must receive exactly three arguments' }
    Invoke-ProofCommand 'generated unwind Win32 rename panic runtime symbol' (Join-Path $studio 'bin64\llvm-objcopy.exe') $panicRenameArguments (Join-Path $laneResults 'panic-renames.log')
    $stripped = @('_memcpy','_memcmp','_memset','_memmove','_strlen','___emutls_get_address','___CxxFrameHandler3','_DelphiRustAlloc','_DelphiRustAllocZeroed','_DelphiRustDealloc','_DelphiRustRealloc')
    Convert-Win32RustSymbols -Nm (Join-Path $studio 'bin64/llvm-nm.exe') -Objcopy (Join-Path $studio 'bin64/llvm-objcopy.exe') -OriginalObject (Join-Path $lane 'rust-panic.obj') -Object $laneObject -RenameFile (Join-Path $lane 'rename-symbols.txt') -OriginalUndefinedLog (Join-Path $laneResults 'undefined-original.log') -UndefinedLog (Join-Path $laneResults 'undefined.log') -Bindings (Join-Path $lane 'bindings.inc') -Name 'generated-unwind-win32' -StrippedSymbols $stripped -Commands $commands -Results $laneResults
    Set-ProofImportBindings (Join-Path $lane 'bindings.inc')
    $shortObject = Shorten-PrivateSymbols $laneObject 'generated-panic-unwind-win32'
    if ($shortObject -ne $laneObject) { Copy-Item -LiteralPath $shortObject -Destination $laneObject -Force }
  } else {
    $libcmt = 'C:\Program Files (x86)\Microsoft Visual Studio\2019\BuildTools\VC\Tools\MSVC\14.29.30133\lib\x64\libcmt.lib'
    Invoke-ProofCommand 'generated unwind Win64 extract genuine CRT type info' $python @((Join-Path $lane 'extract_typeinfo.py'),'--arch','win64','--libcmt',$libcmt,'--llvm-ar',"$studio\bin64\llvm-ar.exe",'--build-root',$lane) (Join-Path $laneResults 'typeinfo-extract.log')
    Write-GeneratedNativeInputHashes $libcmt $lane $laneResults
    $inspectPrecheck = Join-Path $laneResults 'inspect-imports-precheck.log'
    Invoke-ProofCommand 'Inspect generated unwind Rust imports precheck' (Join-Path $studio 'bin64/llvm-nm.exe') @('-u',(Join-Path $lane 'rust-original.obj')) $inspectPrecheck
    Get-Content -LiteralPath $inspectPrecheck | Set-Content -Encoding utf8 -LiteralPath (Join-Path $lane 'undefined.txt')
    Write-Bindings -Undefined (Join-Path $lane 'undefined.txt') -Destination (Join-Path $lane 'bindings.inc')
    Set-ProofImportBindings (Join-Path $lane 'bindings.inc')
    $prepareParams = @{
      Nm=(Join-Path $studio 'bin64\llvm-nm.exe'); Python=$python; PrepareScript=(Join-Path $lane 'prepare_rust.py')
      OriginalObject=(Join-Path $lane 'rust-original.obj'); Object=$laneObject; Undefined=(Join-Path $lane 'undefined.txt'); Bindings=(Join-Path $lane 'bindings.inc')
      InspectLog=(Join-Path $laneResults 'inspect-imports.log'); Results=$laneResults; Commands=$commands
    }
    Push-Location $lane
    try { $pdata = Invoke-Win64ObjectPrepare @prepareParams } finally { Pop-Location }
    if ($pdata -le 0) { throw "Generated Win64 Rust unwind record count must be positive: $pdata" }
    $shortObject = Shorten-PrivateSymbols $laneObject 'generated-panic-unwind-win64'
    if ($shortObject -ne $laneObject) { Copy-Item -LiteralPath $shortObject -Destination $laneObject -Force }
  }

  $guard = Join-Path $lane 'guard32.txt'
  $unit32 = Join-Path $lane "$UnitName.pas"
  $layout32 = Join-Path $lane 'layout32.json'
  $layoutProgram32 = Join-Path $lane 'layout-check32.dpr'
  $registration32 = Join-Path $lane 'registration32.txt'
  $panicFunctions = 'proof_panic_boundary,proof_panic_boundary_zero,proof_panic_boundary_zero_panic,proof_panic_boundary_pair,proof_panic_boundary_five,proof_panic_boundary_unsigned,proof_panic_boundary_mixed,proof_panic_boundary_unit_zero,proof_panic_boundary_unit_zero_panic,proof_panic_boundary_unit_pair,proof_panic_boundary_unit_unsigned,proof_panic_boundary_unit_mixed,proof_panic_boundary_unit_protocol,proof_panic_boundary_protocol,proof_panic_boundary_scalar_bool,proof_panic_boundary_scalar_u8,proof_panic_boundary_scalar_u16,proof_panic_boundary_scalar_u32,proof_panic_boundary_scalar_u64,proof_panic_boundary_scalar_usize,proof_panic_boundary_scalar_i8,proof_panic_boundary_scalar_i16,proof_panic_boundary_scalar_i32,proof_panic_boundary_scalar_i64,proof_panic_boundary_scalar_isize,proof_panic_boundary_scalar_f32,proof_panic_boundary_scalar_f64,proof_panic_boundary_scalar_mixed,proof_panic_boundary_scalar_unit_mixed,proof_panic_boundary_scalar_unit_panic,proof_panic_boundary_scalar_panic_bool,proof_panic_boundary_scalar_panic_u8,proof_panic_boundary_scalar_panic_u16,proof_panic_boundary_scalar_panic_u32,proof_panic_boundary_scalar_panic_u64,proof_panic_boundary_scalar_panic_usize,proof_panic_boundary_scalar_panic_i8,proof_panic_boundary_scalar_panic_i16,proof_panic_boundary_scalar_panic_i32,proof_panic_boundary_scalar_panic_i64,proof_panic_boundary_scalar_panic_isize,proof_panic_boundary_scalar_panic_f32,proof_panic_boundary_scalar_panic_f64,proof_panic_boundary_samebits_currency,proof_panic_boundary_samebits_datetime,proof_panic_boundary_samebits_byte_bool,proof_panic_boundary_samebits_word_bool,proof_panic_boundary_samebits_long_bool,proof_panic_boundary_samebits_record,proof_panic_boundary_pod_r1,proof_panic_boundary_pod_r8,proof_panic_boundary_pod_r12,proof_panic_boundary_pod_r16,proof_panic_boundary_pod_r24,proof_panic_boundary_pod_r32,proof_panic_boundary_pod_fixed_array,proof_panic_boundary_pod_fieldless,proof_panic_boundary_pod_payload,proof_panic_boundary_pod_option,proof_panic_boundary_pod_result,proof_panic_boundary_matrix_cstr_input,proof_panic_boundary_matrix_cstr_output,proof_panic_boundary_matrix_slice_input,proof_panic_boundary_matrix_slice_output,proof_panic_boundary_matrix_slice_mut,proof_panic_boundary_matrix_pointer,proof_panic_boundary_matrix_string,proof_panic_boundary_matrix_vec,proof_panic_boundary_matrix_wire_string,proof_panic_boundary_matrix_result_string,proof_panic_boundary_matrix_callback,proof_panic_boundary_matrix_fnptr,proof_panic_boundary_wire_nested,proof_panic_boundary_wire_vec_map,proof_panic_boundary_wire_option,proof_panic_boundary_wire_same_bits,proof_panic_boundary_wire_record_key,proof_panic_boundary_wire_malformed,proof_panic_boundary_setup_two_strings,proof_service_create,proof_service_call,proof_service_dispose'
  Invoke-Runner 'i686-pc-windows-msvc' $null $guard $unit32 $layout32 $layoutProgram32 $null $registration32 $panicFunctions -PanicBoundaryService 'CallbackCtorService,UniqueZstService,SharedZstService' -ProofTokenService
  if (-not (Test-Path -LiteralPath $guard -PathType Leaf)) { throw 'Generated unwind runner did not produce the i686 guard file' }
  $unit64 = Join-Path $lane "$UnitName.pas"
  $layout64 = Join-Path $lane 'layout64.json'
  $layoutProgram64 = Join-Path $lane 'layout-check64.dpr'
  $registration64 = Join-Path $lane 'registration64.txt'
  Invoke-Runner 'x86_64-pc-windows-msvc' $guard $null $unit64 $layout64 $layoutProgram64 $null $registration64 $panicFunctions -PanicBoundaryService 'CallbackCtorService,UniqueZstService,SharedZstService' -ProofTokenService
  $selectedRegistration = if ($Arch -eq 'win64') { $registration64 } else { $registration32 }
  Test-Registration $originalObject $selectedRegistration 'generated-panic-boundary'

  $hostDir = Join-Path $lane 'host'
  New-Item -ItemType Directory -Force -Path $hostDir | Out-Null
  foreach ($file in Get-ChildItem -LiteralPath (Split-Path -Parent $HostProject) -File | Where-Object Extension -in '.pas','.dpr','.inc') {
    Copy-Item -LiteralPath $file.FullName -Destination $hostDir -Force
  }
  Copy-Item -LiteralPath $unit64 -Destination (Join-Path $hostDir "$UnitName.pas") -Force
  Copy-Item -LiteralPath $laneObject -Destination (Join-Path $hostDir 'rust.obj') -Force
  foreach ($runtimeFile in @('runtime.inc','bindings.inc')) {
    $sourcePath = if ($runtimeFile -eq 'bindings.inc') { Join-Path $lane 'bindings.inc' } else { Resolve-KitInput "source/$runtimeFile" }
    Copy-Item -LiteralPath $sourcePath -Destination (Join-Path $hostDir $runtimeFile) -Force
  }
  foreach ($file in @('unwind_runtime.inc','typeinfo.inc','typeinfo.obj','sizeddelete.obj','delete.obj')) {
    $sourcePath = Join-Path $lane $file
    if (-not (Test-Path -LiteralPath $sourcePath -PathType Leaf)) { throw "Generated unwind link input missing: $sourcePath" }
    Copy-Item -LiteralPath $sourcePath -Destination (Join-Path $hostDir $file) -Force
  }
  $dcc = if ($Arch -eq 'win64') { Join-Path $studio 'bin/dcc64.exe' } else { Join-Path $studio 'bin/dcc32.exe' }
  $lib = if ($Arch -eq 'win64') { Join-Path $studio 'lib/win64/release' } else { Join-Path $studio 'lib/win32/release' }
  Push-Location $hostDir
  try {
    Invoke-ProofCommand 'generated unwind Delphi host link' $dcc @('--no-config','-B','-GD','-DREAL_TYPE_INFO','-DDELPHI_RUST_ALLOCATOR','-DDELPHI_RUST_PANIC_BOUNDARY',"-U$lib",(Split-Path -Leaf $HostProject)) (Join-Path $laneResults 'host-link.log')
  } finally { Pop-Location }
  $hostExe = Join-Path $hostDir (([IO.Path]::GetFileNameWithoutExtension($HostProject)) + '.exe')

  if ($Arch -eq 'win64') {
    Invoke-ProofCommand 'generated panic-boundary validator symbol self-test' $python @((Resolve-KitInput 'source/unwind/independent_validate_unwind.py'),'--self-test-map-symbols') (Join-Path $laneResults 'independent-validator-self-test.log')
    $hostMap = Join-Path $hostDir (([IO.Path]::GetFileNameWithoutExtension($HostProject)) + '.map')
    $hostAliasMap = New-HostAliasMap $hostDir $hostMap (Join-Path $lane 'rust-original.obj') 'generated-panic-unwind-win64' 'generated-panic-boundary-host'
    Invoke-Win64HostGate -WorkingDirectory $hostDir -Python $python -PrepareScript (Resolve-KitInput 'source/prepare_rust.py') -OriginalObject (Join-Path $lane 'rust-original.obj') -InputExe (Split-Path -Leaf $hostExe) -MergedExe 'ProofHost-merged.exe' -Map $hostAliasMap -DerivedPdata $pdata -RdataCheck (Join-Path $lane 'check_distinct_rdata_refs.py') -MetadataCheck (Join-Path $lane 'independent_validate_unwind.py') -Results $laneResults -Commands $commands
    Invoke-ProofCommand 'generated panic-boundary required .data corruption control' $python @((Resolve-KitInput 'source/unwind/independent_validate_unwind.py'),'--require-data-relocation','--corrupt-demo',(Join-Path $lane 'rust-original.obj'),(Join-Path $hostDir 'ProofHost-merged.exe'),$hostAliasMap,$hostExe) (Join-Path $laneResults 'data-relocation-control.log')
    $hostExe = Join-Path $hostDir 'ProofHost-merged.exe'
    Invoke-Win64ImageReport -Dumpbin $dumpbin -Image $hostExe -Results $laneResults -Commands $commands -AllowAdvapi32
  } else {
    Invoke-ProofCommand 'generated panic-boundary Dump dependencies' $dumpbin @('/dependents',$hostExe) (Join-Path $laneResults 'dump-dependencies.log')
    Check-Dependencies -Log (Join-Path $laneResults 'dump-dependencies.log') -AllowAdvapi32
  }

  $fullLog = Join-Path $laneResults 'generated-unwind-full-host.log'
  Invoke-ProofCommand 'generated unwind full host' $hostExe @('--full') $fullLog
  foreach ($marker in @(
    'AC2 raw declarations passed',
    'AC4 managed wrappers passed',
    'AC5 managed Result and nil service passed',
    'AC6 callback containment and Drop passed',
    'AC8 Wire ownership and record keys passed',
    'AC9 same-bits Wire values passed')) {
    if (-not (Select-String -LiteralPath $fullLog -SimpleMatch $marker -Quiet)) { throw "Generated unwind full host did not report $marker" }
  }
  $fullAllocatorLine = Select-String -LiteralPath $fullLog -Pattern '^ALLOC counts allocs=([0-9]+) deallocs=([0-9]+)$' | Select-Object -Last 1
  if ($null -eq $fullAllocatorLine) { throw 'Generated unwind full host did not report allocator counts' }
  $fullAllocatorMatch = [regex]::Match($fullAllocatorLine.Line,'^ALLOC counts allocs=([0-9]+) deallocs=([0-9]+)$')
  if (-not $fullAllocatorMatch.Success -or [int64]$fullAllocatorMatch.Groups[1].Value -le 0 -or [int64]$fullAllocatorMatch.Groups[1].Value -ne [int64]$fullAllocatorMatch.Groups[2].Value) { throw 'Generated unwind full-host allocator counts are not positive and balanced' }

  $successLog = Join-Path $laneResults 'panic-boundary-positive.log'
  Invoke-ProofCommand 'generated panic-boundary positive host' $hostExe @('--panic-boundary') $successLog
  if (-not (Select-String -LiteralPath $successLog -SimpleMatch 'PASS generated panic boundary cases=7 raw_controls=5 protocol_controls=6 finally=true payload_drop=true' -Quiet)) { throw 'Generated panic-boundary host did not report all positive assertions' }
  if (-not (Select-String -LiteralPath $successLog -SimpleMatch 'PASS generated panic arity zero=2 pair=2 five=2 ordered=true single_call=true unchanged_result=true' -Quiet)) { throw 'Generated panic-boundary host did not report zero and multiple-input assertions' }
  if (-not (Select-String -LiteralPath $successLog -SimpleMatch 'PASS generated unit panic boundary normal=2 panic=2 raw_controls=3 protocol_controls=6 ordered=true single_call=true guard_cleanup=true payload_drop=true' -Quiet)) { throw 'Generated unit panic-boundary host did not report all procedure assertions' }
  if (-not (Select-String -LiteralPath $successLog -SimpleMatch 'PASS generated u32 panic boundary values=0,2147483647,2147483648,4294967295 mixed_order=true raw_sentinel=true single_call=true payload_drop=true' -Quiet)) { throw 'Generated u32 panic-boundary host did not report all unsigned assertions' }
  if (-not (Select-String -LiteralPath $successLog -SimpleMatch 'PASS generated scalar panic boundary values=13 mixed_order=true raw_sentinels=13 single_call=true guard_cleanup=true payload_cleanup=true recovery=true' -Quiet)) { throw 'Generated scalar panic-boundary host did not report all scalar assertions' }
  if (-not (Select-String -LiteralPath $successLog -SimpleMatch 'PASS panic boundary samebits=5 pod_records=7 tags=4 calls=38 raw_sentinels=17 panic_once=true guard_cleanup=true payload_cleanup=true' -Quiet)) { throw 'Generated same-bits/POD panic-boundary host did not report all assertions' }
  if (-not (Select-String -LiteralPath $successLog -SimpleMatch 'PASS panic boundary borrowed=6 managed=5 callbacks=5 fnptr=1 calls=39 raw_sentinels=11 payloads=23 cleanup=true recovery=true' -Quiet)) { throw 'Generated borrowed/managed panic-boundary host did not report all assertions' }
  if (-not (Select-String -LiteralPath $successLog -SimpleMatch 'PASS panic boundary Wire nested=true vec_map=true option=true samebits=true record_key=true malformed=true calls=19 raw_sentinels=6 panic=12 cleanup=true' -Quiet)) { throw 'Generated Wire panic-boundary host did not report all assertions' }
  if (-not (Select-String -LiteralPath $successLog -SimpleMatch 'PASS panic boundary setup cleanup two_strings=true second_conversion=true first_rust_alloc=1 first_rust_free=1 body_calls=0 delphi_temp_cleanup=true' -Quiet)) { throw 'Generated panic-boundary two-String setup cleanup host did not report all assertions' }
  if (-not (Select-String -LiteralPath $successLog -SimpleMatch 'PASS native service callback_ctor normal=true callback_primary=true owner_drop_once=true secondary_drop_panic=true method_poison=true reentrant_close=true deferred_destroy=true allocation_failure=true no_leak=true' -Quiet)) { throw 'Generated native service callback-constructor host did not report all assertions' }
  if (-not (Select-String -LiteralPath $successLog -SimpleMatch 'PASS native pointer services unique_zst=2 distinct=2 shared_arc_zst=2 distinct=2 reentrant=true null=true drops_exact=true ordinary_pointer=true' -Quiet)) { throw 'Generated native pointer service host did not report all assertions' }
  $allocatorLine = Select-String -LiteralPath $successLog -Pattern '^ALLOC panic-boundary counts allocs=([0-9]+) deallocs=([0-9]+)$' | Select-Object -Last 1
  if ($null -eq $allocatorLine) { throw 'Generated panic-boundary host did not report allocator counts' }
  $allocatorMatch = [regex]::Match($allocatorLine.Line,'^ALLOC panic-boundary counts allocs=([0-9]+) deallocs=([0-9]+)$')
  if (-not $allocatorMatch.Success -or [int64]$allocatorMatch.Groups[1].Value -le 0 -or [int64]$allocatorMatch.Groups[1].Value -ne [int64]$allocatorMatch.Groups[2].Value) { throw 'Generated panic-boundary allocator counts are not positive and balanced' }
  $serviceLog = Join-Path $laneResults 'service-disposal-positive.log'
  Invoke-ProofCommand 'generated service disposal positive host' $hostExe @('--service-disposal') $serviceLog
  if (-not (Select-String -LiteralPath $serviceLog -SimpleMatch 'PASS service disposal normal=true constructor_panic_cleanup=true mutation_poison=true poisoned_disposal=true destructor_panic_consumes=true stale_rejected=true fresh_recovery=true finally=true' -Quiet)) { throw 'Generated service-disposal host did not report all positive assertions' }
  $serviceAllocatorLine = Select-String -LiteralPath $serviceLog -Pattern '^ALLOC service-disposal counts allocs=([0-9]+) deallocs=([0-9]+)$' | Select-Object -Last 1
  if ($null -eq $serviceAllocatorLine) { throw 'Generated service-disposal host did not report allocator counts' }
  $serviceAllocatorMatch = [regex]::Match($serviceAllocatorLine.Line,'^ALLOC service-disposal counts allocs=([0-9]+) deallocs=([0-9]+)$')
  if (-not $serviceAllocatorMatch.Success -or [int64]$serviceAllocatorMatch.Groups[1].Value -le 0 -or [int64]$serviceAllocatorMatch.Groups[1].Value -ne [int64]$serviceAllocatorMatch.Groups[2].Value) { throw 'Generated service-disposal allocator counts are not positive and balanced' }
  $controlMessages = @{ text='panic boundary diagnostic text'; finally='panic boundary finally'; status='panic boundary diagnostic status/lengths'; payload='panic boundary Rust payload cleanup'; forwarding='panic boundary forwarded argument order'; 'unit-forwarding'='unit panic boundary forwarded argument order'; 'u32-forwarding'='u32 forwarding preserves 2147483648 as unsigned'; 'scalar-u64-forwarding'='scalar u64 forwarding preserves high-bit value' }
  foreach ($control in @('text','finally','status','payload','forwarding','unit-forwarding','u32-forwarding','scalar-u64-forwarding')) {
    $name = "generated panic-boundary control $control"
    $controlLog = Join-Path $laneResults "panic-boundary-control-$control.log"
    Invoke-ProofCommand $name $hostExe @("--panic-boundary-control-$control") $controlLog -ExpectFailure -FailureText $controlMessages[$control]
    if (-not (Select-String -LiteralPath $commands -SimpleMatch ("EXIT {0}: 2" -f $name) -Quiet)) { throw "$name did not exit with status 2" }
  }
  $generatedServiceLog = Join-Path $laneResults 'generated-service-lifecycle-positive.log'
  Invoke-ProofCommand 'generated service lifecycle positive host' $hostExe @('--generated-service-lifecycle') $generatedServiceLog
  if (-not (Select-String -LiteralPath $generatedServiceLog -SimpleMatch 'PASS generated service lifecycle constructor_cleanup=true busy_rejection=true normal_close_free=true local_closed_call=true method_poison=true close_panic_consumed=true destructor_exception_preserved=true fresh_recovery=true' -Quiet)) { throw 'Generated service-lifecycle host did not report all positive assertions' }
  $generatedServiceAllocatorLine = Select-String -LiteralPath $generatedServiceLog -Pattern '^ALLOC generated-service-lifecycle counts allocs=([0-9]+) deallocs=([0-9]+)$' | Select-Object -Last 1
  if ($null -eq $generatedServiceAllocatorLine) { throw 'Generated service-lifecycle host did not report allocator counts' }
  $generatedServiceAllocatorMatch = [regex]::Match($generatedServiceAllocatorLine.Line,'^ALLOC generated-service-lifecycle counts allocs=([0-9]+) deallocs=([0-9]+)$')
  if (-not $generatedServiceAllocatorMatch.Success -or [int64]$generatedServiceAllocatorMatch.Groups[1].Value -le 0 -or [int64]$generatedServiceAllocatorMatch.Groups[1].Value -ne [int64]$generatedServiceAllocatorMatch.Groups[2].Value) { throw 'Generated service-lifecycle allocator counts are not positive and balanced' }
  $lifecycleControlMessages = @{
    'token-reset'='Raw assertion failed: generated-token-reset'
    'destructor-preservation'='Raw assertion failed: destructor-exception-preservation'
  }
  foreach ($control in @('token-reset','destructor-preservation')) {
    $name = "generated service lifecycle control $control"
    $controlLog = Join-Path $laneResults "generated-service-lifecycle-control-$control.log"
    Invoke-ProofCommand $name $hostExe @("--generated-service-lifecycle-control-$control") $controlLog -ExpectFailure -FailureText $lifecycleControlMessages[$control]
    if (-not (Select-String -LiteralPath $commands -SimpleMatch ("EXIT {0}: 2" -f $name) -Quiet)) { throw "$name did not exit with status 2" }
  }
  $serviceControlMessages = @{
    reuse='Raw assertion failed: service stale token rejection control'
    drop='Raw assertion failed: service destructor field cleanup control'
  }
  foreach ($control in @('reuse','drop')) {
    $name = "generated service-disposal control $control"
    $controlLog = Join-Path $laneResults "service-disposal-control-$control.log"
    Invoke-ProofCommand $name $hostExe @("--service-disposal-control-$control") $controlLog -ExpectFailure -FailureText $serviceControlMessages[$control]
    if (-not (Select-String -LiteralPath $commands -SimpleMatch ("EXIT {0}: 2" -f $name) -Quiet)) { throw "$name did not exit with status 2" }
  }
}

$priorCargoHome = $env:CARGO_HOME
$priorBacktrace = $env:RUST_BACKTRACE
$priorRustc = $env:RUSTC
$priorReleaseLto = $env:CARGO_PROFILE_RELEASE_LTO
$priorReleaseOpt = $env:CARGO_PROFILE_RELEASE_OPT_LEVEL
$priorReleaseUnits = $env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS
$priorReleasePanic = $env:CARGO_PROFILE_RELEASE_PANIC
try {
  $env:CARGO_PROFILE_RELEASE_LTO = 'fat'
  $env:CARGO_PROFILE_RELEASE_OPT_LEVEL = '2'
  $env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS = '1'
  $env:CARGO_PROFILE_RELEASE_PANIC = 'abort'
  if ($Rustc) { $env:RUSTC = $Rustc }
  Import-Module (Resolve-KitInput 'DelphiRustKit.psm1') -Force
  if ($PanicUnwind) {
    Invoke-ProofCommand 'verify pinned Rustc version' $Rustc @('--version') (Join-Path $results 'rustc-version.log')
    if (-not (Select-String -LiteralPath (Join-Path $results 'rustc-version.log') -Pattern '^rustc 1\.97\.0(?:\s|$)' -Quiet)) { throw '-PanicUnwind requires rustc 1.97.0' }
  }
  $object = Build-ProofLibrary

  $objectForLink = $object
  if ($Arch -eq 'win32') {
    $normalized = Join-Path $BuildRoot 'proof.obj'
    $symbolParams = @{
      Nm=(Join-Path $studio 'bin64\llvm-nm.exe'); Objcopy=(Join-Path $studio 'bin64\llvm-objcopy.exe')
      OriginalObject=$object; Object=$normalized; RenameFile=(Join-Path $BuildRoot 'rename-symbols.txt')
      OriginalUndefinedLog=(Join-Path $results 'proof-undefined-original.log'); UndefinedLog=(Join-Path $results 'proof-undefined.log')
      Bindings=(Join-Path $BuildRoot 'bindings.inc'); Name='proof'; StrippedSymbols=@('_memcpy','_memcmp','_memset','_memmove','_strlen','___emutls_get_address','___CxxFrameHandler3','_DelphiRustAlloc','_DelphiRustAllocZeroed','_DelphiRustDealloc','_DelphiRustRealloc'); Commands=$commands; Results=$results
    }
    Convert-Win32RustSymbols @symbolParams
    Set-ProofImportBindings (Join-Path $BuildRoot 'bindings.inc')
    if (Test-Path -LiteralPath $normalized -PathType Leaf) { $objectForLink = Shorten-PrivateSymbols $normalized 'proof' }
    $frameOriginal = Build-ProofLibrary -FramePointers -Name 'proof-frame'
    $frameNormalized = Join-Path $BuildRoot 'proof-frame.obj'
    $frameSymbolParams = @{
      Nm=(Join-Path $studio 'bin64\llvm-nm.exe'); Objcopy=(Join-Path $studio 'bin64\llvm-objcopy.exe')
      OriginalObject=$frameOriginal; Object=$frameNormalized; RenameFile=(Join-Path $BuildRoot 'rename-frame-symbols.txt')
      OriginalUndefinedLog=(Join-Path $results 'proof-frame-undefined-original.log'); UndefinedLog=(Join-Path $results 'proof-frame-undefined.log')
      Bindings=(Join-Path $BuildRoot 'bindings.inc'); Name='proof-frame'; StrippedSymbols=@('_memcpy','_memcmp','_memset','_memmove','_strlen','___emutls_get_address','___CxxFrameHandler3','_DelphiRustAlloc','_DelphiRustAllocZeroed','_DelphiRustDealloc','_DelphiRustRealloc'); Commands=$commands; Results=$results
    }
    Convert-Win32RustSymbols @frameSymbolParams
    Set-ProofImportBindings (Join-Path $BuildRoot 'bindings.inc')
    $objectForLink = Shorten-PrivateSymbols $frameNormalized 'proof-frame'
    Invoke-Win32ProofKitGates -ObjectPath $object -FrameObjectPath $frameOriginal
  }
  if ($Arch -eq 'win64') {
    $prepared = Join-Path $BuildRoot 'proof.obj'
    $prepareParams = @{
      Nm=(Join-Path $studio 'bin64\llvm-nm.exe'); Python=$python; PrepareScript=(Resolve-KitInput 'source\prepare_rust.py')
      OriginalObject=$object; Object=$prepared; Undefined=(Join-Path $BuildRoot 'undefined.txt'); Bindings=(Join-Path $BuildRoot 'bindings.inc')
      InspectLog=(Join-Path $results 'proof-inspect-imports.log'); Results=$results; Commands=$commands
    }
    Copy-Item -LiteralPath (Resolve-KitInput 'source\validate_bindings.py') -Destination (Join-Path $BuildRoot 'validate_bindings.py') -Force
    $inspectParams = @{ Nm=(Join-Path $studio 'bin64\llvm-nm.exe'); InspectLog=(Join-Path $results 'proof-inspect-imports-precheck.log') }
    Invoke-ProofCommand -Name 'Inspect Rust imports precheck' -Exe $inspectParams.Nm -Arguments @('-u',$object) -Log $inspectParams.InspectLog
    Get-Content $inspectParams.InspectLog | Set-Content -Encoding utf8 (Join-Path $BuildRoot 'undefined.txt')
    Write-Bindings -Undefined (Join-Path $BuildRoot 'undefined.txt') -Destination (Join-Path $BuildRoot 'bindings.inc')
    Set-ProofImportBindings (Join-Path $BuildRoot 'bindings.inc')
    Push-Location $BuildRoot
    try { $pdata = Invoke-Win64ObjectPrepare @prepareParams } finally { Pop-Location }
    $objectForLink = Shorten-PrivateSymbols $prepared 'proof'
    Invoke-Win64ProofKitGates -ObjectPath $objectForLink -OriginalObject $object -DerivedPdata $pdata
  }
  $guard32 = Join-Path $BuildRoot 'guard-win32.txt'
  $unit32 = Join-Path $BuildRoot "$UnitName.pas"
  $layout32 = Join-Path $BuildRoot 'layout-win32.json'
  $registration32 = Join-Path $BuildRoot 'registration-win32.txt'
  $layoutProgram32 = Join-Path $BuildRoot 'layout-check-win32.dpr'
  Invoke-Runner 'i686-pc-windows-msvc' $null $guard32 $unit32 $layout32 $layoutProgram32 $null $registration32
  if (-not (Test-Path -LiteralPath $guard32 -PathType Leaf)) { throw 'Runner did not produce the required i686 guard file' }
  if (-not (Test-Path -LiteralPath $layout32 -PathType Leaf)) { throw 'Runner did not produce the i686 layout manifest' }
  if (-not (Test-Path -LiteralPath $registration32 -PathType Leaf)) { throw 'Runner did not produce the i686 registration report' }
  if ((Get-Item -LiteralPath $registration32).Length -eq 0) { throw 'The i686 registration report is empty' }
  if (-not (Test-Path -LiteralPath $layoutProgram32 -PathType Leaf)) { throw 'Runner did not produce the i686 layout check program' }
  $unit64 = Join-Path $BuildRoot "$UnitName.pas"
  $layout64 = Join-Path $BuildRoot 'layout-win64.json'
  $registration64 = Join-Path $BuildRoot 'registration-win64.txt'
  $layoutProgram64 = Join-Path $BuildRoot 'layout-check-win64.dpr'
  Invoke-Runner 'x86_64-pc-windows-msvc' $guard32 $null $unit64 $layout64 $layoutProgram64 $null $registration64
  if (-not (Test-Path -LiteralPath $layout64 -PathType Leaf)) { throw 'Runner did not produce the x86_64 layout manifest' }
  if (-not (Test-Path -LiteralPath $registration64 -PathType Leaf)) { throw 'Runner did not produce the x86_64 registration report' }
  if ((Get-Item -LiteralPath $registration64).Length -eq 0) { throw 'The x86_64 registration report is empty' }
  if (-not (Test-Path -LiteralPath $layoutProgram64 -PathType Leaf)) { throw 'Runner did not produce the x86_64 layout check program' }
  Invoke-LayoutChecks $unit64 $layoutProgram32 $layoutProgram64 $layout32 $layout64
  if ($ProofAcceptance) {
    $selectedManifest = if ($Arch -eq 'win64') { $layout64 } else { $layout32 }
    Invoke-ProofCommand 'independent Rust layout compare' $python @((Join-Path $proof 'check-rust-layout.py'),$selectedManifest,"$selectedManifest.rust.txt",(Join-Path $results 'cargo-proof-staticlib.log'),(Join-Path $results "runner-$target-.log"))
  }
  $hostExe = Invoke-DelphiHost $unit64 $objectForLink

  if ($Arch -eq 'win64') {
    $generatedResults = Join-Path $results 'generated-host'
    New-Item -ItemType Directory -Force -Path $generatedResults | Out-Null
    $hostLog = Join-Path $generatedResults 'generated-host-gate.log'
    Invoke-ProofCommand 'independent validator symbol self-test generated host' $python @((Resolve-KitInput 'source\independent_validate.py'),'--self-test-map-symbols') (Join-Path $generatedResults 'independent-validator-self-test.log')
    $hostMap = Join-Path $BuildRoot ("host/{0}.map" -f [IO.Path]::GetFileNameWithoutExtension($HostProject))
    $hostAliasMap = New-HostAliasMap (Join-Path $BuildRoot 'host') $hostMap $object 'proof' 'generated-host'
    $hostGateParams = @{
      WorkingDirectory=(Join-Path $BuildRoot 'host')
      Python=$python; PrepareScript=(Resolve-KitInput 'source\prepare_rust.py'); OriginalObject=$object; InputExe=$hostExe; MergedExe='ProofHost-merged.exe'
      Map=$hostAliasMap; DerivedPdata=$pdata; RdataCheck=(Resolve-KitInput 'source\check_distinct_rdata_refs.py'); MetadataCheck=(Resolve-KitInput 'source\independent_validate.py')
      Results=$generatedResults; Commands=$commands
    }
    Invoke-Win64HostGate @hostGateParams
    $hostExe = Join-Path $BuildRoot 'host\ProofHost-merged.exe'
    $imageParams = @{ Dumpbin=$dumpbin; Image=$hostExe; Results=$generatedResults; Commands=$commands }
    Invoke-Win64ImageReport @imageParams -AllowAdvapi32
  }
  if ($Arch -eq 'win32') {
    Invoke-ProofCommand 'Dump generated-host dependencies' $dumpbin @('/dependents',$hostExe) (Join-Path $results 'dump-dependencies.log')
  }
  $dependencyLog = if ($Arch -eq 'win64') { Join-Path $results 'generated-host\dump-dependencies.log' } else { Join-Path $results 'dump-dependencies.log' }
  Check-Dependencies -Log $dependencyLog -AllowAdvapi32
  $hostArguments = if ($Suite -eq 'full') { @('--full') } else { @() }
  Invoke-ProofCommand 'generated host run' $hostExe $hostArguments (Join-Path $results 'generated-host-run.log')
  $registration = if ($Arch -eq 'win64') { $registration64 } else { $registration32 }
  Test-Registration $object $registration 'normal'
  if ($ProofAcceptance) {
  if (-not (Select-String -LiteralPath (Join-Path $results 'generated-host-run.log') -SimpleMatch 'AC2 raw declarations passed' -Quiet)) { throw 'Generated host did not report AC2 assertions' }
  if ($Suite -eq 'full') {
    foreach ($marker in @(
      'AC4 managed wrappers passed',
      'AC5 managed Result and nil service passed',
      'AC6 callback containment and Drop passed',
      'AC8 Wire ownership and record keys passed',
      'AC9 same-bits Wire values passed')) {
      if (-not (Select-String -LiteralPath (Join-Path $results 'generated-host-run.log') -SimpleMatch $marker -Quiet)) { throw "Generated host did not report $marker" }
    }
    $countLine = Select-String -LiteralPath (Join-Path $results 'generated-host-run.log') -Pattern '^ALLOC counts allocs=([0-9]+) deallocs=([0-9]+)$' | Select-Object -Last 1
    if ($null -eq $countLine) { throw 'Generated host did not report allocator counts' }
    $countMatch = [regex]::Match($countLine.Line, '^ALLOC counts allocs=([0-9]+) deallocs=([0-9]+)$')
    if (-not $countMatch.Success -or [int64]$countMatch.Groups[1].Value -le 0 -or [int64]$countMatch.Groups[1].Value -ne [int64]$countMatch.Groups[2].Value) { throw 'Generated host allocator counts are not positive and balanced' }
  }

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
  if ($Arch -eq 'win64') {
    $mergedStale = Join-Path (Split-Path -Parent $staleExe) 'stale-merged.exe'
    Invoke-ProofCommand 'stale host merge' $python @((Resolve-KitInput 'source/prepare_rust.py'),'exe',$staleExe,$mergedStale,"$($stalePrepared.Pdata)")
    $staleExe = $mergedStale
  }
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
  if ($Arch -eq 'win64') {
    $mergedMatching = Join-Path (Split-Path -Parent $matchingExe) 'matching-merged.exe'
    Invoke-ProofCommand 'matching host merge' $python @((Resolve-KitInput 'source/prepare_rust.py'),'exe',$matchingExe,$mergedMatching,"$($stalePrepared.Pdata)")
    $matchingExe = $mergedMatching
  }
  Invoke-ProofCommand 'matching guard child' $matchingExe @('--guard-diagnostic') (Join-Path $results 'matching-guard.log')
  if (-not (Select-String -LiteralPath (Join-Path $results 'matching-guard.log') -SimpleMatch 'AC2 raw declarations passed' -Quiet)) { throw 'Matching guard child did not report AC2 assertions' }
  $null = Invoke-DelphiHost $unit64 $objectForLink 'no-allocator-host' -NoAllocator
  $null = Invoke-DelphiHost $unit64 $objectForLink 'allocator-control-host'
  Invoke-PanicGate -WorkingDirectory (Split-Path -Parent $hostExe) -Executable $hostExe -ExecutableLabel (Split-Path -Leaf $hostExe) -CommandLabel 'generated host panic' -LogPrefix 'generated-host-panic' -Results $results -Commands $commands -RequireNumericFrame:$($Arch -eq 'win32')
  }
  $abortPass = "PASS proof=$targetShort suite=$Suite delphi_allocator=1"
  if ($PanicUnwind) {
    $abortPass | Set-Content -Encoding ascii -LiteralPath (Join-Path $results 'abort-baseline-PASS.txt')
    Invoke-GeneratedPanicBoundaryLane
    "PASS proof=$targetShort suite=$Suite delphi_allocator=1 panic_unwind=1 generated_panic_boundary=1" | Set-Content -Encoding ascii -LiteralPath (Join-Path $results 'PASS.txt')
  } else {
    $abortPass | Set-Content -Encoding ascii -LiteralPath (Join-Path $results 'PASS.txt')
  }
} finally {
  $env:CARGO_HOME = $priorCargoHome
  $env:RUST_BACKTRACE = $priorBacktrace
  $env:RUSTC = $priorRustc
  $env:CARGO_PROFILE_RELEASE_LTO = $priorReleaseLto
  $env:CARGO_PROFILE_RELEASE_OPT_LEVEL = $priorReleaseOpt
  $env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS = $priorReleaseUnits
  $env:CARGO_PROFILE_RELEASE_PANIC = $priorReleasePanic
}
