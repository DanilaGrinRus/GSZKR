# SPDX-License-Identifier: Apache-2.0
param(
    [Parameter(Mandatory=$true)][string]$BuildDir,
    [switch]$QA
)
throw 'GSZKR 0.4.9 is a local proof rebuild. Release packaging is locked until fresh 3.2.0 Mainnet receipts, prefixes, demo assets and Point Check are pinned.'
$ErrorActionPreference='Stop'
$bin=[IO.Path]::GetFullPath($BuildDir)
$fx=Join-Path $env:windir 'Microsoft.NET\Framework64\v4.0.30319'
$generated=Join-Path $PSScriptRoot 'build'
New-Item -ItemType Directory -Path $generated -Force | Out-Null
$hashes=@('internal static class Pins { public static readonly System.Collections.Generic.Dictionary<string,string> Sha = new System.Collections.Generic.Dictionary<string,string> {')
$node = @("data/node/bounded_batch.elf","data/node/cut_header.elf","data/node/bounded51.elf","data/node/cut_kernel.elf","data/node/base.gsz","data/node/base.gskpoint","data/node/base.gsk51","data/node/base.gsrpoint","data/node/history51.elf","data/node/join51.elf","data/node/kernel_batch.elf","data/node/kernel_join.elf","data/node/rangeproof_leaf.elf","data/node/rangeproof_join.elf","data/node/transition.elf","data/node/prefixes.bin","data/node/rangeproofs.dump")
foreach($file in $node + @("runtime/msvcp140.dll","runtime/vcruntime140.dll","runtime/vcruntime140_1.dll","runtime/cpu.exe","runtime/cuda.exe","runtime/check.exe","runtime/verify.exe","data/batch.elf","data/join.elf","data/early.headers","data/early.kernels","data/base62.gspoint","data/base62.gskpoint","data/kernel_batch.elf","data/kernel_join.elf","data/GrinSight-Mainnet-4134220.gsz")) {
    $path=Join-Path $bin $file
    if($QA -and $file -eq 'runtime/cuda.exe' -and !(Test-Path -LiteralPath $path)) {continue}
    $hash=(Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash
    if ($file -eq 'runtime/check.exe' -and $hash -ne 'f5dc7bc84a302349940304d616f758a9df631d5bc64c37e6cc5a3bc2980b0a8d') {throw 'Point Check mismatch'}
    $hashes+='{"'+$file+'","'+$hash+'"},'
}
$hashes+='}; }'
$pins=Join-Path $generated 'Pins.cs'
Set-Content -LiteralPath $pins -Value $hashes -Encoding ascii
Add-Type -AssemblyName System.Drawing
$ico = Join-Path $generated 'gszkr.ico'
$bitmap = [Drawing.Bitmap]::new(64,64)
$graphics = [Drawing.Graphics]::FromImage($bitmap)
$graphics.SmoothingMode = [Drawing.Drawing2D.SmoothingMode]::AntiAlias
$graphics.FillEllipse([Drawing.SolidBrush]::new([Drawing.Color]::FromArgb(16,20,23)),0,0,64,64)
$lime = [Drawing.Color]::FromArgb(214,246,110)
$pen = [Drawing.Pen]::new($lime,3.7)
$pen.LineJoin = [Drawing.Drawing2D.LineJoin]::Round
$graphics.DrawPolygon($pen,[Drawing.Point[]]@([Drawing.Point]::new(11,22),[Drawing.Point]::new(32,10),[Drawing.Point]::new(53,22),[Drawing.Point]::new(32,34)))
foreach ($y in @(31,40)) {
    $graphics.DrawLines($pen,[Drawing.Point[]]@([Drawing.Point]::new(11,$y),[Drawing.Point]::new(32,($y+12)),[Drawing.Point]::new(53,$y)))
}
$graphics.FillEllipse([Drawing.SolidBrush]::new($lime),28,18,8,8)
$icon = [Drawing.Icon]::FromHandle($bitmap.GetHicon())
$out = [IO.File]::Create($ico)
try { $icon.Save($out) } finally { $out.Dispose() }
$graphics.Dispose()
$bitmap.Dispose()
$exe = Join-Path $bin 'GSZKR-Point-Maker.exe'
$opts = @('/nologo','/target:winexe','/optimize+','/platform:x64','/codepage:65001',"/win32icon:$ico",
    "/reference:$fx\WPF\WindowsBase.dll","/reference:$fx\WPF\PresentationFramework.dll",
    "/reference:$fx\WPF\PresentationCore.dll","/reference:$fx\System.Xaml.dll",
    "/reference:$fx\System.Web.Extensions.dll","/reference:$fx\Microsoft.CSharp.dll","$pins",
    "/resource:$PSScriptRoot\Window.xaml,layout",
    "$PSScriptRoot\Maker.cs","$PSScriptRoot\Flow.cs","$PSScriptRoot\Node.cs","$PSScriptRoot\Login.cs")
if ($QA) {
    $opts += @('/define:QA',"$PSScriptRoot\RenderTest.cs")
    $exe = Join-Path $bin 'PointMakerQA.exe'
}
& "$fx\csc.exe" "/out:$exe" @opts
if ($LASTEXITCODE) { throw 'C# build failed' }
Get-FileHash -LiteralPath $exe | Format-List
