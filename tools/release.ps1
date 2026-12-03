# SSI HRA - publish a GitHub release: test, build installer, tag, push, create release with installer.
# Updated 2026-12-03 11:45 (UTC+7). Copyright (c) 2026 System Safety, Inc. - MIT License.
# Usage:  powershell -ExecutionPolicy Bypass -File tools/release.ps1 [-Notes "text"]
# Needs: committed working tree, version in Cargo.toml / installer.iss raised, GitHub sign-in stored by Git Credential Manager.
param([string]$Notes = '')
$ErrorActionPreference = 'Stop'; $ProgressPreference = 'SilentlyContinue'
$Root = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
Set-Location $Root
$env:PATH = [Environment]::GetEnvironmentVariable('PATH','User') + ';' + [Environment]::GetEnvironmentVariable('PATH','Machine') + ";$env:SystemRoot\System32;C:\Program Files\Git\cmd"
function Say($m) { Write-Host ("{0:HH:mm:ss}  {1}" -f (Get-Date), $m) }
$repo = 'MWeberSSI/ssi-hra'
$ver = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
$tag = "v$ver"
Say "Release $tag"

if (git status --porcelain) { throw 'Uncommitted changes - commit (and push) first.' }
if (git tag --list $tag) { throw "Tag $tag exists already - raise the version in Cargo.toml, installer.iss and src/main.rs (APP_VERSION)." }

Say 'cargo test'
$p = Start-Process cargo -ArgumentList 'test' -NoNewWindow -PassThru; $null = $p.Handle; $t0 = Get-Date
while (-not $p.HasExited) { Start-Sleep 10; Say ("  tests running {0:n0} s" -f ((Get-Date) - $t0).TotalSeconds) }
if ($p.ExitCode -ne 0) { throw 'Tests failed' }

Say 'build exe + installer'
& powershell -ExecutionPolicy Bypass -File build.ps1
if ($LASTEXITCODE -ne 0) { throw 'build.ps1 failed' }
$setup = Join-Path $Root "output\SSI_HRA_Rust_Setup_$ver.exe"
if (-not (Test-Path $setup)) { throw "Installer not found: $setup" }

Say "tag $tag and push"
git tag -a $tag -m "SSI HRA $ver"
git push origin HEAD --follow-tags

$tok = (("protocol=https`nhost=github.com`n`n" | git credential fill 2>$null) | Where-Object { $_ -like 'password=*' }) -replace '^password=', ''
if (-not $tok) { throw 'No GitHub sign-in stored - run "git push" once and sign in.' }
$h = @{ Authorization = "Bearer $tok"; Accept = 'application/vnd.github+json'; 'X-GitHub-Api-Version' = '2022-11-28' }
if (-not $Notes) { $Notes = "Windows installer for SSI HRA $ver ($(Get-Date -Format 'yyyy-MM-dd')).`n`nInstall: download SSI_HRA_Rust_Setup_$ver.exe below, double-click > Next > Install (no administrator rights). SmartScreen: More info > Run anyway (installer not code-signed)." }
Say 'create GitHub release'
$rel = Invoke-RestMethod -Method Post -Headers $h -Uri "https://api.github.com/repos/$repo/releases" -ContentType 'application/json' `
       -Body (@{ tag_name = $tag; name = "SSI HRA $ver"; body = $Notes } | ConvertTo-Json)
Say 'upload installer'
$up = $rel.upload_url -replace '\{.*\}', ''
$job = Start-Job { param($u, $f, $hh) Invoke-RestMethod -Method Post -Headers $hh -Uri "$u`?name=$(Split-Path $f -Leaf)" -InFile $f -ContentType 'application/octet-stream' } -ArgumentList $up, $setup, $h
while ($job.State -eq 'Running') { Start-Sleep 10; Say '  uploading ...' }
$a = Receive-Job $job -ErrorAction Stop
Say "Done: $($rel.html_url)"
Say "Download: $($a.browser_download_url)"
