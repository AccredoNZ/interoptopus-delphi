[CmdletBinding()]
param([string]$BuildRoot = (Join-Path $PSScriptRoot '../build-macro-regressions'))
$ErrorActionPreference = 'Stop'
$repo = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
New-Item -ItemType Directory -Force $BuildRoot | Out-Null
$fixture = Join-Path $repo 'tests/fixtures/upstream-safety-docs/Cargo.toml'
$target = Join-Path $repo 'target'
function Check-Case {
  param([string]$Name,[string[]]$Arguments,[string]$ExpectedFailure)
  $log = Join-Path $BuildRoot "$Name.log"
  & cargo +1.97.0 --config ('build.target-dir="' + $target.Replace('\','/') + '"') @Arguments *> $log
  $code = $LASTEXITCODE
  if ($ExpectedFailure) {
    if ($code -eq 0 -or -not (Select-String -LiteralPath $log -SimpleMatch $ExpectedFailure -Quiet)) { throw "Expected upstream failure missing: $Name" }
  } elseif ($code -ne 0) { throw "Regression failed: $Name" }
}
Check-Case 'published-no-attribute' @('clippy','--manifest-path',$fixture,'--lib','--locked','--','-D','clippy::missing_safety_doc')
Check-Case 'published-safety' @('clippy','--manifest-path',$fixture,'--lib','--features','ffi','--locked','--','-D','clippy::missing_safety_doc') "unsafe function's docs are missing"
Check-Case 'published-hygiene' @('check','--manifest-path',$fixture,'--features','macro-generated','--locked') 'cannot find value `inventory`'
Check-Case 'fixed-clippy' @('clippy','--manifest-path',(Join-Path $repo 'Cargo.toml'),'-p','interoptopus_delphi_macros','--test','upstream_regressions','--locked','--','-D','warnings')
Check-Case 'fixed-tests' @('test','--manifest-path',(Join-Path $repo 'Cargo.toml'),'-p','interoptopus_delphi_macros','--test','upstream_regressions','--locked')
'PASS: published 0.16.6 reproduces both failures; Delphi fixes pass.' | Set-Content (Join-Path $BuildRoot 'PASS.txt')
Get-Content (Join-Path $BuildRoot 'PASS.txt')
