<#
Build the two programs of the wallet base (Windows).
  .\build.ps1
Gives shim\target\release\gszkr-wallet.exe and shim\target\release\gszkr-node.exe.
The points in points\ are built into both programs.
If scripts are blocked:  powershell -ExecutionPolicy Bypass -File .\build.ps1
#>
$ErrorActionPreference = 'Stop'
$Here = Split-Path -Parent $MyInvocation.MyCommand.Path
$cargoBin = Join-Path $env:USERPROFILE '.cargo\bin'
if (Test-Path $cargoBin) { $env:PATH = "$cargoBin;$env:PATH" }
$missing = @()
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) { $missing += 'cargo' }
if (-not (Get-Command cmake -ErrorAction SilentlyContinue)) { $missing += 'cmake' }
if (-not $env:LIBCLANG_PATH) {
    # libclang.dll: LLVM's own installer, the clang in PATH, or the one of Visual Studio
    $places = @((Join-Path $env:ProgramFiles 'LLVM\bin'))
    $clang = Get-Command clang -ErrorAction SilentlyContinue
    if ($clang) { $places += (Split-Path -Parent $clang.Source) }
    $places += Get-ChildItem "${env:ProgramFiles(x86)}\Microsoft Visual Studio\*\*\VC\Tools\Llvm\x64\bin" -Directory -ErrorAction SilentlyContinue | ForEach-Object { $_.FullName }
    $found = $places | Where-Object { Test-Path (Join-Path $_ 'libclang.dll') } | Select-Object -First 1
    if ($found) { $env:LIBCLANG_PATH = $found } else { $missing += 'LLVM (libclang)' }
}
if ($missing.Count -gt 0) {
    Write-Host "Not found: $($missing -join ', ')"
    Write-Host 'Install (once), then open a new PowerShell window:'
    Write-Host '  winget install Rustlang.Rustup          # then: rustup default stable-x86_64-pc-windows-msvc'
    Write-Host '  winget install LLVM.LLVM'
    Write-Host '  winget install Kitware.CMake'
    Write-Host '  winget install Microsoft.VisualStudio.2022.BuildTools   # tick "Desktop development with C++"'
    exit 1
}
if (-not (Test-Path (Join-Path $Here 'points\history.gsz'))) { Write-Host "No history point at $Here\points\history.gsz"; exit 1 }
Push-Location (Join-Path $Here 'shim')
try { & cargo build --release; $code = $LASTEXITCODE } finally { Pop-Location }
if ($code -ne 0) { exit $code }
Write-Host ''
Write-Host "Built: $Here\shim\target\release\gszkr-wallet.exe"
Write-Host "       $Here\shim\target\release\gszkr-node.exe"
Write-Host 'Next:  .\init-wallet.ps1'
