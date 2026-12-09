<#
Run a node built by build-node.ps1 on Mainnet, starting from a history point.

  .\run-node.ps1 -Variant <1|2|3> [-Point FILE] [-KernelPoint FILE]
                 [-Work DIR] [-Data DIR] [-Tui]

  -Point        history point file; default: the Mainnet point shipped in this
                repository (M3-prover\demo)
  -KernelPoint  kernel receipt for the endpoint of that point; needed for the
                kernel features of variants 2 and 3
  -Work         work dir given to build-node.ps1 (default %USERPROFILE%\gszkr-node)
  -Data         node data dir (default <work>\data-variant-<N>)
  -Tui          keep Grin's text UI (default: plain log in the window)

The data dir is separate from any Grin node you already run, but the ports are
the standard ones (3413-3415): stop the other node first.
Stop with Ctrl+C. Run again with the same arguments to continue.
#>
param(
    [Parameter(Mandatory = $true)][ValidateSet('1', '2', '3')][string]$Variant,
    [string]$Point,
    [string]$KernelPoint,
    [string]$Work = (Join-Path $env:USERPROFILE 'gszkr-node'),
    [string]$Data,
    [switch]$Tui
)
$ErrorActionPreference = 'Stop'
$Here = Split-Path -Parent $MyInvocation.MyCommand.Path
$Pkg = (Resolve-Path (Join-Path $Here '..\..')).Path
if (-not $Point) { $Point = Join-Path $Pkg 'M3-prover\demo\GrinSight-Mainnet-4134220.gsz' }
$Bin = Join-Path $Work "bin\grin-variant-$Variant.exe"
if (-not (Test-Path $Bin)) {
    Write-Host "Not built yet: $Bin"
    Write-Host "Run: $Here\build-node.ps1 -Variant $Variant"
    exit 1
}
if (-not (Test-Path $Point)) { Write-Host "No such point file: $Point"; exit 1 }
$Point = (Resolve-Path $Point).Path
if ($KernelPoint) {
    if ($Variant -eq '1') { Write-Host 'Variant 1 does not take a kernel point'; exit 2 }
    if (-not (Test-Path $KernelPoint)) { Write-Host "No such kernel point file: $KernelPoint"; exit 1 }
    $KernelPoint = (Resolve-Path $KernelPoint).Path
} elseif ($Variant -ne '1') {
    Write-Host "No -KernelPoint given: variant $Variant will run as variant 1 does."
    Write-Host '(A kernel receipt for the whole Mainnet history has not been made yet;'
    Write-Host ' the demo receipt in M5-kernel-proof\demo is not about Mainnet and is refused.)'
}
if (-not $Data) { $Data = Join-Path $Work "data-variant-$Variant" }
New-Item -ItemType Directory -Force -Path $Data | Out-Null
Set-Location $Data

# --- configuration: made once, the point lines are rewritten on every run
$config = Join-Path $Data 'grin-server.toml'
if (-not (Test-Path $config)) {
    & $Bin server config | Out-Null
    if ($LASTEXITCODE -ne 0 -or -not (Test-Path $config)) { throw 'grin server config failed' }
}
$add = @('history_point = "' + $Point.Replace('\', '/') + '"')
if ($KernelPoint) {
    $add += 'kernel_point = "' + $KernelPoint.Replace('\', '/') + '"'
    if ($Variant -eq '3') { $add += 'skip_proven_kernels = true' }
}
$out = New-Object System.Collections.Generic.List[string]
$written = $false
foreach ($line in [IO.File]::ReadAllLines($config)) {
    if ($line -match '^(history_point|kernel_point|skip_proven_kernels) = ') { continue }
    if ($line -match '^run_tui = ') { $line = 'run_tui = ' + $Tui.IsPresent.ToString().ToLower() }
    $out.Add($line)
    if ($line -eq '[server]') { $out.AddRange([string[]]$add); $written = $true }
}
if (-not $written) { throw 'could not write the point into grin-server.toml' }
[IO.File]::WriteAllLines($config, $out)

Write-Host "node:  $Bin"
Write-Host "data:  $Data   (log: $Data\grin-server.log)"
Write-Host "point: $Point"
if ($KernelPoint) { Write-Host "kernel point: $KernelPoint" }
Write-Host ''
& $Bin server run
exit $LASTEXITCODE
