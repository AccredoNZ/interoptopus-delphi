[CmdletBinding()]
param(
  [Parameter(Mandatory)][ValidateSet('win32','win64')][string]$Arch,
  [string]$Rust4Delphi = 'rust4delphi',
  [string]$Studio = 'C:\Program Files (x86)\Embarcadero\Studio\37.0',
  [string]$MsvcTools = 'C:\Program Files (x86)\Microsoft Visual Studio\2019\BuildTools\VC\Tools\MSVC\14.29.30133',
  [switch]$DebugSymbols
)
. (Join-Path $PSScriptRoot '../../build-common.ps1')
$repo = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '../..'))
$tool = Get-Rust4Delphi $Rust4Delphi
$build = Join-Path $repo "build-zlib-rs-delphi/$Arch"
$results = Join-Path $build 'results'
New-Item -ItemType Directory -Force -Path $results | Out-Null
$guard = Join-Path $build 'x86-api-guard.txt'
$targets = @('i686-pc-windows-msvc')
if ($Arch -eq 'win64') { $targets += 'x86_64-pc-windows-msvc' }
foreach ($target in $targets) {
  Invoke-Checked "Generate $target bindings" 'cargo' @(
    '+1.97.0','run','--locked','--manifest-path',"$PSScriptRoot/Cargo.toml",
    '--target',$target,'--bin','generate','--',$build,$guard
  ) (Join-Path $results "generate-$target.log")
}
Test-DelphiLineEndings (Join-Path $build 'ZlibRs.pas')
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'delphi/ZlibDemo.dpr') -Destination $build
$arguments = @('build',$PSScriptRoot,'--arch',$Arch,'--build-root',$build,
  '--delphi-project',(Join-Path $build 'ZlibDemo.dpr'),
  '--studio',$Studio,'--msvc-tools',$MsvcTools,'--run')
if ($DebugSymbols) { $arguments += '--debug-symbols' }
Invoke-Checked 'Build and run zlib-rs' $tool $arguments (Join-Path $results 'build.log')
Get-Content -LiteralPath (Join-Path $results 'build.log')
