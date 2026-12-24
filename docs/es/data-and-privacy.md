# Datos y privacidad

[Vértice](../../README.es.md) · [Documentación](README.md) · [English](../en/data-and-privacy.md)

## Privacidad: qué hace y qué no hace

**No pide, copia ni guarda contraseñas, claves ni sesiones.** Del archivo de sesión de Codex (`auth.json`) solo toma el correo, el plan y si hay una clave de API, para mostrarlos; el de Claude nunca se abre.

- Cada cuenta inicia sesión **dentro de Claude Code o Codex**, con su flujo oficial, y la sesión la guarda la propia herramienta.
- Vértice solo **lee** lo que esas herramientas escriben para mostrarse: quién está conectado, los límites y el historial de consumo.
- **No llama a ningún servidor** de Anthropic, OpenAI ni Google. Por su cuenta solo hace dos peticiones: a Antigravity, en tu propio equipo, y a GitHub, por las versiones nuevas.
- **Versiones nuevas**: una vez al día pregunta a GitHub cuál es la última versión de Vértice (`api.github.com/repos/asanchezx96/vertice-myaa/releases/latest`). No envía nada tuyo, de tus cuentas ni de tus proyectos; GitHub ve tu dirección IP, como al abrir cualquiera de sus páginas. No descarga ni instala nada. Se apaga en **Ajustes › Sistema y privacidad**.
- El **chat** ejecuta Claude Code, Codex o Antigravity tal como están instalados, con la sesión que ya tienen: es la herramienta la que envía a su proveedor tu mensaje y lo que lea de tus proyectos, igual que si la usaras en una terminal. Solo se ejecuta cuando envías un mensaje y a la hora de lo que tú hayas programado.
- **Con cada mensaje va lo que hace falta para entenderlo**: los últimos mensajes, la respuesta que tengas fijada arriba, los nombres y carpetas de tus proyectos, la lista de tus notas y el texto de las que tienen que ver, y las características del equipo (procesador, memoria y tarjeta gráfica). Si nombras un proyecto, también la lista de sus archivos y sus últimos commits; si preguntas por los agentes, qué están haciendo en todos tus proyectos; si preguntas qué quedó a medias, el estado de git de cada uno; si preguntas qué hiciste, tus commits de esos días y lo que les pediste a los agentes, resumido; y si preguntas por el equipo (un puerto, Docker, quién usó un programa), los programas que tienen puertos abiertos con su carpeta y su comando, los contenedores y los comandos de tus agentes que lo usaron, de todos tus proyectos. Va también tu agenda: los recordatorios y las tareas programadas. **Todo eso llega al proveedor del agente que elegiste**; en las notas, en lo que pediste a los agentes y en los comandos, los valores que parecen contraseñas o claves se tapan antes, aunque uno escrito de una forma poco común puede no reconocerse. Con una empresa o grupo elegido arriba, solo van sus proyectos, sus notas y las que están sueltas en la carpeta principal, salvo lo que preguntes del equipo. Sin una carpeta de notas elegida, no se envía ninguna. Abrir o editar una nota en la ventana no envía nada.
- **Lo que el agente puede hacer desde el chat lo decides tú** con el modo, y no depende de que el modelo obedezca, sino de los permisos de cada herramienta:
  - En **Solo leer** no puede escribir archivos: Claude Code se ejecuta con `--restricted` y solo con herramientas de lectura y búsqueda; Codex, con su sandbox de solo lectura; Antigravity, con reglas que deniegan escribir y ejecutar comandos. Contestar las preguntas del final, acomodar una grabación y las tareas programadas van siempre así.
  - En **Preguntar** y **Aceptar ediciones**, la herramienta se detiene y espera tu respuesta. Claude Code sigue con `--restricted`, así que no usa los permisos que tengas dados en su configuración; Codex sigue en su sandbox de solo lectura y solo sale de él con lo que permitas; a Antigravity, que podría tener permitido editar sin preguntar, se le obliga con un *hook* en la carpeta del chat, sin tocar tu configuración, y si aun así hace algo sin pedirlo, Vértice detiene la respuesta y te lo dice.
  - En **Automático** decide la herramienta con su propio criterio: el modo automático de Claude Code y el de Antigravity, y el revisor automático de Codex.
  - Lo que hace un comando que permitiste **no se puede deshacer desde Vértice**, y lo que muestre su salida llega al proveedor del agente, como cualquier archivo que lea.
