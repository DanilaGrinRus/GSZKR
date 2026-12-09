<#
Run the node of a wallet made by init-wallet.ps1 (without -Embedded).

  .\run-node.ps1 [-Dir DIR] [-Ui]  DIR: the wallet folder (default %USERPROFILE%\gszkr-wallet)
                                   -Ui: also serve the test page (its address is printed)

Asks for the wallet password: the node's anchor record is signed with a key
from the wallet seed. The node listens for the wallet on 127.0.0.1:3413.
Ctrl+C stops it.
#>
param([string]$Dir = (Join-Path $env:USERPROFILE 'gszkr-wallet'), [switch]$Ui)
$ErrorActionPreference = 'Stop'
$Here = Split-Path -Parent $MyInvocation.MyCommand.Path
$Bin = Join-Path $Here 'shim\target\release\gszkr-node.exe'
if (-not (Test-Path $Bin)) { Write-Host "Not built yet. Run: $Here\build.ps1"; exit 1 }
if (-not (Test-Path (Join-Path $Dir 'grin-wallet.toml'))) { Write-Host "No wallet in $Dir. Run: $Here\init-wallet.ps1 -Dir $Dir"; exit 1 }
$Own = Join-Path $Dir 'gszkr.toml'
if ((Test-Path $Own) -and (Select-String -Path $Own -Pattern '^embedded_node\s*=\s*true' -Quiet)) {
    Write-Host "This wallet runs the node inside itself ($Own): there is no separate node to start."; exit 1
}
$Node = Join-Path $Dir 'node'
New-Item -ItemType Directory -Force -Path $Node | Out-Null
# For unattended runs the password can be given in $env:GSZKR_PASSWORD.
$Pass = @(); if ($env:GSZKR_PASSWORD) { $Pass = @('--pass', $env:GSZKR_PASSWORD) }
$Page = @(); if ($Ui) { $Page = @('--ui') }
& $Bin --dir $Node --wallet-dir $Dir @Pass @Page
exit $LASTEXITCODE
