# Opens a folder (or an empty window) in VS Code with a Vertice account.
# Embedded in vertice.exe at build time (see src/folders.rs); the app copies it to
# %APPDATA%\com.faro.ai-tokens\open.ps1 and runs it.
#
# It always opens in YOUR VS Code (same extensions, settings and history), in a new window.
# Only that window gets CLAUDE_CONFIG_DIR / CODEX_HOME pointing to
# %USERPROFILE%\.claude-cuentas\<account>\{claude,codex}: VS Code passes the command line's
# environment to the window it opens, not to the others. If VS Code was not running it is
# started first without those variables, so the other windows do not inherit them.
# --user-data-dir is not used: that separate instance does not know your VS Code profiles and
# it deleted from disk the extensions only your profile used (2026-12-15).
#
# Usage:  open.ps1 <folder or .code-workspace> -Account <id> [-Claude] [-Codex] [-DryRun]
#         open.ps1 <any path> -Account <id> [-Claude] [-Codex] -Empty
#   -Account personal -> your normal VS Code, no variables.
#   -Claude / -Codex  -> that tool uses the account's folder; without them, the normal one.
#   -Empty            -> window with no folder (to sign in the first time).
#   -Force            -> the folder is open with another account (the Vertice extension saw it
#                        in that window): close it and reopen it with this one without asking.
#   -Reopen           -> only if the folder is already open WITHOUT its account (e.g. windows
#                        VS Code restored at startup): reopen it with it without asking.
#                        Exits with code 10 if it reopened it and 0 if it did nothing.
#   -Lang en|es       -> language of the dialogs.
# If the folder is already open with another account, it offers to close and reopen it.
# Claude Code conversations of that folder are shared between accounts (see Join-History).

param(
    [string]$Path = (Get-Location).Path,
    [string]$Account = 'personal',
    [switch]$Claude,
    [switch]$Codex,
    [switch]$Empty,
    [switch]$Reopen,
    [switch]$Force,
    [string]$Lang = 'en',
    [switch]$DryRun
)

$ErrorActionPreference = 'Stop'
$Base = Join-Path $env:USERPROFILE '.claude-cuentas'

$Path = (Resolve-Path -LiteralPath $Path).Path
if ($Account -notmatch '^[A-Za-z0-9_-]+$') { throw "Invalid account: '$Account'" }

function T([string]$en, [string]$es) { if ($Lang -eq 'es') { $es } else { $en } }

$code = (Get-Command code.cmd -ErrorAction SilentlyContinue).Source
# Just installed, it may not be in the PATH yet.
if (-not $code) { $code = @((Join-Path $env:LOCALAPPDATA 'Programs'), $env:ProgramFiles) | ForEach-Object { Join-Path $_ 'Microsoft VS Code\bin\code.cmd' } | Where-Object { Test-Path $_ } | Select-Object -First 1 }

# VS Code profile (extensions, settings). A folder opened before has its profile associated
# and VS Code uses it. A new one, or an empty window, would open with the default profile
# (other extensions): it opens with the profile you use most.
$profileArgs = @()
try {
    $st = Get-Content -Raw (Join-Path $env:APPDATA 'Code\User\globalStorage\storage.json') | ConvertFrom-Json
    $names = @{}
    foreach ($p in @($st.userDataProfiles)) { if ($p.location -notlike 'builtin*') { $names[$p.location] = $p.name } }
    $assoc = @{}
    if ($st.profileAssociations.workspaces) { $st.profileAssociations.workspaces.PSObject.Properties | ForEach-Object { $assoc[[Uri]::UnescapeDataString($_.Name).ToLower().TrimEnd('/')] = $_.Value } }
    $pathUri = 'file:///' + ($Path -replace '\\', '/').ToLower().TrimEnd('/')
    if ($Empty -or -not $assoc.ContainsKey($pathUri)) {
        $most = $assoc.Values | Group-Object | Sort-Object Count -Descending | Select-Object -First 1
        if ($most -and $names.ContainsKey($most.Name)) { $profileArgs = @('--profile', $names[$most.Name]) }
    }
} catch {}

$useClaude = $Claude.IsPresent -and $Account -ne 'personal'
$useCodex = $Codex.IsPresent -and $Account -ne 'personal'
$claudeDir = Join-Path $Base "$Account\claude"
$codexDir  = Join-Path $Base "$Account\codex"

