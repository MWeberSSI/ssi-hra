# SSI HRA (Rust edition) - build the release exe and the installer. Updated 2026-11-30 21:00 (UTC+7).
# Copyright (c) 2026 System Safety, Inc. - MIT License.
# Usage:  powershell -ExecutionPolicy Bypass -File build.ps1
$ErrorActionPreference = 'Stop'
$Src = Split-Path -Parent $MyInvocation.MyCommand.Path
Set-Location $Src
$env:PATH = [Environment]::GetEnvironmentVariable('PATH','User') + ';' + [Environment]::GetEnvironmentVariable('PATH','Machine') + ";$env:SystemRoot\System32"
$env:ComSpec = "$env:SystemRoot\System32\cmd.exe"   # windres (icon resource) needs a valid ComSpec
foreach ($v in 'RUSTUP_HOME','CARGO_HOME') { $x = [Environment]::GetEnvironmentVariable($v,'User'); if ($x) { Set-Item "env:$v" $x } }
function Say($m) { Write-Host ("{0:HH:mm:ss}  {1}" -f (Get-Date), $m) }
function RunWithProgress($exe, $argList, $label) {
    $log = Join-Path $Src "$label.log"
    $p = Start-Process -FilePath $exe -ArgumentList $argList -NoNewWindow -PassThru -RedirectStandardError $log -RedirectStandardOutput "$log.out"
    $null = $p.Handle   # keeps the exit code available
    $t0 = Get-Date
    while (-not $p.HasExited) {
        Start-Sleep -Seconds 10
        $last = (Get-Content $log -Tail 1 -ErrorAction SilentlyContinue)
        Say ("{0} running {1:n0} s  {2}" -f $label, ((Get-Date) - $t0).TotalSeconds, $last)
    }
    $p.WaitForExit()
    if ($p.ExitCode -ne 0) { Get-Content $log -Tail 30; throw "$label failed (exit $($p.ExitCode))" }
}
Say 'cargo build --release'
RunWithProgress 'cargo' 'build --release --bin ssi-hra' 'cargo'
$exe = Join-Path $Src 'target\release\ssi-hra.exe'
Say ("exe built: {0}  ({1:n1} MB)" -f $exe, ((Get-Item $exe).Length / 1MB))
$iscc = @("$env:USERPROFILE\scoop\apps\inno-setup\current\ISCC.exe", "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe",
          "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe", "$env:ProgramFiles\Inno Setup 6\ISCC.exe") | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $iscc) { throw 'Inno Setup (ISCC.exe) not found' }
Say 'building installer'
RunWithProgress $iscc '/Q installer.iss' 'inno'
Get-ChildItem (Join-Path $Src 'output\*.exe') | ForEach-Object { Say ("installer: {0}  ({1:n1} MB)" -f $_.FullName, ($_.Length / 1MB)) }
