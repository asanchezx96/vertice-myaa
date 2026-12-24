# Desarrollo

[Vértice](../../README.es.md) · [Documentación](README.md) · [English](../en/development.md)

## Ejecutar en desarrollo

```powershell
npm run tauri dev                  # servidor de Vite + la app; las páginas se recargan al guardar
npm run tauri dev -- -- --widget   # solo con el widget
```

## Pruebas

```powershell
npm test               # páginas (Vitest): formatos, precios, sumas de uso, árbol de proyectos, búsqueda del lanzador, catálogos
npm run typecheck      # TypeScript (estricto)
npm run lint           # ESLint (reglas con tipos)
npm run format:check   # Prettier
cd src-tauri
cargo test             # historiales, límites, avisos, resumen, proyección, icono, precios, git, copia, idioma
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

GitHub Actions (`.github/workflows/ci.yml`) los ejecuta todos en cada push a `main` y en cada pull request, comprueba que `ui/src/bindings.ts` esté al día, compila la versión release y la revisa con Microsoft Defender.

## Publicar una versión

1. Pon el número nuevo en `package.json`, `src-tauri/Cargo.toml` y `src-tauri/tauri.conf.json`, y actualiza los dos archivos lock (`npm install --package-lock-only`, `cargo check`).
2. Escribe `docs/releases/<versión>.md`: qué trae, en inglés y en español. Será el texto de la publicación.
3. `npm run release:check` dice si falta algo. El CI también lo ejecuta.
4. Con todo eso en `main` y el CI en verde, sube la etiqueta:

```powershell
git tag v2.3.0
git push origin v2.3.0
```

GitHub Actions comprueba la etiqueta, compila el `.exe`, lo revisa y publica la versión con su SHA-256. Desde ese momento, cada Vértice a partir de la 2.3.0 avisa a su usuario en menos de un día.

## El contrato entre páginas y Rust

Las páginas llaman al backend solo a través de `ui/src/bindings.ts`, **generado** a partir de los comandos y tipos de Rust con [tauri-specta](https://github.com/specta-rs/tauri-specta). Cada tipo que reciben las páginas (`AppState`, `View`, `BackupView`, `DiagItem`…) es un struct de Rust que deriva `specta::Type`, así que un cambio en un lado que el otro no siga no compila.

Después de cambiar un comando o uno de esos structs:

```powershell
npm run bindings     # = cargo test export_bindings: reescribe ui/src/bindings.ts
```

## Estructura del código

```
vertice-myaa/
├─ install.ps1             compila y llama a setup.ps1
├─ setup.ps1               instala un vertice.exe compilado: copia, accesos, Aplicaciones instaladas, extensión (va dentro del .exe)
├─ uninstall.ps1           quita todo (con -DeleteData, también la configuración)
├─ package.json            herramientas de Node: Vite, TypeScript, ESLint, Prettier, Vitest, CLI de Tauri
├─ vite.config.ts          una entrada por ventana; compila a dist/ (va dentro del .exe)
├─ tsconfig.json           TypeScript estricto para ui/src
├─ eslint.config.js        reglas de ESLint con tipos
├─ .github/workflows/      CI: comprobaciones de páginas y app, y publicación al subir una etiqueta
├─ scripts/release.mjs     comprueba que una versión está lista para publicar
├─ docs/releases/          notas de cada versión
├─ ui/                     las cinco ventanas
│  ├─ index.html           panel        ┐ los textos fijos son claves data-i18n
│  ├─ widget.html          widget       │ que se llenan desde los catálogos
│  ├─ launcher.html        lanzador     │ (Ctrl+Alt+P)
│  ├─ chat.html            chat         │ (botón 💬 del widget)
│  ├─ quick.html           nota rápida  ┘ (Ctrl+Alt+J)
│  ├─ styles/, *.css       tokens, layout, componentes y vistas
│  └─ src/
│     ├─ bindings.ts       GENERADO: comandos, eventos y tipos del backend, con tipos
│     ├─ lib/
│     │  ├─ api.ts         bindings + folderCall (errores como { ok: false, error })
│     │  ├─ i18n.ts        idioma actual, t (textos), apply() para data-i18n
│     │  ├─ i18n/en.ts     textos en inglés   ┐ misma forma,
│     │  ├─ i18n/es.ts     textos en español  ┘ la comprueba el compilador
│     │  ├─ format.ts      números, fechas y duraciones según el idioma; esc()
│     │  ├─ usage.ts       sumas de tokens del historial
│     │  ├─ pricing.ts     costo estimado
│     │  ├─ picker.ts      selectores propios (también dentro de diálogos)
│     │  ├─ agents.ts      datos y grafo de la vista Agentes
│     │  ├─ chatPrefs.ts   agente, cuenta y modelo que responden en el chat, de qué empresa o grupo y con qué modo
│     │  ├─ markdown.ts    Markdown de las respuestas a HTML seguro
│     │  └─ fuzzy.ts       búsqueda del lanzador
│     ├─ panel/
│     │  ├─ main.ts        navegación, eventos, diálogos y conexión con el backend
│     │  ├─ state.ts       estado de la página y utilidades de HTML compartidas
│     │  ├─ charts.ts      gráficos SVG y mapa de calor
│     │  └─ views/         summary, usage, agents, accounts, folders, alerts, settings, chat (Ajustes › Chat)
│     ├─ widget/main.ts    widget flotante
│     ├─ launcher/main.ts  lanzador de proyectos
│     ├─ quick/main.ts     nota rápida: una línea que se envía al chat
│     ├─ chat/             ventana de chat (main.ts), su conversación (conversation.ts), las imágenes pegadas (images.ts), la barra bajo la respuesta fijada (split.ts), las notas en ella (notes.ts) y su lista (noteList.ts), lo programado (agenda.ts) y el dictado (voice.ts)
│     └─ **/*.test.ts      pruebas de Vitest
├─ src-tauri/
│  ├─ open.ps1             abre VS Code con una cuenta (va dentro del .exe)
│  ├─ prices.json          tabla de precios (va dentro del .exe)
│  ├─ speech.py            transcribe una grabación con faster-whisper (va dentro del .exe)
│  ├─ tauri.conf.json      configuración de Tauri (servidor de desarrollo, dist/, CSP)
│  └─ src/
│     ├─ main.rs, lib.rs   arranque: plugins, bandeja, atajos, argumentos, sondeo; builder de tauri-specta
│     ├─ engine.rs         estado compartido (AppState) y actualizaciones; el evento "state"
│     ├─ commands.rs       comandos que llaman las páginas (lo lento fuera del hilo principal)
│     ├─ i18n.rs           idioma de la interfaz en el lado de Rust
│     ├─ accounts.rs       quién tiene sesión y límites de Claude/Codex
│     ├─ signin.rs         quién paga: un plan, una clave de API o un proveedor de nube
│     ├─ providers/        tipos de límite y cuota de Gemini (servidor local de Antigravity)
│     ├─ usage.rs          lectores incrementales de los tres historiales (+ protobuf/SQLite)
│     ├─ agents.rs         vista Agentes: lee las conversaciones en vivo, solo mientras está abierta
│     ├─ chat.rs           la conversación del chat: cola, qué se le envía al agente, dudas y deshacer; los eventos "chat" y "chat-live"
│     ├─ cli.rs            ejecuta Claude Code, Codex o Antigravity y sigue su respuesta
│     ├─ permit.rs         lo que el agente puede hacer (los modos), cómo se muestra lo que pide y qué se le dice
│     ├─ rpc.rs            la conversación con Codex (app-server) y Antigravity (acp) cuando pueden actuar
│     ├─ context.rs        lo que el chat le adelanta al agente: mapa del proyecto que nombras y agentes en marcha
│     ├─ agenda.rs         recordatorios y tareas programadas: lo que pide el agente, cuándo toca y lo pendiente (agenda.json)
│     ├─ activity.rs       qué hizo el usuario entre dos días: commits, lo que pidió a los agentes y tiempo estimado
│     ├─ repos.rs          cambios sin confirmar o sin subir, y revisiones de GitHub de lo que se acaba de subir (gh)
│     ├─ machine.rs        lo que el equipo le cuenta al chat: puertos abiertos y de quién son, Docker y quién ha usado un programa
│     ├─ turns.rs          cuándo un agente termina o espera al usuario, por el final de sus historiales
│     ├─ watch.rs          el hilo que mira todo eso cada 5 s y avisa
│     ├─ pinned.rs         la respuesta fijada: sus líneas y lo que se dice de cada una
│     ├─ filing.rs         hacer, anotar y deshacer los cambios en las notas que pide el agente
│     ├─ notebook.rs       la carpeta de las notas: leerla, elegir qué enviar y cambiar un archivo
│     ├─ speech.rs         grabaciones a texto: qué le conviene al equipo, instalarlo y usarlo
│     ├─ folders.rs        cuentas, proyectos → cuenta, estado de git
│     ├─ shell.rs          menú del Explorador y accesos del menú Inicio (--open)
│     ├─ ui.rs, tray.rs    ventanas (panel, lanzador, chat y nota rápida bajo demanda, widget), bandeja e icono; el evento "goto"
│     ├─ notify.rs         avisos de límite, «úsalo o piérdelo», resumen semanal y recordatorios con botones
│     ├─ pricing.rs        costo estimado (lee prices.json)
│     ├─ backup.rs         copia de la configuración a una carpeta en la nube
│     ├─ limits.rs         historial de topes y picos semanales
│     ├─ diag.rs           comprobación del sistema en Ajustes
│     ├─ update.rs         aviso de versiones nuevas (publicaciones de GitHub)
│     ├─ setup.rs          el .exe se instala solo (setup.ps1); estado e instalación de la extensión de VS Code
│     ├─ win.rs            el único código unsafe: procesos, puertos abiertos y registro de Windows
│     └─ autostart.rs, paths.rs, util.rs
└─ vscode/                 extensión de VS Code (extension.js, package.nls*.json, install-extension.ps1)
```

## Idiomas (i18n)

Todo el código, los scripts, los nombres de archivo y el registro están en inglés. La **interfaz** (panel, widget, lanzador, menú de la bandeja, notificaciones, diálogos y la extensión de VS Code) está en **inglés y español**.

- La elección la guarda el backend en `settings.json`, así que la bandeja y las notificaciones también la siguen. Si no hay ninguna guardada, decide el idioma de Windows.
- **Rust**: `i18n::tr("English", "Español")`, o `if i18n::es() { … } else { … }` para textos con argumentos.
- **Páginas**: un catálogo por idioma, `ui/src/lib/i18n/en.ts` y `es.ts`. `es.ts` tiene el tipo `Messages` (la forma de `en.ts`), así que un texto que falta o sobra, o una función con otros argumentos, no compila. Los scripts leen `t.seccion.texto` (o llaman a `t.seccion.texto(n)` para textos con valores); el HTML marca los elementos con `data-i18n="seccion.texto"` (HTML interior) o `data-i18n-title` / `data-i18n-aria-label` / `data-i18n-help` / `data-i18n-placeholder`. Una prueba comprueba que cada clave del HTML exista en los dos catálogos.
- **Lanzador de PowerShell**: recibe `-Lang en|es` para sus diálogos.
- **Extensión de VS Code**: `package.nls.json` / `package.nls.es.json` para su manifiesto, `L()` en `extension.js`.

Añadir un idioma a las páginas: copia `es.ts`, tradúcelo y agrégalo a `CATALOGS` en `ui/src/lib/i18n.ts` (el lado de Rust, el lanzador y la extensión siguen usando pares inglés/español).

## Rendimiento

Medido en este equipo (memoria privada, todos los procesos de la app):

| | Electron (antes) | Tauri (ahora) |
|---|---|---|
| Solo widget (panel cerrado) | ~280 MB | ~105–115 MB |
| Panel + widget | ~280 MB | ~145 MB |
| Instalación | ~370 MB (`node_modules`) | 5,4 MB (un `.exe`) |

Cómo se consigue:

- el motor es Rust (13 MB frente a 80 MB del proceso principal de Electron);
- el panel solo existe mientras está abierto;
- WebView2 va sin GPU (dos páginas estáticas no la necesitan);
- las dos peticiones HTTP (a Antigravity, en tu equipo, y a GitHub, una vez al día) usan el TLS de Windows.
