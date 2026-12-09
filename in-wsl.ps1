<#
Run one of the repository's Linux scripts from Windows, inside WSL.

  .\in-wsl.ps1 <script relative to the repository> [arguments]

  .\in-wsl.ps1 M5-kernel-proof/demo.sh
  .\in-wsl.ps1 M3-prover/tools/extend.sh
  .\in-wsl.ps1 integration/grin-node/build-node.sh 1

The provers (RISC Zero) run on Linux only, so on Windows the point generators
go through WSL 2. Once, in an administrator PowerShell:  wsl --install
For proving on an NVIDIA card WSL also needs the CUDA toolkit; see
M3-prover/from-scratch/README.md.
#>
param(
    [Parameter(Mandatory = $true, Position = 0)][string]$Script,
    [Parameter(ValueFromRemainingArguments = $true)][string[]]$Rest
)
$ErrorActionPreference = 'Stop'
if (-not (Get-Command wsl -ErrorAction SilentlyContinue)) {
    Write-Host 'WSL is not installed. In an administrator PowerShell:  wsl --install'
    exit 1
}
$Here = Split-Path -Parent $MyInvocation.MyCommand.Path
$full = Join-Path $Here $Script
if (-not (Test-Path $full)) { Write-Host "No such script: $full"; exit 1 }
$root = (& wsl wslpath -a ($Here.Replace('\', '/'))).Trim()
if ($LASTEXITCODE -ne 0 -or -not $root) { Write-Host 'WSL has no Linux distribution yet:  wsl --install -d Ubuntu'; exit 1 }
$inside = $root + '/' + $Script.Replace('\', '/')
& wsl bash $inside @Rest
exit $LASTEXITCODE
