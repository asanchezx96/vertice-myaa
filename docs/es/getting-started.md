# Primeros pasos

[Vértice](../../README.es.md) · [Documentación](README.md) · [English](../en/getting-started.md)

## Requisitos

**Para usarla**

- Windows 10 u 11 (WebView2 ya viene con Windows 11).
- VS Code, y Claude Code y/o Codex. Si falta algo, la [guía de inicio](#conectar-tu-primera-cuenta) te ayuda a obtenerlo.
- Una cuenta de Claude o de ChatGPT, o una clave de API.
- Opcional: Antigravity, para ver los datos de Gemini.

**Para compilarla**

- Rust con `rustup` y la toolchain **MSVC**.
- **Build Tools de Visual Studio** (compilador de C++ para Windows).
- **Node.js** 20 o posterior (las páginas son TypeScript compilado con Vite; `install.ps1` ejecuta `npm ci` la primera vez).

## Instalar con solo el `.exe`

Descarga `vertice.exe` de la [última versión](https://github.com/asanchezx96/vertice-myaa/releases/latest) (o usa una copia que te pasaron) y **ábrelo**: se instala solo para tu usuario, sin pedir permisos de administrador ni hacer preguntas:

1. Se copia a `%LOCALAPPDATA%\Programs\Vertice\vertice.exe` y aparece en *Configuración › Aplicaciones instaladas* (desde ahí se desinstala).
2. Crea los accesos **Vértice** y **Vértice widget** en el escritorio y el menú Inicio.
3. Abre la copia instalada. El archivo que abriste ya no hace falta: puedes borrarlo.
4. Instala la [extensión de VS Code](user-guide.md#extensión-de-vs-code) en cada perfil. Tarda unos segundos más, con la app ya abierta.

Si ya había una versión instalada, la cierra y la reemplaza, y conserva tus cuentas, proyectos y ajustes. Si la instalada es esa misma o una más nueva, solo la abre.

- Como el `.exe` no está firmado, Windows puede avisar «Windows protegió tu PC»: **Más información › Ejecutar de todas formas**. La copia instalada ya no vuelve a avisar.
- Si algo falla, un mensaje lo dice y la app se abre igualmente sin instalar. El detalle queda en `%TEMP%\vertice-setup.log`.
- `vertice.exe --no-install` la abre donde está, sin instalarla. La extensión de VS Code no la encontrará ahí.
- Después, **Ajustes › Comprobación del sistema** dice qué falta (VS Code, Claude Code, la extensión…).

### Comprobar la descarga

GitHub compila cada versión a partir del código de su etiqueta y la revisa con Microsoft Defender. En su página está el SHA-256 del archivo. Para ver que el tuyo es el mismo, en PowerShell, desde la carpeta donde lo descargaste:

```powershell
(Get-FileHash .\vertice.exe).Hash
```

### Versiones nuevas

Vértice te avisa cuando hay una, con una notificación y un aviso arriba en el panel. **Ver qué trae** abre su página: descarga `vertice.exe` y ábrelo como la primera vez. Se apaga en **Ajustes › Sistema y privacidad**.

## Compilar e instalar

Todos los comandos se ejecutan en PowerShell desde la carpeta del proyecto. No hace falta ser administrador.

### Instalar (compila y copia)

```powershell
.\install.ps1
```

Este script:

1. Instala los paquetes de Node si faltan (`npm ci`) y compila en modo release con la CLI de Tauri (`npx tauri build --no-bundle`): primero las páginas (`npm run build` → `dist/`) y luego la app en Rust con ellas incluidas.
2. Ejecuta `setup.ps1`, el mismo instalador que lleva dentro el `.exe`:
   1. Cierra la app si está abierta.
   2. La copia a `%LOCALAPPDATA%\Programs\Vertice\vertice.exe` y la registra en *Aplicaciones instaladas*.
   3. Crea los accesos directos **Vértice** y **Vértice widget** en el escritorio y el menú Inicio.
   4. Si «Iniciar con Windows» estaba activo, lo apunta a la copia instalada.
   5. Quita los restos de la versión anterior («AI Tokens») y abre la app.
   6. Instala la [extensión de VS Code](user-guide.md#extensión-de-vs-code) en cada perfil.

### Instalar sin volver a compilar

```powershell
.\install.ps1 -NoBuild     # usa el src-tauri\target\release\vertice.exe ya compilado
```

### Solo compilar

```powershell
npm ci                         # una vez
npx tauri build --no-bundle    # resultado: src-tauri\target\release\vertice.exe
```

Las páginas (`dist/`), `src-tauri/open.ps1` (el script que abre VS Code con cada cuenta), `src-tauri/prices.json` y el instalador (`setup.ps1`, `uninstall.ps1` y la extensión de `vscode/`) van **incluidos dentro del `.exe`** al compilar. Por eso el `.exe` compilado se puede pasar solo: [se instala al abrirlo](#instalar-con-solo-el-exe). Abrir directamente `src-tauri\target\release\vertice.exe` también lo instala; las compilaciones de depuración (`npm run tauri dev`) nunca se instalan.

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
| **Ctrl+Alt+J** | Abre una línea para anotar algo, pedir un recordatorio o preguntar. |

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

1. **Instala lo necesario** → muestra lo que falta (VS Code, Claude Code o Codex, la extensión de Vértice) con un botón para obtener cada cosa. Al terminar, pulsa **Comprobar otra vez**.
2. **Conecta una cuenta** → *Cuentas* › **Conectar ↗** en la de siempre, o **+ Nueva cuenta** para tener otra (ver [Cuentas](user-guide.md#gestionar-cuentas)). Si pagas con una clave de API, ver [Usar una clave de API](user-guide.md#usar-una-clave-de-api).
3. **Agrega un proyecto** → *Proyectos* › **+ Agregar carpeta** o **+ Workspace**, y elige su cuenta.
4. **Empieza a trabajar** → **Abrir**, o **Ctrl+Alt+P** y escribe su nombre, y pídele algo a la IA.

Para cambiar el idioma: *Ajustes* › *General y avisos* › **Idioma** (English / Español). Si no has elegido ninguno, Vértice sigue el idioma de Windows.
