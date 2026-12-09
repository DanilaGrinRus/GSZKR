<#
Create a wallet and the settings of its node (Windows).

  .\init-wallet.ps1 [-Dir DIR] [-State full|light|minimal|gszk] [-Embedded] [-Recover]

  -Dir       wallet folder                        (default %USERPROFILE%\gszkr-wallet)
  -State     how much of the state the node downloads   (default full; see README.md)
  -Embedded  run the node inside the wallet process, no HTTP
             (default: the node is its own program, DIR\node, started by run-node.ps1)
  -Recover   restore from a recovery phrase instead of making a new one

Asks for a new password and prints the recovery phrase: write it down.
#>
param(
    [string]$Dir = (Join-Path $env:USERPROFILE 'gszkr-wallet'),
    [ValidateSet('full', 'light', 'minimal', 'gszk')][string]$State = 'full',
    [switch]$Embedded,
    [switch]$Recover
)
$ErrorActionPreference = 'Stop'
$Here = Split-Path -Parent $MyInvocation.MyCommand.Path
$Bin = Join-Path $Here 'shim\target\release\gszkr-wallet.exe'
if (-not (Test-Path $Bin)) { Write-Host "Not built yet. Run: $Here\build.ps1"; exit 1 }
$Config = Join-Path $Dir 'grin-wallet.toml'
if (Test-Path $Config) { Write-Host "There is a wallet in $Dir already."; exit 1 }
New-Item -ItemType Directory -Force -Path $Dir | Out-Null
# For unattended runs the password can be given in $env:GSZKR_PASSWORD.
$Pass = @(); if ($env:GSZKR_PASSWORD) { $Pass = @('-p', $env:GSZKR_PASSWORD) }
if ($Recover) { & $Bin @Pass --top_level_dir $Dir init -r } else { & $Bin @Pass --top_level_dir $Dir init }
if ($LASTEXITCODE -ne 0 -or -not (Test-Path $Config)) { Write-Host "init did not leave $Config"; exit 1 }
$utf8 = New-Object System.Text.UTF8Encoding($false)
Write-Host ''
Write-Host "Wallet: $Dir"
if ($Embedded) {
    [IO.File]::WriteAllText((Join-Path $Dir 'gszkr.toml'), "embedded_node = true`nstate = `"$State`"`n", $utf8)
    Write-Host "The node runs inside the wallet and keeps its data in $Dir\embedded_node."
    Write-Host 'Every command starts it and waits until it is synced:'
    Write-Host "  $Bin --top_level_dir $Dir info"
} else {
    $Node = Join-Path $Dir 'node'
    New-Item -ItemType Directory -Force -Path $Node | Out-Null
    [IO.File]::WriteAllText((Join-Path $Node 'gszkr.toml'), "state = `"$State`"`n", $utf8)
    Write-Host "The node is a separate program with its data in $Node. Start it and leave it running:"
    Write-Host "  $Here\run-node.ps1 -Dir $Dir"
    Write-Host 'then, in another PowerShell window:'
    Write-Host "  $Bin --top_level_dir $Dir info"
}
