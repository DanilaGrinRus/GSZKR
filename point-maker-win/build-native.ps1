# SPDX-License-Identifier: Apache-2.0
# Run in the Visual Studio 2022 x64 native tools PowerShell environment.
param(
  [Parameter(Mandatory=$true)][string]$PointCheck,
  [Parameter(Mandatory=$true)][string]$BuildDir,
  [Parameter(Mandatory=$true)][string]$CrtDir,
  [Parameter(Mandatory=$true)][string]$NodeData,
  [string]$Target=(Join-Path $PSScriptRoot "build\cargo")
)
throw 'GSZKR 0.4.9 is a local proof rebuild. Release packaging is locked until fresh 3.2.0 Mainnet receipts, prefixes, demo assets and Point Check are pinned.'
$ErrorActionPreference="Stop"
$BuildDir=[IO.Path]::GetFullPath($BuildDir)
$Target=[IO.Path]::GetFullPath($Target)
$PointCheck=[IO.Path]::GetFullPath($PointCheck)
$NodeData=[IO.Path]::GetFullPath($NodeData)
$CrtDir=[IO.Path]::GetFullPath($CrtDir)
$runtime=Join-Path $BuildDir 'runtime'
$data=Join-Path $BuildDir 'data'
New-Item -ItemType Directory -Force -Path $runtime,$data | Out-Null
foreach ($guide in 'VERIFY.html','START.txt','GUIDE-0.4.8.md','TEST-0.4.8-RU.md','NODE-INPUTS-0.4.8.md','ESTIMATES-0.4.4.md','TEST-0.4.4-RU.md','estimate_044.py') {
  Copy-Item -LiteralPath (Join-Path $PSScriptRoot $guide) -Destination $BuildDir
}
foreach ($file in 'msvcp140.dll','vcruntime140.dll','vcruntime140_1.dll'){
  Copy-Item -LiteralPath (Join-Path $CrtDir $file) -Destination $runtime
}
foreach ($file in 'kernel_batch.elf','kernel_join.elf'){
  Copy-Item -LiteralPath (Join-Path $PSScriptRoot "..\generators\programs\$file") -Destination $data
}
foreach ($file in 'early.headers','early.kernels','base62.gspoint','base62.gskpoint','batch.elf','join.elf','GrinSight-Mainnet-4134220.gsz'){
  Copy-Item -LiteralPath (Join-Path $PSScriptRoot "assets\$file") -Destination $data
}
Copy-Item -LiteralPath $PointCheck -Destination (Join-Path $runtime 'check.exe')
$savedFlags=$env:CARGO_ENCODED_RUSTFLAGS
Push-Location -LiteralPath $PSScriptRoot
try {
  if ($env:USERPROFILE -and !$env:RUSTFLAGS -and !$savedFlags) {
    $env:CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$env:USERPROFILE=/build"
  }
  $env:LIBCLANG_PATH=Split-Path (Get-Command clang.exe).Source
  $env:CARGO_BUILD_JOBS='5'
  $env:NVCC_APPEND_FLAGS='-arch=sm_89'
  $env:CARGO_TARGET_DIR=Join-Path $Target 'verify'
  cargo build --manifest-path ..\M4-verifier\Source\chain\history-verify\Cargo.toml --release --locked
  if ($LASTEXITCODE) {throw 'M4 build failed'}
  Copy-Item -LiteralPath (Join-Path $env:CARGO_TARGET_DIR 'release\grin-history-verify.exe') -Destination (Join-Path $runtime 'verify.exe')
  cargo build --manifest-path ..\M5-kernel-proof\Source\verify\Cargo.toml --release --locked
  if ($LASTEXITCODE) {throw 'M5 build failed'}
  Copy-Item -LiteralPath (Join-Path $env:CARGO_TARGET_DIR 'release\grin-kernel-verify.exe') -Destination (Join-Path $runtime 'verify-kernels.exe')
  cargo build --manifest-path ..\M6-rangeproof-proof\Source\verify\Cargo.toml --release --locked
  if ($LASTEXITCODE) {throw 'M6 build failed'}
  Copy-Item -LiteralPath (Join-Path $env:CARGO_TARGET_DIR 'release\grin-rangeproof-verify.exe') -Destination (Join-Path $runtime 'verify-ranges.exe')
  $env:CARGO_TARGET_DIR=Join-Path $Target 'cpu'
  $env:CXX='clang-cl'
  $env:CXXFLAGS='/EHsc /bigobj /std:c++17 /DNOMINMAX'
  cargo build --release --locked
  if ($LASTEXITCODE) {throw 'CPU build failed'}
  Copy-Item -LiteralPath (Join-Path $env:CARGO_TARGET_DIR 'release\point-worker.exe') -Destination (Join-Path $runtime 'cpu.exe')
  $env:CARGO_TARGET_DIR=Join-Path $Target 'gpu'
  $env:CXX='cl.exe'
  $env:CXXFLAGS=$null
  $env:CL='/EHsc /bigobj /DNOMINMAX'
  cargo rustc --release --features cuda --locked -- -C link-arg=/NODEFAULTLIB:LIBCMT
  if ($LASTEXITCODE) {throw 'CUDA build failed'}
  Copy-Item -LiteralPath (Join-Path $env:CARGO_TARGET_DIR 'release\point-worker.exe') -Destination (Join-Path $runtime 'cuda.exe')
  python -B node-data.py $BuildDir $NodeData
  if ($LASTEXITCODE) { throw "node data" }
  & .\build.ps1 -BuildDir $BuildDir
} finally {
  $env:CARGO_ENCODED_RUSTFLAGS=$savedFlags
  Pop-Location
}
