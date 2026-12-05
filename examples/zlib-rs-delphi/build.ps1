[CmdletBinding()]
param(
  [Parameter(Mandatory)][ValidateSet('win32','win64')][string]$Arch,
  [string]$KitRoot = (Join-Path $PSScriptRoot '..\..\..\rust4delphi'),
  [string]$Studio = 'C:\Program Files (x86)\Embarcadero\Studio\37.0',
  [string]$MsvcTools = 'C:\Program Files (x86)\Microsoft Visual Studio\2019\BuildTools\VC\Tools\MSVC\14.29.30133',
  [ValidateSet('Python','Rust')][string]$Tool = 'Rust',
  [string]$Python = 'C:\Python314\python.exe',
  [switch]$DebugSymbols
)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
$repo = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..\..'))
$kit = (Resolve-Path -LiteralPath $KitRoot).Path
$build = Join-Path $repo "build-zlib-rs-delphi\$Arch"
$targetRoot = Join-Path $repo 'target\delphi-zlib-example'
$target = if ($Arch -eq 'win64') { 'x86_64-pc-windows-msvc' } else { 'i686-pc-windows-msvc' }
$volume = Get-PSDrive -Name ([IO.Path]::GetPathRoot($repo).TrimEnd('\',':'))
$reserve = [Math]::Max(50GB,($volume.Free + $volume.Used)/10)
if ($volume.Free - 3GB -lt $reserve) { throw "Insufficient build space: free=$($volume.Free) reserve=$reserve estimate=$([long]3GB)" }
$results = Join-Path $build 'results'
$commands = Join-Path $results 'generator-commands.log'
New-Item -ItemType Directory -Force -Path $results | Out-Null
Set-Content -LiteralPath $commands -Value ''
Import-Module (Join-Path $kit 'src\DelphiRustKit.psm1') -Force -DisableNameChecking
$variables = @('RUSTC_BOOTSTRAP','RUST4DELPHI_ROOT','RUSTFLAGS','CARGO_PROFILE_RELEASE_LTO','CARGO_PROFILE_RELEASE_OPT_LEVEL','CARGO_PROFILE_RELEASE_CODEGEN_UNITS','CARGO_PROFILE_RELEASE_PANIC')
$saved = @{}
foreach ($name in $variables) { $saved[$name] = [Environment]::GetEnvironmentVariable($name) }
try {
  $env:RUSTFLAGS = '-C target-feature=+crt-static'
  $env:CARGO_PROFILE_RELEASE_LTO = 'fat'
  $env:CARGO_PROFILE_RELEASE_OPT_LEVEL = '2'
  $env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS = '1'
  $env:CARGO_PROFILE_RELEASE_PANIC = 'abort'
  $guard = Join-Path $build 'x86-api-guard.txt'
  foreach ($generatorTarget in @('i686-pc-windows-msvc') + $(if ($Arch -eq 'win64') { @($target) } else { @() })) {
    Invoke-Zero -Name "Generate $generatorTarget bindings" -Exe 'cargo' -Arguments @(
      '+1.97.0','run','--release','--locked','--manifest-path',(Join-Path $PSScriptRoot 'Cargo.toml'),
      '--target',$generatorTarget,'--target-dir',$targetRoot,'--bin','generate','--',$build,$guard
    ) -Commands $commands -Results $results
  }
} finally {
  foreach ($name in $variables) {
    if ($null -eq $saved[$name]) { Remove-Item -LiteralPath "Env:$name" -ErrorAction SilentlyContinue }
    else { [Environment]::SetEnvironmentVariable($name,$saved[$name]) }
  }
}
try {
  & (Join-Path $kit 'build.ps1') -Arch $Arch -Tool $Tool -Studio $Studio -MsvcTools $MsvcTools -Python $Python `
    -CrateManifest (Join-Path $PSScriptRoot 'Cargo.toml') -DelphiProject (Join-Path $PSScriptRoot 'delphi\ZlibDemo.dpr') `
    -EntrySymbol zlib_compress -BuildRoot $build -DelphiAllocator -DebugSymbols:$DebugSymbols -Run
} finally {
  foreach ($name in $variables) {
    if ($null -eq $saved[$name]) { Remove-Item -LiteralPath "Env:$name" -ErrorAction SilentlyContinue }
    else { [Environment]::SetEnvironmentVariable($name,$saved[$name]) }
  }
}
