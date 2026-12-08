$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false

function Invoke-Checked {
  param([string]$Name, [string]$Exe, [string[]]$Arguments, [string]$Log)
  & $Exe @Arguments *> $Log
  if ($LASTEXITCODE -ne 0) { throw "$Name failed with exit $LASTEXITCODE. Log: $Log" }
}

function Get-Rust4Delphi {
  param([string]$Executable = 'rust4delphi')
  $tool = (Get-Command $Executable -ErrorAction Stop).Source
  $version = & $tool --version
  if ($LASTEXITCODE -ne 0 -or $version -notmatch '^rust4delphi (\d+\.\d+\.\d+)') {
    throw "Cannot identify rust4delphi: $tool"
  }
  if ([version]$Matches[1] -lt [version]'0.1.1') { throw 'rust4delphi 0.1.1 or later is required' }
  return $tool
}

function Test-DelphiLineEndings {
  param([string]$Path)
  $text = [IO.File]::ReadAllText($Path)
  if ($text -notmatch "`r`n" -or $text -match "(?<!`r)`n|`r(?!`n)") {
    throw "Generated Pascal output has invalid line endings: $Path"
  }
}
