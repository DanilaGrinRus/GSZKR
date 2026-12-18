# Test only the stop callback with deterministic process states. No child is killed.
$ErrorActionPreference='Stop'
$source=[IO.File]::ReadAllText((Join-Path $PSScriptRoot 'Node.cs'))
$start=$source.IndexOf('internal static string StopNode(')
$end=$source.IndexOf('void RunNode()', $start)
if ($start -lt 0 -or $end -le $start){throw 'Cannot locate StopNode'}
$method=$source.Substring($start,$end-$start)
$check=@"
using System;
using System.ComponentModel;
public static class NodeStopCases {
    $method
    public static int Check() {
        int killed = 0;
        if (StopNode(()=>true,()=>killed++) != null || killed != 0) return 1;
        if (StopNode(()=>false,()=>killed++) != null || killed != 1) return 2;
        int calls = 0;
        if (StopNode(()=>++calls==2,()=>{throw new Win32Exception(5);}) != null) return 3;
        if (StopNode(()=>false,()=>{throw new Win32Exception(5);}) == null) return 4;
        if (StopNode(()=>false,()=>{throw new InvalidOperationException();}) != null) return 5;
        if (StopNode(()=>{throw new Win32Exception(5);},()=>killed++) == null || killed != 1) return 6;
        return 0;
    }
}
"@
Add-Type -TypeDefinition $check
$result=[NodeStopCases]::Check()
if ($result -ne 0){throw "Process stop case $result failed"}
Write-Output 'PASS 6 Windows stop cases. No processes started or stopped.'
