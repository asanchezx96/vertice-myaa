# Vértice

[English](README.md) · **Español**

> Consumo y límites de **Claude Code**, **Codex** y **Gemini (Antigravity)** en la bandeja de Windows, y cada proyecto abierto en VS Code con **su propia cuenta**.

Versión 2.1.0 · Windows 10/11 · Tauri 2 + Rust · Interfaz en inglés y español

---

## Índice

1. [Qué es](#1-qué-es)
2. [Para qué sirve](#2-para-qué-sirve)
3. [Privacidad: qué hace y qué no hace](#3-privacidad-qué-hace-y-qué-no-hace)
4. [Requisitos](#4-requisitos)
5. [Compilar e instalar](#5-compilar-e-instalar)
6. [Cómo iniciarlo](#6-cómo-iniciarlo)
7. [Primeros pasos](#7-primeros-pasos)
8. [Cómo se usa](#8-cómo-se-usa)
9. [Secciones del panel](#9-secciones-del-panel)
10. [Cuentas](#10-cuentas)
11. [Proyectos (carpetas)](#11-proyectos-carpetas)
12. [Extensión de VS Code](#12-extensión-de-vs-code)
13. [Copia de la configuración en la nube](#13-copia-de-la-configuración-en-la-nube)
14. [De dónde salen los datos](#14-de-dónde-salen-los-datos)
15. [Costo estimado](#15-costo-estimado)
16. [Archivos que guarda la app](#16-archivos-que-guarda-la-app)
17. [Estructura del código](#17-estructura-del-código)
18. [Idiomas (i18n)](#18-idiomas-i18n)
19. [Rendimiento](#19-rendimiento)
20. [Solución de problemas](#20-solución-de-problemas)
21. [Cambios importantes](#21-cambios-importantes)

---

## 1. Qué es

**Vértice** es una pequeña app de bandeja para Windows que reúne en un solo sitio:

- **Cuánto usas** las herramientas de IA para programar (tokens y costo estimado).
- **Cuánto te queda** del plan: los límites de 5 horas y semanales de cada cuenta.
- **Con qué cuenta se abre cada proyecto** en VS Code (por ejemplo, una de trabajo y otra personal), sin cerrar sesión y volver a entrar.

Está hecha con **Tauri 2** (motor en Rust + interfaz HTML/CSS/JS sin dependencias) y se instala como un único `.exe` de unos 5 MB.

| Herramienta | Consumo | Límites | Varias cuentas |
|---|:-:|:-:|:-:|
| Claude Code | ✅ | ✅ | ✅ |
| Codex | ✅ | ✅ | ✅ |
| Gemini (Antigravity) | ✅ (aproximado) | ✅ (con Antigravity abierto) | ❌ una sola |

---

## 2. Para qué sirve

| Problema | Lo que hace Vértice |
|---|---|
| «¿Cuánto me queda antes del límite?» | Muestra el límite de 5 h y el semanal de cada cuenta, cuándo se reinician y, si vas rápido, cuándo llegarías al 100 %. |
| «Me quedé bloqueado sin darme cuenta» | Notificaciones de Windows al 80 %, al 95 % y cuando el límite se reinicia. |
| «Tengo cuenta de trabajo y personal» | Cada proyecto se abre en VS Code con su cuenta; puedes tener varias abiertas a la vez. |
| «¿Me compensa el plan que pago?» | Compara lo que pagas al mes con lo que costaría tu uso a precio de API, y cuenta cuántas veces llegaste al tope. |
| «¿Qué proyecto o conversación gasta más?» | Consumo por proyecto, por modelo y por hora del día, y las conversaciones más caras. |
| «Esta conversación ya va muy pesada» | Señala las conversaciones con más de 150 mil tokens de contexto, para usar `/compact` o empezar otra. |
| «Se me va a perder el límite semanal» | Aviso «úsalo o piérdelo» cuando quedan menos de 6 h y has usado como mucho el 60 %. |

---

## 3. Privacidad: qué hace y qué no hace

**No lee, copia ni guarda contraseñas ni sesiones.**

- Cada cuenta inicia sesión **dentro de Claude Code o Codex**, con su flujo oficial, y la sesión la guarda la propia herramienta.
- Vértice solo **lee** lo que esas herramientas escriben para mostrarse: quién está conectado, los límites y el historial de consumo.
- **No llama a ningún servidor** de Anthropic, OpenAI ni Google. La única petición HTTP es a Antigravity, en tu propio equipo.
- Para saber si una cuenta de Claude tiene sesión, solo mira si existe `.credentials.json`; **nunca lo abre**.
- La copia en la nube **no contiene sesiones**.

**Por qué así:** las condiciones de Anthropic dicen que otras aplicaciones no pueden «recoger, guardar ni intermediar» credenciales o tokens de Claude.ai. Para Gemini, las condiciones de Google prohíben ir alternando cuentas para ampliar los límites, por eso solo se admite una.

---

## 4. Requisitos

**Para usarla**

- Windows 10 u 11 (WebView2 ya viene con Windows 11).
- VS Code, y Claude Code y/o Codex instalados.
- Opcional: Antigravity, para ver los datos de Gemini.

**Para compilarla**

- Rust con `rustup` y la toolchain **MSVC**.
- **Build Tools de Visual Studio** (compilador de C++ para Windows).
- **Node.js** 20 o posterior (las páginas son TypeScript compilado con Vite; `install.ps1` ejecuta `npm ci` la primera vez).

---

## 5. Compilar e instalar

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
6. Instala la [extensión de VS Code](#12-extensión-de-vs-code) en cada perfil.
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

### Ejecutar en desarrollo

```powershell
npm run tauri dev                  # servidor de Vite + la app; las páginas se recargan al guardar
npm run tauri dev -- -- --widget   # solo con el widget
```

### Pruebas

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

GitHub Actions (`.github/workflows/ci.yml`) los ejecuta todos en cada push a `main` y en cada pull request, comprueba que `ui/src/bindings.ts` esté al día y compila la versión release.

### El contrato entre páginas y Rust

Las páginas llaman al backend solo a través de `ui/src/bindings.ts`, **generado** a partir de los comandos y tipos de Rust con [tauri-specta](https://github.com/specta-rs/tauri-specta). Cada tipo que reciben las páginas (`AppState`, `View`, `BackupView`, `DiagItem`…) es un struct de Rust que deriva `specta::Type`, así que un cambio en un lado que el otro no siga no compila.

Después de cambiar un comando o uno de esos structs:

```powershell
npm run bindings     # = cargo test export_bindings: reescribe ui/src/bindings.ts
```

### Desinstalar

```powershell
.\uninstall.ps1               # quita app, accesos, inicio con Windows, menú del Explorador y extensión
.\uninstall.ps1 -DeleteData   # además borra la configuración (%APPDATA%\com.faro.ai-tokens)
.\uninstall.ps1 -Yes          # sin preguntar
```

> `uninstall.ps1` **nunca** toca las sesiones de tus cuentas (`%USERPROFILE%\.claude-cuentas`, `~/.claude`, `~/.codex`): son de Claude Code y Codex. Bórralas a mano si ya no las quieres.

---

## 6. Cómo iniciarlo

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

---

## 7. Primeros pasos

Mientras falte algo por configurar, **Inicio** muestra la **Guía de inicio** (se puede ocultar):

1. **Conectar una cuenta** → *Cuentas* › **+ Nueva cuenta** › **Conectar ↗** (ver [Cuentas](#10-cuentas)).
2. **Agregar un proyecto** → *Proyectos* › **+ Agregar carpeta** o **+ Workspace**, y elegir su cuenta.
3. **Usarlo** → **Abrir**, o **Ctrl+Alt+P** y escribir su nombre.

Para cambiar el idioma: *Ajustes* › *General y avisos* › **Idioma** (English / Español). Si no has elegido ninguno, Vértice sigue el idioma de Windows.

---

## 8. Cómo se usa

### Icono de la bandeja

- **Clic**: abre u oculta el panel.
- **Clic derecho**: cada cuenta con su límite de 5 h, **los últimos 5 proyectos abiertos** (un clic los abre con su cuenta), refrescar, reabrir proyectos con su cuenta, widget, iniciar con Windows y salir.
- **Color del punto** de la esquina, según el límite más alto (5 h o semanal) de todas las cuentas de Claude y Codex:

  | Punto | Límite más alto |
  |---|---|
  | 🟢 verde | menos de 70 % |
  | 🟠 ámbar | menos de 90 % |
  | 🔴 rojo | 90 % o más |
  | sin punto | no hay datos |

- **Cerrar el panel lo destruye** para liberar memoria; la app sigue en la bandeja. Para salir del todo: **Salir** en el menú de la bandeja.

### Atajos de teclado

| Atajo | Acción |
|---|---|
| **Ctrl+Alt+U** | Abrir/ocultar el panel. Si otro programa ya lo usa, la app funciona igual desde la bandeja. |
| **Ctrl+Alt+P** | Lanzador de proyectos (abajo). |

### Lanzador de proyectos (Ctrl+Alt+P)

Sale una cajita: escribe parte del nombre (valen letras sueltas en orden, p. ej. «fpr» → faro-project), muévete con **↑/↓** y pulsa **Enter** para abrirlo en VS Code con su cuenta. Los que más abres salen primero. **Esc** o un clic fuera la cierra.

### Widget flotante

Tarjeta pequeña siempre encima, semitransparente (60 %) y del todo visible al pasar el cursor. En una fila (Claude | Codex | Gemini) muestra por herramienta:

- el límite de 5 h y el semanal en barras (Gemini: la cuota del modelo más gastado);
- el tiempo hasta el reinicio;
- una mini gráfica de tokens (entrada + salida) de los últimos 14 días con el total de hoy.

Uso:

- **Arrastrar**: lo mueves donde quieras; recuerda la posición.
- **Doble clic**: abre el panel.
- **Clic derecho**: abrir panel, refrescar u ocultar.
- Mostrar/ocultar: *Widget flotante* en el menú de la bandeja, o el acceso **Vértice widget**.

### Notificaciones

Todas se activan o desactivan en **Ajustes**.

| Aviso | Cuándo sale |
|---|---|
| **Alertas de límite** (activadas por defecto) | Cuando el límite de 5 h o el semanal de una cuenta pasa del 80 % y del 95 % (con la proyección si la hay), y cuando ese límite se reinicia. Una vez por periodo, también tras reiniciar la app. |
| **Úsalo o piérdelo** | Cuando a un límite semanal le quedan menos de 6 h para reiniciarse y has usado como mucho el 60 %. Una vez por semana y cuenta. |
| **Resumen semanal** | El lunes desde las 8:00 (o la primera vez que se abre la app esa semana): tokens y costo estimado de la semana anterior por herramienta, cambio frente a la semana previa y proyecto principal. |

**Notificaciones con destino**: al hacer clic en un aviso mientras está en pantalla se abre el panel en la sección que toca (límites → Inicio, resumen semanal → Actividad, sesión → Cuentas). Windows no avisa a la app de los clics hechos después desde el Centro de notificaciones.

---

## 9. Secciones del panel

El menú lateral recuerda la última sección abierta. El panel está pensado para alguien sin conocimientos técnicos:

- cada sección tiene una frase que dice para qué sirve;
- los términos difíciles llevan un **«?»** que los explica al pasar el ratón;
- los datos avanzados (caché, tabla por modelo, ramas de git, archivos de instrucciones 📄, registro) solo aparecen con **Ajustes › Mostrar detalles técnicos**.

| Menú | Contenido |
|---|---|
| Inicio | Límites de cada cuenta y consumo de hoy y de la semana. |
| Actividad | Consumo por periodo, modelo, hora y proyecto. |
| Cuentas | Cuentas, sesiones, plan y veces que se llegó al tope. |
| Proyectos | Proyectos y la cuenta con la que se abre cada uno. |
| Ajustes | Idioma, avisos, accesos, copia de seguridad, diagnóstico… |

### Inicio

- **Conversaciones pesadas ahora** (solo si hay alguna): conversaciones de Claude Code y Codex activas en las últimas 6 h cuyo último mensaje llevó más de 150 mil tokens de contexto, con lo que cuesta cada mensaje nuevo (con caché, y si la caché expiró tras 5 min sin escribir). Es la señal para usar `/compact` o empezar otra conversación.
- **Una tarjeta por herramienta**: límites de **cada cuenta** y su reinicio, tokens y costo estimado de hoy y de 7 días, y la gráfica de 14 días.
- **Proyección**: bajo un límite sale «Al ritmo actual alcanzarás el 100 % en …» cuando, al ritmo medio desde que empezó ese periodo, se llegaría al 100 % antes del reinicio.

### Actividad

Filtros: periodo (**hoy / 7 / 30 / 90 días**) y **Todos / Sin caché**.

- **Totales por herramienta** con su costo y el **cambio** frente al periodo anterior del mismo largo (▲ más, ▼ menos).
- **Gráfica por día** y **tabla por modelo**, con costo y **Caché %** (parte de la entrada leída de la caché, que cuesta mucho menos; en ámbar si es menos de la mitad).
- **Horarios**: cuadrícula día de la semana × hora con los tokens del periodo y la franja más activa.
- **Por proyecto**: carpeta donde corrió cada conversación, la cuenta de esa carpeta, tokens, Caché %, cambio (periodos de hasta 30 días) y costo.
- **Conversaciones**: título (lo primero que pediste), proyecto, herramienta, última actividad, modelo principal, tokens y costo total.

### Cuentas

Tus cuentas (la de tu VS Code normal y las que crees), quién está conectado en Claude y en Codex, y sus límites. Gemini aparece aparte y de solo lectura. Bajo cada herramienta:

- **Plan**: pones lo que pagas al mes y se compara con lo que costaría el uso de los últimos 30 días a precio de API («4,1× de aprovechamiento»). El uso de un proyecto cuenta para la cuenta que lo abre (la normal si ninguna).
- **Topes**: cuántas veces llegó al 100 % (5 h o semanal) en 30 días, cuánto tiempo quedó parada, y el pico semanal de las últimas 4 semanas.
  - 3 topes o más → «tu plan se queda corto».
  - Sin topes y 3 semanas por debajo del 50 % → «un plan inferior podría bastar».
- **Sesión sin renovar**: si el archivo de sesión no cambia desde hace 30 días o más (solo se mira su fecha), avisa de que puede pedir entrar de nuevo.

### Proyectos

Carpetas y workspaces con la cuenta con la que se abren. Por cada uno:

- tokens y costo de los últimos 30 días (subcarpetas incluidas);
- si es un repositorio git: rama, archivos con cambios y commits sin subir (↑) o por bajar (↓);
- chip **📄**: cuántos tokens suman a cada mensaje los archivos de instrucciones del proyecto y cuánto es al mes con tus llamadas reales (a precio de lectura de caché). En ámbar si pasa de 10 mil tokens; el detalle, al pasar el ratón. Cuenta:
  - `CLAUDE.md` y `CLAUDE.local.md` de la carpeta y las superiores, `.claude/CLAUDE.md`, `.claude/rules/*.md`;
  - el `CLAUDE.md` de la cuenta y la memoria automática `MEMORY.md` (primeras 200 líneas);
  - para Codex, los `AGENTS.md` de la cuenta y del repositorio.

Al pulsar **Abrir**, si la cuenta no tiene sesión (o puede haber vencido), lo dice antes y ofrece **Conectar primero**. El lanzador y el menú del Explorador avisan igual.

La pestaña **Detectados** muestra carpetas donde trabajaste con Claude Code o Codex en los últimos 30 días que no están en la lista, para agregarlas con un clic (✕ deja de sugerirla).

### Ajustes

- **Idioma** (English / Español), iniciar con Windows, widget, tema.
- Alertas de límite y resumen semanal.
- Menú del Explorador, accesos del menú Inicio, atajos de teclado.
- Copia en la nube.
- **Comprobación del sistema** («Comprobar ahora»): VS Code, Claude Code y Codex instalados, PowerShell, carpeta de datos, historiales, Antigravity, sesión de cada cuenta, inicio con Windows, menú del Explorador, atajos y antigüedad de la tabla de precios, con cómo arreglar lo que falle.
- **Mostrar detalles técnicos**, registro y carpeta de datos.

---

## 10. Cuentas

Una cuenta es **un sitio donde Claude Code y Codex guardan su propia sesión**:

| Cuenta | Dónde guarda la sesión |
|---|---|
| **Tu VS Code normal** (se puede renombrar, p. ej. «PERSONAL») | `~/.claude` y `~/.codex`, lo de siempre. |
| **Cada cuenta nueva** | `%USERPROFILE%\.claude-cuentas\<id>\claude` y/o `...\codex`. |

Para cada herramienta de una cuenta nueva eliges **Sesión independiente** o **Compartir con tu VS Code normal** (p. ej. Claude propio para el trabajo y el mismo Codex para todo).

### Crear una cuenta

1. **+ Nueva cuenta** → nombre y qué herramientas tienen sesión propia.
2. **Conectar ↗** → se abre una ventana vacía de VS Code con esa cuenta. Entra una vez en Claude Code (y en Codex si es propia) con su inicio de sesión normal.
3. Listo: Claude Code y Codex guardan y renuevan esa sesión en su carpeta. No hay que volver a iniciarla.

### Quitar una cuenta

Con **✕**. Sus proyectos pasan a la cuenta normal. Su carpeta de sesión **se queda en el disco** (bórrala a mano si quieres).

### Notas

- No existe «cambiar de cuenta»: cada proyecto se abre directamente con la suya, y se pueden tener varias abiertas a la vez.
- **Gemini: una sola cuenta**, la que tenga iniciada Antigravity.

---

## 11. Proyectos (carpetas)

Cada carpeta o workspace que agregues se abre en VS Code con la cuenta que elijas.

### Agregar y gestionar

- **+ Agregar carpeta** / **+ Workspace**: eliges la cuenta y luego la carpeta o el `.code-workspace` (puedes marcar varios).
- En cada fila: cambiar la cuenta, **Abrir**, o quitarla con **✕** (no borra nada del disco).
- La lista es un **árbol**: las carpetas padre comunes se agrupan (p. ej. `C:\proyectos` › `cicsa` › sam) y cada grupo se pliega con un clic.

### Cómo se abre

- Siempre en **tu mismo VS Code** (extensiones, ajustes e historial de siempre), en una ventana nueva.
- Solo esa ventana recibe `CLAUDE_CONFIG_DIR` / `CODEX_HOME` con la carpeta de la cuenta: VS Code pasa el entorno de la línea de comandos solo a la ventana que abre.
- Si la carpeta ya está abierta en otra ventana, **Abrir** la trae al frente o pregunta si reabrirla.
- **Perfil de VS Code**: una carpeta ya abierta antes conserva su perfil. Una carpeta nueva, o la ventana para iniciar sesión, recibe `--profile` con el perfil que más usas, para no abrirse con el predeterminado (con otras extensiones, p. ej. sin Codex).
- No se usa `--user-data-dir`: esa instancia aparte no conoce tus perfiles y llegó a borrar del disco extensiones que solo usaba tu perfil.

### Al reiniciar VS Code

Las ventanas que VS Code restaura vuelven **sin** las variables de la cuenta. **⟳ Sincronizar ventanas** (en Proyectos o en el menú de la bandeja) revisa las carpetas con cuenta propia y cierra y vuelve a abrir solo las que están abiertas sin ella (`open.ps1 -Reopen`, sin preguntar; sale con código 10 si reabrió). La [extensión de VS Code](#12-extensión-de-vs-code) también lo hace sola.

### Abrir sin entrar al panel

Los dos se activan solos la primera vez y se quitan en Ajustes.

- **Menú del Explorador**: clic derecho en una carpeta, dentro de una carpeta o en un `.code-workspace` → **Abrir en VS Code con su cuenta**. En Windows 11 está en «Mostrar más opciones» (o Mayús + clic derecho). En los `.code-workspace` también sale en el menú corto: **Abrir con → VS Code con su cuenta**.
  - Una opción en el primer nivel del menú de Windows 11 exigiría instalar la app como paquete MSIX, así que no se usa.
  - Claves del registro: `HKCU\Software\Classes\…\shell\VerticeVSCode` y `HKCU\Software\Classes\Vertice.VSCodeAccount`.
- **Menú Inicio** → carpeta **VS Code (Vértice)**, con un acceso por proyecto: escribe su nombre en Inicio y pulsa Enter.

Ambos ejecutan `vertice.exe --open <ruta>`. Una subcarpeta usa la cuenta de la carpeta agregada que la contiene; una carpeta fuera de la lista se abre normal. Si la app está en la bandeja lo hace ella; si no, se abre, lanza VS Code y se cierra.

---

## 12. Extensión de VS Code

**Problema:** una ventana abierta **desde dentro de VS Code** (Archivo › Abrir reciente, arrastrar una carpeta…) hereda el entorno de la ventana desde la que se abrió, así que Claude Code y Codex usarían la cuenta equivocada.

**Solución:** `install.ps1` instala una pequeña extensión (`vscode/`), en el perfil predeterminado y en cada perfil tuyo, que lo corrige sola, sin clics:

- Arranca antes que Claude Code y Codex y, si el proyecto es de otra cuenta, pone `CLAUDE_CONFIG_DIR` / `CODEX_HOME` de la suya en el proceso de extensiones de esa ventana y en sus terminales nuevas.
- Si Claude Code o Codex ya estaban en marcha (un panel restaurado), Vértice reabre la ventana con su cuenta sin preguntar (`vertice.exe --reopen <ruta>` → `open.ps1 -Force`).
- Muestra en la **barra de estado** la cuenta de la ventana.
- Comando: **Vértice: reabrir este proyecto con su cuenta**.
- Sigue el idioma de Vértice (o el de VS Code si Vértice no tiene uno guardado).

Solo lee `folders.json` y `settings.json` de Vértice. Para reinstalarla sola:

```powershell
.\vscode\install-extension.ps1
```

---

## 13. Copia de la configuración en la nube

**Ajustes → Copia de seguridad.**

Vértice detecta las carpetas que sincronizan **OneDrive**, **Google Drive para escritorio**, **Dropbox** e **iCloud Drive** (o eliges otra) y guarda `<carpeta>\Vertice\vertice-<equipo>.json`. La app de la nube se encarga de subirlo.

| | |
|---|---|
| **Contiene** | Cuentas (nombre y qué herramientas tienen sesión propia), proyectos con su cuenta, precio del plan e interruptores de avisos. |
| **No contiene** | Sesiones. Tras restaurar, cada cuenta con sesión propia pulsa «Conectar» una vez. |
| **Copia automática** | Con cada cambio de cuentas o proyectos (se comprueba cada 20 s). También «Guardar copia ahora». |
| **Restaurar** | Desde las copias de esa carpeta (una por equipo) o desde un archivo. La configuración anterior queda en `folders.json.bak`. |

**Por qué no con una API key:** Google Drive y OneDrive exigen un inicio de sesión OAuth y una app registrada; Vértice tendría que guardar ese acceso y llamar a sus servidores, justo lo que no hace. Sus apps de escritorio ya hacen ese trabajo.

---

## 14. De dónde salen los datos

| | Tokens consumidos | Límites | Quién está conectado |
|---|---|---|---|
| **Claude** | `~/.claude/projects/**/*.jsonl` (y los de cada `~/.claude-cuentas/*/claude`) | `cachedUsageUtilization` que Claude Code guarda en su `.claude.json` | `oauthAccount` en ese mismo `.claude.json` |
| **Codex** | `~/.codex/sessions` y `archived_sessions` (también en `~/.claude-cuentas/*/codex`) | `rate_limits` que Codex anota en esas sesiones | correo y plan dentro de `auth.json` (se leen para mostrarlos; no se guardan) |
| **Gemini** | Bases SQLite de conversaciones de Antigravity | Servidor local de Antigravity (`GetUserStatus`), solo con Antigravity abierto | lo mismo |

A tener en cuenta:

- **Los límites son los últimos que dejó la herramienta**: se actualizan cada vez que la usas con esa cuenta. Si el dato es viejo, el panel dice «leído hace …»; si ya pasó la hora de reinicio, muestra 0 %.
- **Gemini, cifras aproximadas**: Antigravity guarda el uso en un formato interno sin documentar. Se leen los contadores de cada llamada; la fecha sale de los pasos de la conversación. Gemini no indica el proyecto.
- **«Todos» y «Sin caché»**: «Todos» suma entrada + salida + caché; «Sin caché» solo entrada y salida. Las lecturas de caché son la mayor parte del volumen y cuestan mucho menos.
- **Por proyecto**: Claude Code anota la carpeta (`cwd`) en cada línea del historial y Codex en `session_meta`. Se guardan los últimos 90 días.
- **Formato desconocido**: si una herramienta cambia cómo escribe su historial o sus límites, la tarjeta lo dice en vez de mostrar 0, hasta que se vuelva a entender.

**Frecuencia de actualización:** archivos de Claude/Codex cada 20 s (solo se redibuja si algo cambió), historial cada 2 min, cuota de Gemini cada 3 min.

---

## 15. Costo estimado

La tabla de precios está en `src-tauri/prices.json` (va dentro de la app; el resumen semanal la usa vía `src-tauri/src/pricing.rs` y el panel la recibe dentro del estado, ver `ui/src/lib/pricing.ts`): precio de lista de la API en USD por millón de tokens (entrada, salida, lectura y escritura de caché) por modelo, al 15/12/2026.

> Es lo que costarían esos tokens **por la API**. Con una suscripción (Max, Plus, Pro…) no se paga por token: es una referencia para comparar.

- **Claude**: tabla de modelos de Anthropic; escritura de caché = 1,25 × entrada.
- **Codex (GPT-6.x) y Gemini**: páginas de precios de OpenAI y Google; no cobran la escritura de caché.
- Los modelos sin precio público (p. ej. `codex-auto-review`, `gemini-pro-default`) salen con «—» y no suman. Un `*` junto al costo indica que hay tokens sin precio.
- ⚠️ **Gemini 3.x Flash duplica su precio el 1/1/2027**: hay que actualizar la tabla entonces.

---

## 16. Archivos que guarda la app

Carpeta de datos: `%APPDATA%\com.faro.ai-tokens\`

| Archivo | Contenido |
|---|---|
| `settings.json` | Idioma de la interfaz. |
| `folders.json` | Cuentas (nombre, qué herramientas tienen sesión propia, precio del plan) y proyectos. |
| `usage-cache.json` | Caché incremental del historial. Si lo borras, se reconstruye. |
| `widget.json` | Posición y estado del widget. |
| `alerts.json` | Si los avisos y el resumen semanal están activos y cuáles ya se mostraron. |
| `backup.json` | Carpeta de la copia en la nube y si es automática. |
| `limit-hits.json` | Veces que cada límite llegó al 100 % y pico semanal (90 días). |
| `recent.json` | Últimos proyectos abiertos (menú de la bandeja). |
| `windows.json` | Con qué cuenta se abrió cada ventana de VS Code (lo escribe `open.ps1`). |
| `vertice.log` | Registro (pasado 1 MB se renombra a `vertice.log.1`). |
| `open.ps1` | Copia del lanzador incluido en el `.exe`. |

Los archivos de antes de la 2.1 (`avisos.json`, `topes.json`, `recientes.json`, `respaldo.json`, `ventanas.json`, `folders.json.antes`) se renombran solos al primer arranque.

Otras rutas:

| Ruta | Qué es |
|---|---|
| `%LOCALAPPDATA%\Programs\Vertice\vertice.exe` | La app instalada. |
| `%LOCALAPPDATA%\com.faro.ai-tokens\` | Datos del navegador interno (WebView2). |
| `%USERPROFILE%\.claude-cuentas\` | Sesiones de las cuentas nuevas (son de Claude Code y Codex, no de Vértice). |

---

## 17. Estructura del código

```
vertice-myaa/
├─ install.ps1             compila, instala, crea accesos e instala la extensión
├─ uninstall.ps1           quita todo (con -DeleteData, también la configuración)
├─ package.json            herramientas de Node: Vite, TypeScript, ESLint, Prettier, Vitest, CLI de Tauri
├─ vite.config.ts          una entrada por ventana; compila a dist/ (va dentro del .exe)
├─ tsconfig.json           TypeScript estricto para ui/src
├─ eslint.config.js        reglas de ESLint con tipos
├─ .github/workflows/      CI: comprobaciones de páginas y app
├─ ui/                     las tres ventanas
│  ├─ index.html           panel        ┐ los textos fijos son claves data-i18n
│  ├─ widget.html          widget       │ que se llenan desde los catálogos
│  ├─ launcher.html        lanzador     ┘ (Ctrl+Alt+P)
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
│     │  └─ fuzzy.ts       búsqueda del lanzador
│     ├─ panel/
│     │  ├─ main.ts        navegación, eventos, diálogos y conexión con el backend
│     │  ├─ state.ts       estado de la página y utilidades de HTML compartidas
│     │  ├─ charts.ts      gráficos SVG y mapa de calor
│     │  └─ views/         summary, usage, accounts, folders, settings
│     ├─ widget/main.ts    widget flotante
│     ├─ launcher/main.ts  lanzador de proyectos
│     └─ **/*.test.ts      pruebas de Vitest
├─ src-tauri/
│  ├─ open.ps1             abre VS Code con una cuenta (va dentro del .exe)
│  ├─ prices.json          tabla de precios (va dentro del .exe)
│  ├─ tauri.conf.json      configuración de Tauri (servidor de desarrollo, dist/, CSP)
│  └─ src/
│     ├─ main.rs, lib.rs   arranque: plugins, bandeja, atajos, argumentos, sondeo; builder de tauri-specta
│     ├─ engine.rs         estado compartido (AppState) y actualizaciones; el evento "state"
│     ├─ commands.rs       comandos que llaman las páginas (lo lento fuera del hilo principal)
│     ├─ i18n.rs           idioma de la interfaz en el lado de Rust
│     ├─ accounts.rs       quién tiene sesión y límites de Claude/Codex
│     ├─ providers/        tipos de límite y cuota de Gemini (servidor local de Antigravity)
│     ├─ usage.rs          lectores incrementales de los tres historiales (+ protobuf/SQLite)
│     ├─ folders.rs        cuentas, proyectos → cuenta, estado de git
│     ├─ shell.rs          menú del Explorador y accesos del menú Inicio (--open)
│     ├─ ui.rs, tray.rs    ventanas (panel bajo demanda, widget, lanzador), bandeja e icono; el evento "goto"
│     ├─ notify.rs         avisos de límite, «úsalo o piérdelo» y resumen semanal
│     ├─ pricing.rs        costo estimado (lee prices.json)
│     ├─ backup.rs         copia de la configuración a una carpeta en la nube
│     ├─ limits.rs         historial de topes y picos semanales
│     ├─ diag.rs           comprobación del sistema en Ajustes
│     ├─ win.rs            el único código unsafe: procesos y registro de Windows
│     └─ autostart.rs, paths.rs, util.rs
└─ vscode/                 extensión de VS Code (extension.js, package.nls*.json, install-extension.ps1)
```

---

## 18. Idiomas (i18n)

Todo el código, los scripts, los nombres de archivo y el registro están en inglés. La **interfaz** (panel, widget, lanzador, menú de la bandeja, notificaciones, diálogos y la extensión de VS Code) está en **inglés y español**.

- La elección la guarda el backend en `settings.json`, así que la bandeja y las notificaciones también la siguen. Si no hay ninguna guardada, decide el idioma de Windows.
- **Rust**: `i18n::tr("English", "Español")`, o `if i18n::es() { … } else { … }` para textos con argumentos.
- **Páginas**: un catálogo por idioma, `ui/src/lib/i18n/en.ts` y `es.ts`. `es.ts` tiene el tipo `Messages` (la forma de `en.ts`), así que un texto que falta o sobra, o una función con otros argumentos, no compila. Los scripts leen `t.seccion.texto` (o llaman a `t.seccion.texto(n)` para textos con valores); el HTML marca los elementos con `data-i18n="seccion.texto"` (HTML interior) o `data-i18n-title` / `data-i18n-aria-label` / `data-i18n-help` / `data-i18n-placeholder`. Una prueba comprueba que cada clave del HTML exista en los dos catálogos.
- **Lanzador de PowerShell**: recibe `-Lang en|es` para sus diálogos.
- **Extensión de VS Code**: `package.nls.json` / `package.nls.es.json` para su manifiesto, `L()` en `extension.js`.

Añadir un idioma a las páginas: copia `es.ts`, tradúcelo y agrégalo a `CATALOGS` en `ui/src/lib/i18n.ts` (el lado de Rust, el lanzador y la extensión siguen usando pares inglés/español).

---

## 19. Rendimiento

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
- la única petición HTTP (a Antigravity, en tu equipo) usa el TLS de Windows.

---

## 20. Solución de problemas

**Primero:** Ajustes › Sistema y privacidad › **Comprobar ahora**. Revisa todo lo necesario y dice cómo arreglar lo que falle.

| Síntoma | Qué hacer |
|---|---|
| Un proyecto se abrió con la cuenta equivocada (p. ej. tras reiniciar VS Code) | **⟳ Sincronizar ventanas** en Proyectos o en el menú de la bandeja. |
| Los límites no cambian | Son los últimos que dejó la herramienta: se actualizan al usarla con esa cuenta. Mira el «leído hace …». |
| Gemini sin límites | Abre Antigravity: sus límites solo se leen con él abierto. |
| Una tarjeta dice «formato no reconocido» | La herramienta cambió su formato; hay que actualizar el lector en `usage.rs` / `accounts.rs`. |
| Ctrl+Alt+U o Ctrl+Alt+P no hacen nada | Otro programa usa ese atajo. La app sigue funcionando desde la bandeja. |
| Una cuenta pide entrar de nuevo | **Conectar ↗** en Cuentas. |
| Los totales parecen incorrectos | Borra `usage-cache.json` en la carpeta de datos; se reconstruye solo. |
| La interfaz sale en otro idioma | Ajustes › General y avisos › Idioma. |

**Registro:** `vertice.log` en la carpeta de datos (arranque, errores al leer historiales o Antigravity, aperturas de VS Code fallidas, reaperturas, copias, restauraciones y avisos). En Ajustes: **Ver registro** y **Abrir carpeta de datos**.

---

## 21. Cambios importantes

- **2.1.0 — páginas en TypeScript y contrato con tipos**: las páginas son módulos ES de TypeScript estricto compilados con Vite (sin objetos globales `window.*`); los comandos, los eventos y cada tipo que intercambian se generan desde Rust con tauri-specta; los textos están en catálogos por idioma con tipos; ESLint, Prettier, Vitest, clippy, rustfmt y un workflow de GitHub Actions comprueban cada cambio. Compilar requiere Node.js.
- **2.1.0 — código en inglés e interfaz bilingüe**: código, comentarios, scripts (`install.ps1`, `uninstall.ps1`, `open.ps1`, `install-extension.ps1`), archivos de datos y registro en inglés; interfaz en inglés y español con selector en Ajustes. Los archivos de datos y las claves del registro de versiones anteriores se migran solos al primer arranque.
- **Antes se llamaba «AI Tokens»** y estaba hecha con Electron. El instalador quita sus accesos y su carpeta; los datos siguen en `%APPDATA%\com.faro.ai-tokens\`.
- **15/12/2026 — sin copias de sesiones**: las versiones anteriores guardaban copias de las sesiones para cambiar de cuenta. Ya no; esas copias (`accounts.dat` y las de Codex dentro de `.claude-cuentas`) se borraron. Ahora cada proyecto se abre con su cuenta.
- **15/12/2026 — sin `--user-data-dir`**: esa instancia aparte de VS Code borró extensiones que solo usaba el perfil del usuario. Se reinstalaron con `code --profile <perfil> --install-extension`, y ahora Vértice usa siempre el mismo VS Code.
