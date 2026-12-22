# Builds Vértice (Tauri + Vite) and installs it for your user with setup.ps1:
#   - %LOCALAPPDATA%\Programs\Vertice\vertice.exe and its Installed apps entry
#   - desktop and Start menu shortcuts (panel and widget)
#   - if "Start with Windows" was on, points it to the installed copy
#   - the Vértice extension in VS Code (every profile)
# If the app is running, it closes it to replace it and starts it again.
# The built exe can also be passed along on its own: started from anywhere else, it does the
# same install by itself (setup.ps1 goes inside it).
# Needs no administrator rights. Usage:  .\install.ps1   (or -NoBuild)

param([switch]$NoBuild)
$ErrorActionPreference = 'Stop'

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
$built = Join-Path $PSScriptRoot 'src-tauri\target\release\vertice.exe'
if (-not (Test-Path $built)) { throw "$built does not exist" }

& (Join-Path $PSScriptRoot 'setup.ps1') -Source $built
