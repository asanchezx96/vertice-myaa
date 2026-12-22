# Datos y privacidad

[Vértice](../../README.es.md) · [Documentación](README.md) · [English](../en/data-and-privacy.md)

## Privacidad: qué hace y qué no hace

**No lee, copia ni guarda contraseñas ni sesiones.**

- Cada cuenta inicia sesión **dentro de Claude Code o Codex**, con su flujo oficial, y la sesión la guarda la propia herramienta.
- Vértice solo **lee** lo que esas herramientas escriben para mostrarse: quién está conectado, los límites y el historial de consumo.
- **No llama a ningún servidor** de Anthropic, OpenAI ni Google. La única petición HTTP es a Antigravity, en tu propio equipo.
- El **chat** ejecuta Claude Code, Codex o Antigravity tal como están instalados, con la sesión que ya tienen: es la herramienta la que envía a su proveedor tu pregunta y lo que lea del proyecto, igual que si la usaras en una terminal. Solo se ejecuta cuando envías una pregunta. Las conversaciones se guardan en `chats.json`, en la carpeta de datos, y **no entran en la copia en la nube**; la herramienta guarda además su propio historial.
- En el chat **ningún agente puede escribir archivos**, y no depende de que el modelo obedezca: Claude Code se ejecuta con `--restricted` y solo con herramientas de lectura y búsqueda; Codex, con su sandbox de solo lectura; Antigravity, con reglas que deniegan escribir y ejecutar comandos.
- Para saber si una cuenta de Claude tiene sesión, solo mira si existe `.credentials.json`; **nunca lo abre**.
- La copia en la nube **no contiene sesiones**.
- La sección **Agentes** muestra el **contenido de las conversaciones** (lo que se pidió, las respuestas, los comandos y sus salidas, las imágenes). Lo lee de los historiales del equipo **solo mientras esa sección está abierta**, lo tiene en memoria para dibujarlo y lo suelta al cerrarla: **no lo guarda, no lo envía a ningún sitio y no entra en la copia en la nube**. No abre credenciales ni se conecta a las herramientas: lee los mismos archivos de los que ya saca el consumo.

**Por qué así:** las condiciones de Anthropic dicen que otras aplicaciones no pueden «recoger, guardar ni intermediar» credenciales o tokens de Claude.ai. Para Gemini, las condiciones de Google prohíben ir alternando cuentas para ampliar los límites, por eso solo se admite una.

## Copia de la configuración en la nube

**Ajustes → Copia de seguridad.**

Vértice detecta las carpetas que sincronizan **OneDrive**, **Google Drive para escritorio**, **Dropbox** e **iCloud Drive** (o eliges otra) y guarda `<carpeta>\Vertice\vertice-<equipo>.json`. La app de la nube se encarga de subirlo.

| | |
|---|---|
| **Contiene** | Cuentas (nombre y qué herramientas tienen sesión propia), proyectos con su cuenta, precio del plan e interruptores de avisos. |
| **No contiene** | Sesiones. Tras restaurar, cada cuenta con sesión propia pulsa «Conectar» una vez. |
| **Copia automática** | Con cada cambio de cuentas o proyectos (se comprueba cada 20 s). También «Guardar copia ahora». |
| **Restaurar** | Desde las copias de esa carpeta (una por equipo) o desde un archivo. La configuración anterior queda en `folders.json.bak`. |

**Por qué no con una API key:** Google Drive y OneDrive exigen un inicio de sesión OAuth y una app registrada; Vértice tendría que guardar ese acceso y llamar a sus servidores, justo lo que no hace. Sus apps de escritorio ya hacen ese trabajo.

## De dónde salen los datos

| | Tokens consumidos | Límites | Quién está conectado |
|---|---|---|---|
| **Claude** | `~/.claude/projects/**/*.jsonl` (y los de cada `~/.claude-cuentas/*/claude`) | `cachedUsageUtilization` que Claude Code guarda en su `.claude.json` | `oauthAccount` en ese mismo `.claude.json` |
| **Codex** | `~/.codex/sessions` y `archived_sessions` (también en `~/.claude-cuentas/*/codex`) | `rate_limits` que Codex anota en esas sesiones | correo y plan dentro de `auth.json` (se leen para mostrarlos; no se guardan) |
| **Gemini** | Bases SQLite de conversaciones de Antigravity | Servidor local de Antigravity (`GetUserStatus`), solo con Antigravity abierto | lo mismo |

La sección **Agentes** lee además, de esos mismos historiales, el texto de cada paso:

| | Conversación |
|---|---|
| **Claude Code** | `~/.claude/projects/<proyecto>/<sesión>.jsonl` (y los de cada cuenta) |
| **Codex** | `~/.codex/sessions/AAAA/MM/DD/rollout-*.jsonl` (y los de cada cuenta) |
| **Antigravity** | `~/.gemini/antigravity/brain/<id>/.system_generated/logs/transcript.jsonl` y lo mismo en `antigravity-cli` |

Solo las conversaciones con actividad en el periodo elegido (hasta 24 h) y, de cada una, lo más reciente; el razonamiento que la herramienta guarda cifrado o no guarda no se muestra.

A tener en cuenta:

- **Los límites son los últimos que dejó la herramienta**: se actualizan cada vez que la usas con esa cuenta. Si el dato es viejo, el panel dice «leído hace …»; si ya pasó la hora de reinicio, muestra 0 %.
- **Gemini, cifras aproximadas**: Antigravity guarda el uso en un formato interno sin documentar. Se leen los contadores de cada llamada; la fecha sale de los pasos de la conversación. Gemini no indica el proyecto.
- **«Todos» y «Sin caché»**: «Todos» suma entrada + salida + caché; «Sin caché» solo entrada y salida. Las lecturas de caché son la mayor parte del volumen y cuestan mucho menos.
- **Por proyecto**: Claude Code anota la carpeta (`cwd`) en cada línea del historial y Codex en `session_meta`. Se guardan los últimos 90 días.
- **Formato desconocido**: si una herramienta cambia cómo escribe su historial o sus límites, la tarjeta lo dice en vez de mostrar 0, hasta que se vuelva a entender.

**Frecuencia de actualización:** archivos de Claude/Codex cada 20 s (solo se redibuja si algo cambió), historial cada 2 min, cuota de Gemini cada 3 min.

## Costo estimado

La tabla de precios está en `src-tauri/prices.json` (va dentro de la app; el resumen semanal la usa vía `src-tauri/src/pricing.rs` y el panel la recibe dentro del estado, ver `ui/src/lib/pricing.ts`): precio de lista de la API en USD por millón de tokens (entrada, salida, lectura y escritura de caché) por modelo, al 15/12/2026.

> Es lo que costarían esos tokens **por la API**. Con una suscripción (Max, Plus, Pro…) no se paga por token: es una referencia para comparar.

- **Claude**: tabla de modelos de Anthropic; escritura de caché = 1,25 × entrada.
- **Codex (GPT-6.x) y Gemini**: páginas de precios de OpenAI y Google; no cobran la escritura de caché.
- Los modelos sin precio público (p. ej. `codex-auto-review`, `gemini-pro-default`) salen con «—» y no suman. Un `*` junto al costo indica que hay tokens sin precio.
- ⚠️ **Gemini 3.x Flash duplica su precio el 1/1/2027**: hay que actualizar la tabla entonces.

## Archivos que guarda la app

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
