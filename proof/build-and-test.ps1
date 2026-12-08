[CmdletBinding()]
param(
  [Parameter(Mandatory)][ValidateSet('win32','win64')][string]$Arch,
  [ValidateSet('declarations','full')][string]$Suite = 'declarations',
  [switch]$DelphiAllocator,
  [switch]$PanicUnwind,
  [string]$Rustc,
  [string]$Rust4Delphi,
  [string]$Python = 'python',
  [string]$KitRoot = (Join-Path $PSScriptRoot '..\..\rust4delphi'),
  [Parameter(Mandatory)][string]$BuildRoot
)
$ErrorActionPreference = 'Stop'
& (Join-Path $PSScriptRoot '../build.ps1') -Arch $Arch -Suite $Suite -DelphiAllocator:$DelphiAllocator -BuildRoot $BuildRoot -KitRoot $KitRoot -Rustc $Rustc -PanicUnwind:$PanicUnwind -Rust4Delphi $Rust4Delphi -Python $Python -ProofAcceptance
