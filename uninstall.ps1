# Uninstalls Vértice for your user. Removes:
#   - the app (%LOCALAPPDATA%\Programs\Vertice), closing it if it is running
#   - the desktop and Start menu shortcuts (Vértice and "VS Code (Vértice)")
#   - "Start with Windows" and the Explorer menu (Open in VS Code with its account)
#   - the Vértice extension in VS Code (every profile)
# With -DeleteData it also deletes the settings and the history cache
# (%APPDATA%\com.faro.ai-tokens) and the embedded browser's data (%LOCALAPPDATA%\com.faro.ai-tokens).
# It NEVER touches your accounts' sign-ins (%USERPROFILE%\.claude-cuentas) nor ~/.claude, ~/.codex:
# they belong to Claude Code and Codex. Delete them by hand if you no longer want them.
# Usage:  .\uninstall.ps1 [-DeleteData] [-Yes]   (-Yes: do not ask)

param([switch]$DeleteData, [switch]$Yes)
$ErrorActionPreference = 'Continue'

$dest = Join-Path $env:LOCALAPPDATA 'Programs\Vertice'
$data = Join-Path $env:APPDATA 'com.faro.ai-tokens'
$webview = Join-Path $env:LOCALAPPDATA 'com.faro.ai-tokens'

if (-not $Yes) {
    $what = "Vértice will be uninstalled (app, shortcuts, start with Windows and Explorer menu)."
    if ($DeleteData) { $what += "`nIts data will be deleted too: $data" } else { $what += "`nIts data is kept in $data (use -DeleteData to delete it)." }
    $r = Read-Host "$what`nContinue? (y/n)"
    if ($r -notmatch '^[yY]') { 'Cancelled.'; return }
}

# 1. Close the app.
Get-Process vertice, ai-tokens -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep -Milliseconds 800

# 2. Start with Windows.
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
foreach ($n in 'Vertice', 'ai-tokens-dashboard') { Remove-ItemProperty $run -Name $n -ErrorAction SilentlyContinue }

# 3. Explorer menu and "Open with" (see src-tauri/src/shell.rs), current and pre-2.1 names.
foreach ($verb in 'VerticeVSCode', 'AiTokensVSCode') {
    foreach ($k in "Directory\shell\$verb", "Directory\Background\shell\$verb", "SystemFileAssociations\.code-workspace\shell\$verb") {
        $p = "HKCU:\Software\Classes\$k"
        if (Test-Path -LiteralPath $p) { Remove-Item -LiteralPath $p -Recurse -Force }
    }
}
foreach ($k in 'Vertice.VSCodeAccount', 'AiTokens.VSCodeCuenta', 'Applications\vertice.exe', 'Applications\ai-tokens.exe') {
    $p = "HKCU:\Software\Classes\$k"
    if (Test-Path -LiteralPath $p) { Remove-Item -LiteralPath $p -Recurse -Force }
}
foreach ($n in 'Vertice.VSCodeAccount', 'AiTokens.VSCodeCuenta') {
    Remove-ItemProperty 'HKCU:\Software\Classes\.code-workspace\OpenWithProgids' -Name $n -ErrorAction SilentlyContinue
}

# 4. Shortcuts.
$desktop = [Environment]::GetFolderPath('Desktop')
$programs = [Environment]::GetFolderPath('Programs')
foreach ($f in (Join-Path $desktop 'Vértice.lnk'), (Join-Path $desktop 'Vértice widget.lnk'), (Join-Path $programs 'Vértice'),
               (Join-Path $programs 'VS Code (Vértice)'), (Join-Path $programs 'VS Code con cuenta')) {
    if (Test-Path -LiteralPath $f) { Remove-Item -LiteralPath $f -Recurse -Force }
}

# 5. The app and Windows Installed Apps entry.
$uKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Vertice'
if (Test-Path -LiteralPath $uKey) { Remove-Item -LiteralPath $uKey -Recurse -Force }
if (Test-Path -LiteralPath $dest) { Remove-Item -LiteralPath $dest -Recurse -Force }

# 5b. VS Code extension (vscode/install-extension.ps1), in every profile.
$code = (Get-Command code.cmd -ErrorAction SilentlyContinue).Source
if ($code) {
    $eap = $ErrorActionPreference; $ErrorActionPreference = 'Continue'
    & $code --uninstall-extension faro.vertice 2>$null | Out-Null
    try {
        $st = Get-Content -Raw (Join-Path $env:APPDATA 'Code\User\globalStorage\storage.json') | ConvertFrom-Json
        foreach ($p in @($st.userDataProfiles | Where-Object { $_.location -notlike 'builtin*' })) { & $code --uninstall-extension faro.vertice --profile $p.name 2>$null | Out-Null }
    } catch {}
    $ErrorActionPreference = $eap
}

# 6. Data (only with -DeleteData).
if ($DeleteData) {
    foreach ($d in $data, $webview) { if (Test-Path -LiteralPath $d) { Remove-Item -LiteralPath $d -Recurse -Force } }
}

'Vértice uninstalled.'
if (-not $DeleteData) { "Data kept in $data" }
$accounts = Join-Path $env:USERPROFILE '.claude-cuentas'
if (Test-Path -LiteralPath $accounts) { "Your accounts' sign-ins are still in $accounts (not touched)." }