- Las **notas** no las escribe el agente: responde con una lista de cambios; Vértice los comprueba, solo escribe dentro de la carpeta que elegiste y puede deshacerlos.
- La conversación y lo necesario para deshacer se guardan en `chat.json`, en la carpeta de datos, y **no entran en la copia en la nube**. A Claude Code y Codex se les pide que no guarden la suya; Antigravity guarda su propio historial.
- Las **imágenes** que pegas en el chat se guardan en `chat-images`, en la carpeta de datos, y se envían al proveedor del agente que elegiste, que también puede volver a mirar las de los últimos mensajes. Se borran al vaciar la conversación y no entran en la copia en la nube.
- Las **grabaciones** se transcriben en el equipo y el audio no se envía a ningún sitio; el texto que sale de ellas sí se envía al agente para acomodarlo. Con qué transcribirlas ([faster-whisper](https://github.com/SYSTRAN/faster-whisper)) solo se instala si lo pides, en **Ajustes › Chat**: se descarga de PyPI y Hugging Face en `%LOCALAPPDATA%\com.faro.ai-tokens\speech` y se quita desde el mismo sitio. Si falta Python, se instala con winget.
- Lo que **dictas** se transcribe en el equipo con ese mismo programa; el audio pasa por un archivo temporal que se borra en cuanto termina. El micrófono solo se usa mientras dictas.
- Los **recordatorios** y las tareas programadas se guardan en `agenda.json`, en la carpeta de datos, y no entran en la copia en la nube.
- Para los **avisos de agentes**, Vértice lee en segundo plano el final de las conversaciones recientes de Claude Code y Codex: solo mira si el turno terminó o espera algo, no guarda ni envía nada y se apaga en **Ajustes**.
- Para los **avisos de proyectos** usa `git` en las carpetas que agregaste, sin cambiar nada. Si acabas de subir algo a GitHub y tienes instalado su programa `gh`, le pregunta a él por las revisiones de ese commit: es `gh` quien se conecta, con la sesión que ya tiene, y Vértice no la ve. También se apaga en **Ajustes**.
- Para saber si una cuenta de Claude tiene sesión, solo mira si existe `.credentials.json`; **nunca lo abre**.
- **Claves de API**: Vértice solo mira si hay una, en las variables de Windows, en el `settings.json` de la cuenta o en el `auth.json` de Codex. No la guarda, no la muestra ni la pone en la copia de seguridad. Si algo apunta a una clave, o no hay un plan, le pregunta al propio Claude Code cómo está conectado (`claude auth status`). **Tengo una clave de API** abre el `settings.json` de esa cuenta en el Bloc de notas: la clave la escribes tú ahí y Claude Code la toma de ese archivo.
- La copia en la nube **no contiene sesiones**.
- La sección **Agentes** muestra el **contenido de las conversaciones** (lo que se pidió, las respuestas, los comandos y sus salidas, las imágenes). Lo lee de los historiales del equipo **solo mientras esa sección está abierta** (aparte de los avisos y de lo que preguntes en el chat, que se explican arriba), lo tiene en memoria para dibujarlo y lo suelta al cerrarla: **no lo guarda, no lo envía a ningún sitio y no entra en la copia en la nube**. No abre credenciales ni se conecta a las herramientas: lee los mismos archivos de los que ya saca el consumo.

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
| `chat.json`, `chat-images\` | Conversación del chat y sus imágenes. |
| `agenda.json` | Recordatorios y tareas programadas. |
| `watch.json` | De qué proyectos a medias y revisiones de GitHub ya se avisó. |
| `chat-usage.json` | Tokens gastados en el chat, por día y modelo. No se puede reconstruir: si lo borras, ese total empieza de cero. |
| `widget.json` | Posición y estado del widget. |
| `alerts.json` | Qué avisos están activos y cuáles ya se mostraron. |
| `updates.json` | Cuándo se buscó por última vez una versión nueva, cuál hay y si eso está apagado. |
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