if ($DryRun) {
    "account=$Account"
    if ($profileArgs) { "profile=$($profileArgs[1])" }
    if ($useClaude) { "CLAUDE_CONFIG_DIR=$claudeDir" }
    if ($useCodex) { "CODEX_HOME=$codexDir" }
    if ($Empty) { "code --new-window" } else { "code --new-window $Path" }
    return
}

Remove-Item Env:CLAUDE_CONFIG_DIR, Env:CODEX_HOME -ErrorAction SilentlyContinue

# Account this window opens with (to remember which account each window has).
$key = if ($useClaude -or $useCodex) { "${Account}:$([int]$useClaude)$([int]$useCodex)" } else { 'personal' }
$cfg = $null
try { $cfg = Get-Content -Raw (Join-Path $PSScriptRoot 'folders.json') | ConvertFrom-Json } catch {}
$accountName = if ($key -eq 'personal') { 'personal' } else { $Account }
if ($cfg) {
    if ($key -eq 'personal' -and $cfg.normal_name) { $accountName = $cfg.normal_name }
    $p = @($cfg.profiles | Where-Object { $_.id -eq $Account })
    if ($key -ne 'personal' -and $p.Count) { $accountName = $p[0].name }
}

# ---------- Project history shared between accounts ----------
# Claude Code keeps each folder's conversations in <config>\projects\<folder with dashes>,
# and each account has its own <config>. To see THIS project's conversations with any
# account, the project's subfolder in the account is a link (junction) to the one in
# ~\.claude\projects. The account's other projects stay its own.
# If the account already had conversations of this project, they are moved to ~\.claude first.
# The sign-in (.credentials.json, .claude.json) stays per account.
function Move-Merge([string]$src, [string]$dst) {
    foreach ($x in Get-ChildItem -LiteralPath $src -Force) {
        $t = Join-Path $dst $x.Name
        if (-not (Test-Path -LiteralPath $t)) { Move-Item -LiteralPath $x.FullName -Destination $t }
        elseif ($x.PSIsContainer) { Move-Merge $x.FullName $t }
    }
}
# Project folders: the folder itself, or the "folders" of the .code-workspace.
function Get-ProjectFolders {
    if ((Get-Item -LiteralPath $Path).PSIsContainer) { return @($Path) }
    $wsDir = Split-Path -Parent $Path
    $text = Get-Content -Raw -LiteralPath $Path
    @([regex]::Matches($text, '"path"\s*:\s*"([^"]+)"') | ForEach-Object {
        $p = $_.Groups[1].Value -replace '\\\\', '\' -replace '/', '\'
        if (-not [IO.Path]::IsPathRooted($p)) { $p = Join-Path $wsDir $p }
        [IO.Path]::GetFullPath($p).TrimEnd('\')
    })
}
function Join-History([string]$dir) {
    try {
        # Earlier version (2026-12-15): whole folders were linked. Only the link is removed.
        foreach ($n in 'projects', 'file-history', 'todos', 'plans') {
            $p = Join-Path $dir $n
            $it = Get-Item -LiteralPath $p -Force -ErrorAction SilentlyContinue
            if ($it -and $it.LinkType) { [IO.Directory]::Delete($p) }
        }
        $shared = Join-Path $env:USERPROFILE '.claude\projects'
        $own = Join-Path $dir 'projects'
        foreach ($c in Get-ProjectFolders) {
            $n = $c -replace '[^A-Za-z0-9]', '-'
            $dst = Join-Path $shared $n
            $src = Join-Path $own $n
            New-Item -ItemType Directory -Force -Path $dst, $own | Out-Null
            $it = Get-Item -LiteralPath $src -Force -ErrorAction SilentlyContinue
            if ($it -and $it.LinkType) { continue }
            if ($it) {
                Move-Merge $src $dst
                # If something could not be moved (same name on both sides), nothing is deleted.
                if (@(Get-ChildItem -LiteralPath $src -Recurse -File -Force).Count) { continue }
                Remove-Item -LiteralPath $src -Recurse -Force
            }
            New-Item -ItemType Junction -Path $src -Target $dst | Out-Null
        }
    } catch {}
}

# ---------- VS Code windows ----------
Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Text;
public static class VsWin {
    delegate bool EnumProc(IntPtr h, IntPtr l);
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc f, IntPtr l);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll")] public static extern bool IsWindow(IntPtr h);
    [DllImport("user32.dll")] static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
    // Visible VS Code windows: handle -> title.
    public static Dictionary<long, string> List() {
        var r = new Dictionary<long, string>();
        EnumWindows((h, l) => {
            if (!IsWindowVisible(h)) return true;
            var sb = new StringBuilder(1024);
            GetWindowText(h, sb, sb.Capacity);
            var t = sb.ToString();
            if (!t.EndsWith("Visual Studio Code")) return true;
            uint pid;
            GetWindowThreadProcessId(h, out pid);
            try { if (!string.Equals(Process.GetProcessById((int)pid).ProcessName, "Code", StringComparison.OrdinalIgnoreCase)) return true; }
            catch { return true; }
            r[h.ToInt64()] = t;
            return true;
        }, IntPtr.Zero);
        return r;
    }
    public static bool Alive(long h) { return IsWindow(new IntPtr(h)); }
    public static void Close(long h) { PostMessage(new IntPtr(h), 0x0010, IntPtr.Zero, IntPtr.Zero); }
}
'@

