# SSI HRA - developer setup: VS Code extensions + Rust components. Updated 2026-12-03 12:00 (UTC+7).
# Copyright (c) 2026 System Safety, Inc. - MIT License.
# Usage:  powershell -ExecutionPolicy Bypass -File tools/dev-setup.ps1
$ErrorActionPreference = 'Continue'   # native tools (rustup, code) write progress to stderr
function Say($m) { Write-Host ("{0:HH:mm:ss}  {1}" -f (Get-Date), $m) }
$env:PATH = [Environment]::GetEnvironmentVariable('PATH','User') + ';' + [Environment]::GetEnvironmentVariable('PATH','Machine') + ";$env:SystemRoot\System32"

Say 'Rust components (rust-src for code completion of the standard library, clippy, rustfmt)'
rustup component add rust-src clippy rustfmt 2>&1 | ForEach-Object { "   $_" }

$code = @("$env:LOCALAPPDATA\Programs\Microsoft VS Code\Code.exe", "$env:ProgramFiles\Microsoft VS Code\Code.exe") | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $code) { Write-Error 'VS Code not found - install it from https://code.visualstudio.com' }
# cli.js is in resources\app\out (older VS Code) or <version-hash>\resources\app\out (newer VS Code)
$cli = Get-ChildItem (Split-Path $code) -Recurse -Depth 5 -Filter cli.js -ErrorAction SilentlyContinue | Where-Object { $_.FullName -match 'resources\\app\\out\\cli\.js$' } |
       Sort-Object LastWriteTime -Descending | Select-Object -First 1 -ExpandProperty FullName
if (-not $cli) { throw 'VS Code command line (cli.js) not found' }
$ext = 'anthropic.claude-code', 'rust-lang.rust-analyzer', 'slint.slint', 'vadimcn.vscode-lldb', 'tamasfe.even-better-toml', 'fill-labs.dependi', 'usernamehw.errorlens',
       'eamodio.gitlens', 'github.vscode-pull-request-github', 'ms-vscode.powershell', 'davidanson.vscode-markdownlint'
$env:ELECTRON_RUN_AS_NODE = '1'
$have = & $code $cli --list-extensions 2>$null
$i = 0
foreach ($e in $ext) {
    $i++
    if ($have -contains $e) { Say "[$i/$($ext.Count)] $e already installed"; continue }
    Say "[$i/$($ext.Count)] installing $e"
    & $code $cli --install-extension $e --force 2>&1 | Select-Object -Last 1
}
Remove-Item env:ELECTRON_RUN_AS_NODE
Say 'Done. Open ssi-hra.code-workspace in VS Code.'
