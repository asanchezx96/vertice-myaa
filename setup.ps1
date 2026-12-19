# Installs a built vertice.exe for your user (no administrator rights needed):
#   - %LOCALAPPDATA%\Programs\Vertice\vertice.exe, with uninstall.ps1 next to it
#   - its entry in Windows Settings › Installed apps
#   - desktop and Start menu shortcuts (panel and widget)
#   - if "Start with Windows" was on, points it to the installed copy
#   - the Vértice extension in VS Code (every profile)
# If the app is running, it closes it to replace it; at the end it starts the installed copy.
# It also removes what the earlier version called "AI Tokens" left behind.
#
# Two callers:
#   - install.ps1, after building:  .\setup.ps1 -Source src-tauri\target\release\vertice.exe
#   - vertice.exe itself, when it starts from anywhere else (a download, a copy someone passed
#     along): it writes its embedded copy of this script, uninstall.ps1 and vscode\ to
#     %TEMP%\vertice-setup and runs it with -FromApp (see src-tauri/src/setup.rs). The started
#     copy then gets the arguments in VERTICE_SETUP_ARGS. A failure is shown in a message box,
#     logged in %TEMP%\vertice-setup.log, and the source is started where it is (--no-install),
#     so the app still opens.

param(
    [Parameter(Mandatory)][string]$Source,
    [switch]$FromApp
)
$ErrorActionPreference = 'Stop'
$name = 'Vértice'
$dest = Join-Path $env:LOCALAPPDATA 'Programs\Vertice'
$exe = Join-Path $dest 'vertice.exe'
$Source = [IO.Path]::GetFullPath($Source)
# Command line for the started app, already quoted by vertice.exe. The app must not inherit it.
$appArgs = $env:VERTICE_SETUP_ARGS
Remove-Item Env:VERTICE_SETUP_ARGS -ErrorAction SilentlyContinue
$started = $false

function Start-App([string]$file, [string]$cmdline) {
    if ($cmdline) { Start-Process $file -ArgumentList $cmdline } else { Start-Process $file }
}

if ($FromApp) { Start-Transcript -Path (Join-Path $env:TEMP 'vertice-setup.log') -Force | Out-Null }
try {
    if (-not (Test-Path -LiteralPath $Source)) { throw "$Source does not exist" }

    # Close the running instance (under the new or the old name) so it can be replaced; never
    # the copy being installed, which may still be leaving. Processes of other users have no Path.
    $running = @(Get-Process vertice, ai-tokens -ErrorAction SilentlyContinue | Where-Object { $_.Path -and $_.Path -ne $Source })
    if ($running) {
        $running | Stop-Process -Force -ErrorAction SilentlyContinue
        $running | Wait-Process -Timeout 10 -ErrorAction SilentlyContinue
    }

    New-Item -ItemType Directory -Force -Path $dest | Out-Null
    if ($Source -ne $exe) {
        # An antivirus may still hold the file the closed app left: try a few times.
        for ($i = 1; ; $i++) {
            try { Copy-Item -LiteralPath $Source $exe -Force; break }
            catch { if ($i -ge 5) { throw }; Start-Sleep -Milliseconds 600 }
        }
    }
    # A downloaded exe carries the "came from the internet" mark: the user already ran it once,
    # so the installed copy loses it (otherwise Windows asks again at every start).
    Unblock-File -LiteralPath $exe -ErrorAction SilentlyContinue
    $uninst = Join-Path $dest 'uninstall.ps1'
    Copy-Item (Join-Path $PSScriptRoot 'uninstall.ps1') $uninst -Force

    # Register in Windows Settings › Installed apps (per-user, no admin rights needed).
    $version = (Get-Item $exe).VersionInfo.ProductVersion
    $sizeKb = [int][Math]::Ceiling((Get-Item $exe).Length / 1KB)
    $uKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Vertice'
    New-Item -Path $uKey -Force | Out-Null
    Set-ItemProperty -Path $uKey -Name 'DisplayName' -Value $name
    Set-ItemProperty -Path $uKey -Name 'DisplayIcon' -Value "$exe,0"
    if ($version) { Set-ItemProperty -Path $uKey -Name 'DisplayVersion' -Value $version }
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

    Start-App $exe $appArgs
    $started = $true
    "Installed in $exe"

    # VS Code extension: fixes the account of a project opened from inside VS Code (Open Recent…).
    # Last, because VS Code takes a few seconds per profile: by then the app is already open.
    try { & (Join-Path $PSScriptRoot 'vscode\install-extension.ps1') } catch { "VS Code extension not installed: $_" }
} catch {
    if (-not $FromApp) { throw }
    "Setup failed: $_"
    if (-not $started) {
        $settings = Join-Path $env:APPDATA 'com.faro.ai-tokens\settings.json'
        $lang = try { (Get-Content -Raw $settings | ConvertFrom-Json).lang } catch { $null }
        $es = if ($lang) { $lang -eq 'es' } else { (Get-UICulture).TwoLetterISOLanguageName -eq 'es' }
        $log = Join-Path $env:TEMP 'vertice-setup.log'
        $msg = if ($es) { "No se pudo instalar Vértice: $_`n`nSe abrirá sin instalar, desde $Source.`nDetalles: $log" }
               else { "Vértice could not be installed: $_`n`nIt opens without installing, from $Source.`nDetails: $log" }
        try { Add-Type -AssemblyName PresentationFramework; [void][System.Windows.MessageBox]::Show($msg, $name, 'OK', 'Warning') } catch {}
        Start-App $Source "--no-install $appArgs".Trim()
    }
} finally {
    if ($FromApp) { Stop-Transcript | Out-Null }
}