$vsProfiles = @()
try {
    $vsProfiles = @((Get-Content -Raw (Join-Path $env:APPDATA 'Code\User\globalStorage\storage.json') | ConvertFrom-Json).userDataProfiles | ForEach-Object { $_.name })
} catch {}
$name = [IO.Path]::GetFileNameWithoutExtension($Path)
if ((Get-Item -LiteralPath $Path).PSIsContainer) { $name = Split-Path -Leaf $Path }
$root = '^' + [regex]::Escape($name) + '( \([^)]*\))?$'

# Title: [editor - ]folder[ (workspace)][ - profile] - Visual Studio Code.
function Test-Title([string]$t) {
    $parts = [Collections.Generic.List[string]]($t -split ' - ')
    if ($parts.Count -gt 1) { $parts.RemoveAt($parts.Count - 1) }
    if ($parts.Count -gt 1 -and $vsProfiles -ccontains $parts[$parts.Count - 1]) { $parts.RemoveAt($parts.Count - 1) }
    $parts[$parts.Count - 1] -match $root
}
function Get-Windows { @([VsWin]::List().GetEnumerator() | Where-Object { Test-Title $_.Value } | ForEach-Object { $_.Key }) }

# Which account this script opened each window with (handle -> key), in windows.json
# (ventanas.json before 2.1).
$registry = Join-Path $PSScriptRoot 'windows.json'
$oldRegistry = Join-Path $PSScriptRoot 'ventanas.json'
if (-not (Test-Path -LiteralPath $registry) -and (Test-Path -LiteralPath $oldRegistry)) {
    try { Move-Item -LiteralPath $oldRegistry -Destination $registry } catch {}
}
$accounts = @{}
try { (Get-Content -Raw $registry | ConvertFrom-Json).PSObject.Properties | ForEach-Object { if ([VsWin]::Alive([long]$_.Name)) { $accounts[$_.Name] = $_.Value } } } catch {}

function Wait-Until([scriptblock]$cond, [int]$seconds) {
    for ($i = 0; $i -lt $seconds * 4; $i++) { if (& $cond) { return $true }; Start-Sleep -Milliseconds 250 }
    $false
}
function Show-Question([string]$text) {
    Add-Type -AssemblyName System.Windows.Forms
    $owner = New-Object System.Windows.Forms.Form -Property @{ TopMost = $true }
    $r = [System.Windows.Forms.MessageBox]::Show($owner, $text, 'Vertice', 'YesNo', 'Question')
    $owner.Dispose()
    $r -eq 'Yes'
}
function Show-Warning([string]$text) {
    Add-Type -AssemblyName System.Windows.Forms
    $owner = New-Object System.Windows.Forms.Form -Property @{ TopMost = $true }
    [void][System.Windows.Forms.MessageBox]::Show($owner, $text, 'Vertice', 'OK', 'Warning')
    $owner.Dispose()
}

# Main process of your VS Code (not other --user-data-dir instances nor helpers).
function Test-VSCodeRunning {
    @(Get-CimInstance Win32_Process -Filter "Name='Code.exe'" | Where-Object {
        $_.CommandLine -notmatch '--type=' -and $_.CommandLine -notmatch '--user-data-dir'
    }).Count -gt 0
}

# -Reopen: nothing to do if the folder is not open, or if all its windows already have this
# account. (Windows that VS Code restores are not in windows.json: they do not have it.)
if ($Reopen -and -not $Force) {
    if ($Empty -or $key -eq 'personal') { exit 0 }
    $open = Get-Windows
    if (-not @($open | Where-Object { $accounts["$_"] -ne $key }).Count) { exit 0 }
}

