# Packs the Vértice extension (this folder) as a .vsix and installs it in your VS Code: in the
# default profile and in each of your profiles, so it is in every window.
# install.ps1 calls it; it also works on its own:  .\vscode\install-extension.ps1
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.IO.Compression
$pkg = Get-Content -Raw (Join-Path $PSScriptRoot 'package.json') | ConvertFrom-Json
$nls = Get-Content -Raw (Join-Path $PSScriptRoot 'package.nls.json') | ConvertFrom-Json
$vsix = Join-Path $env:TEMP "vertice-$($pkg.version).vsix"

$manifest = @"
<?xml version="1.0" encoding="utf-8"?>
<PackageManifest Version="2.0.0" xmlns="http://schemas.microsoft.com/developer/vsx-schema/2011" xmlns:d="http://schemas.microsoft.com/developer/vsx-schema-design/2011">
  <Metadata>
    <Identity Language="en-US" Id="$($pkg.name)" Version="$($pkg.version)" Publisher="$($pkg.publisher)" />
    <DisplayName>$($pkg.displayName)</DisplayName>
    <Description xml:space="preserve">$($nls.description)</Description>
    <Categories>Other</Categories>
    <Properties>
      <Property Id="Microsoft.VisualStudio.Code.Engine" Value="$($pkg.engines.vscode)" />
      <Property Id="Microsoft.VisualStudio.Code.ExtensionKind" Value="ui" />
    </Properties>
  </Metadata>
  <Installation><InstallationTarget Id="Microsoft.VisualStudio.Code" /></Installation>
  <Dependencies />
  <Assets><Asset Type="Microsoft.VisualStudio.Code.Manifest" Path="extension/package.json" Addressable="true" /></Assets>
</PackageManifest>
"@
$types = '<?xml version="1.0" encoding="utf-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension=".json" ContentType="application/json" /><Default Extension=".js" ContentType="application/javascript" /><Default Extension=".vsixmanifest" ContentType="text/xml" /></Types>'

if (Test-Path $vsix) { Remove-Item $vsix -Force }
$utf8 = New-Object System.Text.UTF8Encoding($false)
$fs = [IO.File]::Open($vsix, 'CreateNew')
$zip = New-Object IO.Compression.ZipArchive($fs, [IO.Compression.ZipArchiveMode]::Create)
function Add-Entry([string]$name, [string]$text) {
    $w = New-Object IO.StreamWriter($zip.CreateEntry($name).Open(), $utf8)
    $w.Write($text); $w.Dispose()
}
Add-Entry '[Content_Types].xml' $types
Add-Entry 'extension.vsixmanifest' $manifest
foreach ($f in 'package.json', 'package.nls.json', 'package.nls.es.json', 'extension.js') { Add-Entry "extension/$f" ([IO.File]::ReadAllText((Join-Path $PSScriptRoot $f))) }
$zip.Dispose(); $fs.Dispose()

$code = (Get-Command code.cmd -ErrorAction SilentlyContinue).Source
if (-not $code) { $code = @((Join-Path $env:LOCALAPPDATA 'Programs'), $env:ProgramFiles) | ForEach-Object { Join-Path $_ 'Microsoft VS Code\bin\code.cmd' } | Where-Object { Test-Path $_ } | Select-Object -First 1 }
if (-not $code) { "VS Code not found: extension not installed ($vsix)"; return }

$vsProfiles = @()
try {
    $st = Get-Content -Raw (Join-Path $env:APPDATA 'Code\User\globalStorage\storage.json') | ConvertFrom-Json
    $vsProfiles = @($st.userDataProfiles | Where-Object { $_.location -notlike 'builtin*' } | ForEach-Object { $_.name })
} catch {}
# code.cmd writes Node warnings to stderr: they are not errors.
$ErrorActionPreference = 'Continue'
& $code --install-extension $vsix --force 2>$null | Out-Null
foreach ($p in $vsProfiles) { & $code --install-extension $vsix --force --profile $p 2>$null | Out-Null }
"VS Code extension installed (default profile$(if ($vsProfiles) { ', ' + ($vsProfiles -join ', ') }))"
