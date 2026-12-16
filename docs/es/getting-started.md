# Primeros pasos

[Vértice](../../README.es.md) · [Documentación](README.md) · [English](../en/getting-started.md)

## Requisitos

**Para usarla**

- Windows 10 u 11 (WebView2 ya viene con Windows 11).
- VS Code, y Claude Code y/o Codex instalados.
- Opcional: Antigravity, para ver los datos de Gemini.

**Para compilarla**

- Rust con `rustup` y la toolchain **MSVC**.
- **Build Tools de Visual Studio** (compilador de C++ para Windows).
- **Node.js** 20 o posterior (las páginas son TypeScript compilado con Vite; `install.ps1` ejecuta `npm ci` la primera vez).

## Compilar e instalar

Todos los comandos se ejecutan en PowerShell desde la carpeta del proyecto. No hace falta ser administrador.

### Instalar (compila y copia)

```powershell
.\install.ps1
```

Este script:

1. Instala los paquetes de Node si faltan (`npm ci`) y compila en modo release con la CLI de Tauri (`npx tauri build --no-bundle`): primero las páginas (`npm run build` → `dist/`) y luego la app en Rust con ellas incluidas.
2. Cierra la app si está abierta.
3. La copia a `%LOCALAPPDATA%\Programs\Vertice\vertice.exe`.
4. Crea los accesos directos **Vértice** y **Vértice widget** en el escritorio y el menú Inicio.
5. Si «Iniciar con Windows» estaba activo, lo apunta a la copia instalada.
6. Instala la [extensión de VS Code](user-guide.md#extensión-de-vs-code) en cada perfil.
7. Quita los restos de la versión anterior («AI Tokens») y abre la app.

### Instalar sin volver a compilar

```powershell
.\install.ps1 -NoBuild     # usa el src-tauri\target\release\vertice.exe ya compilado
```

### Solo compilar

```powershell
npm ci                         # una vez
npx tauri build --no-bundle    # resultado: src-tauri\target\release\vertice.exe
```

Las páginas (`dist/`), `src-tauri/open.ps1` (el script que abre VS Code con cada cuenta) y `src-tauri/prices.json` van **incluidos dentro del `.exe`** al compilar.

> Usa la CLI de Tauri, no un `cargo build --release` a secas: sin ella la app queda compilada para cargar las páginas del servidor de desarrollo (`http://localhost:1420`).

### Desinstalar

```powershell
.\uninstall.ps1               # quita app, accesos, inicio con Windows, menú del Explorador y extensión
.\uninstall.ps1 -DeleteData   # además borra la configuración (%APPDATA%\com.faro.ai-tokens)
.\uninstall.ps1 -Yes          # sin preguntar
```

> `uninstall.ps1` **nunca** toca las sesiones de tus cuentas (`%USERPROFILE%\.claude-cuentas`, `~/.claude`, `~/.codex`): son de Claude Code y Codex. Bórralas a mano si ya no las quieres.

## Cómo iniciarlo

| Forma | Qué abre |
|---|---|
| Acceso directo **Vértice** (escritorio o menú Inicio) | La app con el panel. |
| Acceso directo **Vértice widget** | La app solo con el widget flotante. |
| **Iniciar con Windows** (Ajustes) | La app en la bandeja al encender el equipo; el widget sale si no lo ocultaste. |
| **Ctrl+Alt+U** | Abre u oculta el panel. |

### Línea de comandos

| Argumento | Uso |
|---|---|
| *(ninguno)* | Abre la app con el panel. |
| `--widget` | Abre la app solo con el widget. |
| `--hidden` | Arranca en la bandeja sin ventanas. |
| `--open <ruta>` | Abre esa carpeta o workspace en VS Code con su cuenta (lo usan el menú del Explorador y los accesos del menú Inicio). |
| `--reopen <ruta>` | Cierra y vuelve a abrir esa ventana de VS Code con su cuenta (lo usa la extensión de VS Code; `--reabrir` sigue funcionando). |

Solo hay **una instancia**: si ya está en la bandeja, la nueva le pasa los argumentos y se cierra.

## Conectar tu primera cuenta

Mientras falte algo por configurar, **Inicio** muestra la **Guía de inicio** (se puede ocultar):

1. **Conectar una cuenta** → *Cuentas* › **+ Nueva cuenta** › **Conectar ↗** (ver [Cuentas](user-guide.md#gestionar-cuentas)).
2. **Agregar un proyecto** → *Proyectos* › **+ Agregar carpeta** o **+ Workspace**, y elegir su cuenta.
3. **Usarlo** → **Abrir**, o **Ctrl+Alt+P** y escribir su nombre.

Para cambiar el idioma: *Ajustes* › *General y avisos* › **Idioma** (English / Español). Si no has elegido ninguno, Vértice sigue el idioma de Windows.