$justStarted = $false
if (($useClaude -or $useCodex) -and -not (Test-VSCodeRunning)) {
    # If the first window carried the variables, all of VS Code would inherit them. Started
    # like this, VS Code reopens the windows of the previous session (without variables).
    & $code
    [void](Wait-Until { [VsWin]::List().Count -gt 0 } 20)
    Start-Sleep -Seconds 2
    $justStarted = $true
}

# VS Code does not open the same workspace twice: with a window already open it only brings
# it to the front, and that window keeps the account it was opened with. If that account is
# not the one asked for (or is unknown), it offers to close and reopen it; no conversation is lost.
if (-not $Empty) {
    $open = Get-Windows
    if ($open.Count) {
        $others = @($open | Where-Object { $accounts["$_"] -ne $key })
        # Not recorded: opened with the normal VS Code it is personal; if VS Code was just
        # started above, it is a restored window and does not have the account either.
        if ($key -eq 'personal') { $others = @($others | Where-Object { $accounts.ContainsKey("$_") }) }
        # The extension saw from inside that the window has another account (and, for a folder
        # of the normal account, windows.json does not know it): all its windows are reopened.
        if ($Force) { $others = @($open) }
        $reopenIt = $Force
        if ($others.Count) {
            $known = $accounts.ContainsKey("$($others[0])")
            $question = T `
                "$name is already open in VS Code$(if ($known) { '' } else { ', maybe with another account' }). VS Code does not open the same folder twice, so that window keeps the account it was opened with.`n`nClose it and open it again with the account $accountName? Conversations are kept.`n`nNo: just bring it to the front." `
                "$name ya esta abierto en VS Code$(if ($known) { '' } else { ', quiza con otra cuenta' }). VS Code no abre la misma carpeta dos veces, asi que esa ventana sigue con la cuenta con la que se abrio.`n`nCerrarla y volver a abrirla con la cuenta $accountName? Las conversaciones se conservan.`n`nNo: solo traerla al frente."
            $reopenIt = $reopenIt -or $justStarted -or $Reopen -or (Show-Question $question)
        }
        if (-not $reopenIt) { & $code --new-window $Path; return }

        # Closing the last window closes all of VS Code, and on the next start it would reopen
        # this folder without the account: open an empty helper window first, closed at the end.
        $helper = $null
        $before = @([VsWin]::List().Keys)
        if ($before.Count -le $open.Count) {
            & $code --new-window
            if (Wait-Until { @([VsWin]::List().Keys | Where-Object { $before -notcontains $_ }).Count -gt 0 } 15) {
                $helper = @([VsWin]::List().Keys | Where-Object { $before -notcontains $_ })[0]
            }
        }
        foreach ($h in $others) { [VsWin]::Close($h) }
        # With unsaved changes VS Code asks before closing.
        if (-not (Wait-Until { -not @($others | Where-Object { [VsWin]::Alive($_) }).Count } 120)) {
            Show-Warning (T "The window of $name did not close (maybe it has unsaved changes). Close it and press Open again." `
                            "La ventana de $name no se cerro (quiza tiene cambios sin guardar). Cierrala y vuelve a pulsar Abrir.")
            return
        }
        Start-Sleep -Milliseconds 500
    }
}

# The Claude Code and Codex extensions read these variables from their process.
if ($useClaude) {
    New-Item -ItemType Directory -Force -Path $claudeDir | Out-Null
    if (-not $Empty) { Join-History $claudeDir }
    $env:CLAUDE_CONFIG_DIR = $claudeDir
}
if ($useCodex) { New-Item -ItemType Directory -Force -Path $codexDir | Out-Null; $env:CODEX_HOME = $codexDir }
$before = @([VsWin]::List().Keys)
if ($Empty) { & $code --new-window @profileArgs; return }
& $code --new-window @profileArgs $Path

# Remember which account the new window got.
$new = $null
if (Wait-Until { @(Get-Windows | Where-Object { $before -notcontains $_ }).Count -gt 0 } 30) {
    $new = @(Get-Windows | Where-Object { $before -notcontains $_ })[0]
    $accounts["$new"] = $key
    try { [IO.File]::WriteAllText($registry, ($accounts | ConvertTo-Json -Compress)) } catch {}
}
if ($helper -and [VsWin]::Alive($helper)) {
    if ($new) { [VsWin]::Close($helper) }
}
if ($Reopen) { exit 10 }
