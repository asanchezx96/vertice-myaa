# Builds Vértice (Tauri + Vite) and installs it for your user:
#   - %LOCALAPPDATA%\Programs\Vertice\vertice.exe
#   - desktop and Start menu shortcuts (panel and widget)
#   - if "Start with Windows" was on, points it to the installed copy
#   - the Vértice extension in VS Code (every profile)
# If the app is running, it closes it to replace it and starts it again.
# It also removes what the earlier version called "AI Tokens" left behind.
# Needs no administrator rights. Usage:  .\install.ps1   (or -NoBuild)

param([switch]$NoBuild)
$ErrorActionPreference = 'Stop'
$name = 'Vértice'
$src = Join-Path $PSScriptRoot 'src-tauri'
$dest = Join-Path $env:LOCALAPPDATA 'Programs\Vertice'
$exe = Join-Path $dest 'vertice.exe'

if (-not $NoBuild) {
    # The pages are TypeScript built with Vite; the Tauri CLI builds them (npm run build) and
    # then the Rust app with the pages embedded.
    if (-not (Get-Command npm -ErrorAction SilentlyContinue)) { throw 'Node.js is needed to build Vertice: https://nodejs.org' }
    Push-Location $PSScriptRoot
    try {
        if (-not (Test-Path 'node_modules')) { npm ci; if ($LASTEXITCODE) { throw 'npm ci failed' } }
        npx tauri build --no-bundle; if ($LASTEXITCODE) { throw 'The build failed' }
    } finally { Pop-Location }
}
$built = Join-Path $src 'target\release\vertice.exe'
if (-not (Test-Path $built)) { throw "$built does not exist" }

# Close the running instance (under the new or the old name) so it can be replaced.
$running = Get-Process vertice, ai-tokens -ErrorAction SilentlyContinue
if ($running) { $running | Stop-Process -Force; Start-Sleep -Milliseconds 800 }

New-Item -ItemType Directory -Force -Path $dest | Out-Null
Copy-Item $built $exe -Force
$uninst = Join-Path $dest 'uninstall.ps1'
Copy-Item (Join-Path $PSScriptRoot 'uninstall.ps1') $uninst -Force

# Register in Windows Settings › Installed apps (per-user, no admin rights needed).
$pkgVer = try { (Get-Content -Raw (Join-Path $PSScriptRoot 'package.json') | ConvertFrom-Json).version } catch { '2.1.0' }
$sizeKb = [int][Math]::Ceiling((Get-Item $exe).Length / 1KB)
$uKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Vertice'
New-Item -Path $uKey -Force | Out-Null
Set-ItemProperty -Path $uKey -Name 'DisplayName' -Value $name
Set-ItemProperty -Path $uKey -Name 'DisplayIcon' -Value "$exe,0"
Set-ItemProperty -Path $uKey -Name 'DisplayVersion' -Value $pkgVer
Set-ItemProperty -Path $uKey -Name 'Publisher' -Value $name
Set-ItemProperty -Path $uKey -Name 'InstallLocation' -Value $dest
Set-ItemProperty -Path $uKey -Name 'EstimatedSize' -Type DWord -Value $sizeKb
Set-ItemProperty -Path $uKey -Name 'NoModify' -Type DWord -Value 1
Set-ItemProperty -Path $uKey -Name 'NoRepair' -Type DWord -Value 1
Set-ItemProperty -Path $uKey -Name 'UninstallString' -Value "powershell.exe -NoProfile -ExecutionPolicy Bypass -File `"$uninst`""

$shell = New-Object -ComObject WScript.Shell
$desktop = [Environment]::GetFolderPath('Desktop')
$programs = [Environment]::GetFolderPath('Programs')

# Leftovers of "AI Tokens".
foreach ($f in (Join-Path $desktop 'AI Tokens Dashboard.lnk'), (Join-Path $desktop 'AI Tokens Widget.lnk'), (Join-Path $programs 'AI Tokens')) {
    if (Test-Path -LiteralPath $f) { Remove-Item -LiteralPath $f -Recurse -Force }
}
$old = Join-Path $env:LOCALAPPDATA 'Programs\AI Tokens'
if (Test-Path -LiteralPath $old) { Remove-Item -LiteralPath $old -Recurse -Force }

$menu = Join-Path $programs $name
New-Item -ItemType Directory -Force -Path $menu | Out-Null
foreach ($dir in $desktop, $menu) {
    foreach ($s in @(@{ n = $name; a = '' }, @{ n = "$name widget"; a = '--widget' })) {
        $l = $shell.CreateShortcut((Join-Path $dir "$($s.n).lnk"))
        $l.TargetPath = $exe; $l.Arguments = $s.a; $l.WorkingDirectory = $dest; $l.IconLocation = "$exe,0"
        $l.Save()
    }
}

# "Start with Windows": the app moves the old entry itself; here only the path is updated.
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$p = Get-ItemProperty $run -ErrorAction SilentlyContinue
if ($p.'ai-tokens-dashboard' -or $p.'Vertice') {
    Remove-ItemProperty $run -Name 'ai-tokens-dashboard' -ErrorAction SilentlyContinue
    Set-ItemProperty $run -Name 'Vertice' -Value "`"$exe`" --hidden"
}

# VS Code extension: fixes the account of a project opened from inside VS Code (Open Recent…).
try { & (Join-Path $PSScriptRoot 'vscode\install-extension.ps1') } catch { "VS Code extension not installed: $_" }

Start-Process $exe
"Installed in $exe"
