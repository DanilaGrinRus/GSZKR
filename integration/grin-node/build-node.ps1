<#
Build a Grin node that starts from a ZK history point (Windows).

  .\build-node.ps1 -Variant <1|2|3> [-Work DIR]

  1  headers only                      (patch 0001)
  2  headers + kernel receipt          (patches 0001 0002)
  3  final: proven kernels not fetched (patches 0001 0002 0003)

The work dir (default %USERPROFILE%\gszkr-node) gets the Grin sources and the
build; the binary ends up in <work dir>\bin\grin-variant-<N>.exe.

If scripts are blocked:  powershell -ExecutionPolicy Bypass -File .\build-node.ps1 -Variant 1
#>
param(
    [Parameter(Mandatory = $true)][ValidateSet('1', '2', '3')][string]$Variant,
    [string]$Work = (Join-Path $env:USERPROFILE 'gszkr-node')
)
$ErrorActionPreference = 'Stop'
$Here = Split-Path -Parent $MyInvocation.MyCommand.Path
$Pkg = (Resolve-Path (Join-Path $Here '..\..')).Path
$Base = 'b8904f956b9f93711180f1a1ba10a3003382cb72'
$Patches = @('0001-history-point-headers.patch', '0002-history-point-kernel-receipt.patch', '0003-history-point-skip-proven-kernels.patch')

function Run {
    # Run a program and stop on a non-zero exit code.
    $exe = $args[0]
    $rest = @()
    if ($args.Count -gt 1) { $rest = $args[1..($args.Count - 1)] }
    & $exe @rest
    if ($LASTEXITCODE -ne 0) { throw "$exe $($rest -join ' ') failed with exit code $LASTEXITCODE" }
}

# --- what has to be installed
$cargoBin = Join-Path $env:USERPROFILE '.cargo\bin'
if (Test-Path $cargoBin) { $env:PATH = "$cargoBin;$env:PATH" }
$missing = @()
foreach ($tool in 'git', 'cargo') {
    if (-not (Get-Command $tool -ErrorAction SilentlyContinue)) { $missing += $tool }
}
if (-not $env:LIBCLANG_PATH) {
    $llvm = Join-Path $env:ProgramFiles 'LLVM\bin'
    if (Test-Path (Join-Path $llvm 'libclang.dll')) { $env:LIBCLANG_PATH = $llvm } else { $missing += 'LLVM (libclang)' }
}
if ($missing.Count -gt 0) {
    Write-Host "Not found: $($missing -join ', ')"
    Write-Host 'Install (once), then open a new PowerShell window:'
    Write-Host '  winget install Git.Git'
    Write-Host '  winget install Rustlang.Rustup          # then: rustup default stable-x86_64-pc-windows-msvc'
    Write-Host '  winget install LLVM.LLVM'
    Write-Host '  winget install Microsoft.VisualStudio.2022.BuildTools   # tick "Desktop development with C++"'
    exit 1
}
$verifiers = @(
    (Join-Path $Pkg 'M4-verifier\Source\chain\history-verify'),
    (Join-Path $Pkg 'M5-kernel-proof\Source\verify')
)
foreach ($dir in $verifiers) {
    if (-not (Test-Path (Join-Path $dir 'Cargo.toml'))) {
        Write-Host "Not found: $dir (run this script from a full copy of the repository)"
        exit 1
    }
}

# --- Grin sources at the base commit
New-Item -ItemType Directory -Force -Path (Join-Path $Work 'bin') | Out-Null
$Grin = Join-Path $Work 'grin'
if (-not (Test-Path (Join-Path $Grin '.git'))) {
    # The patch files have Unix line ends, so the sources must keep theirs.
    Run git clone -c core.autocrlf=false https://github.com/mimblewimble/grin $Grin
}
Run git -C $Grin config core.autocrlf false
& git -C $Grin cat-file -e "$Base^{commit}" 2>$null
if ($LASTEXITCODE -ne 0) { Run git -C $Grin fetch origin staging }
$Src = Join-Path $Work "grin-variant-$Variant"
if (-not (Test-Path (Join-Path $Src '.git'))) {
    Run git -C $Grin worktree prune
    Run git -C $Grin worktree add --detach $Src $Base
}
Set-Location $Src
Run git checkout -q -f $Base
Run git clean -qfd
Run git submodule update --init --recursive

# --- patches
for ($n = 1; $n -le [int]$Variant; $n++) {
    $patch = Join-Path $Here $Patches[$n - 1]
    Run git apply --check $patch
    Run git apply $patch
    Write-Host "applied: $($Patches[$n - 1])"
}

# --- the verifiers come from this copy of the repository, not from the network
$toml = Join-Path $Src 'chain\Cargo.toml'
$text = [IO.File]::ReadAllText($toml)
$repo = 'git = "https://github.com/DanilaGrinRus/GSZKR"'
$text = $text.Replace("grin-history-verify = { $repo", ('grin-history-verify = { path = "' + $verifiers[0].Replace('\', '/') + '"'))
$text = $text.Replace("grin-kernel-verify = { $repo", ('grin-kernel-verify = { path = "' + $verifiers[1].Replace('\', '/') + '"'))
if ($text.Contains('DanilaGrinRus/GSZKR')) { throw 'chain\Cargo.toml still points at the network repository' }
[IO.File]::WriteAllText($toml, $text)

# Separate variants. Their path dependencies have the same package versions but incompatible APIs.
$env:CARGO_TARGET_DIR = Join-Path $Work "target-variant-$Variant"
Run cargo build --release --features history-point
$bin = Join-Path $Work "bin\grin-variant-$Variant.exe"
Copy-Item (Join-Path $env:CARGO_TARGET_DIR 'release\grin.exe') $bin -Force
Write-Host ''
Write-Host "Built: $bin"
Write-Host "Run:   $Here\run-node.ps1 -Variant $Variant"
