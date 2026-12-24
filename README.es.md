# Vértice

[English](README.md) · **Español**

Vértice es una aplicación para la bandeja de Windows, hecha para quienes programan con IA. Mantiene **varias cuentas de Claude Code y Codex activas al mismo tiempo**, abre cada proyecto con la suya, muestra cuánto queda de cada límite y tiene un **chat que responde sobre tus proyectos y actúa en ellos con tu permiso**. También lee el uso de la **cuenta de Gemini en Antigravity**.

![Inicio de Vértice: los límites de cada cuenta y la actividad de los últimos 14 días](docs/images/es/home.png)

*Todas las capturas usan cuentas, proyectos y datos inventados.*

**Contenido:** [Cuentas](#varias-cuentas-al-mismo-tiempo) · [Proyectos](#cada-proyecto-con-su-cuenta) · [Límites y uso](#límites-uso-y-costo) · [Agentes](#mira-qué-hacen-tus-agentes) · [Chat](#un-chat-que-conoce-tus-proyectos) · [Notas y recordatorios](#notas-y-recordatorios) · [Widget](#todo-a-la-vista) · [Privacidad](#privacidad) · [Instalar](#instalar)

## Características clave

### Varias cuentas al mismo tiempo

Mantén abiertas tus sesiones de trabajo y personal en ventanas distintas, sin volver a iniciar sesión al pasar de un proyecto a otro. En cada cuenta eliges si Claude Code y Codex tienen su propia sesión o comparten la de siempre.

También funciona con una **clave de API**: en ese caso no hay límites de plan, así que muestra lo que gastas. Y te advierte si se está cobrando una clave en vez de usar el plan que pagas.

Además, compara lo que pagas al mes con lo que costaría ese uso por API y te dice cuántas veces llegaste a un límite.

![Cuentas: plan, límites y aprovechamiento de cada una](docs/images/es/accounts.png)

### Cada proyecto con su cuenta

Asigna una cuenta a cada carpeta o espacio de trabajo y ábrelo con un clic, en VS Code o en una terminal. Agrupa tus proyectos por categoría, marca tus favoritos o agrega los que Vértice detecta por tu actividad.

![Proyectos con su categoría, su uso y su cuenta](docs/images/es/projects.png)

Desde cualquier ventana, **Ctrl+Alt+P** abre el lanzador. También puedes abrir un proyecto desde el widget o con clic derecho en su carpeta, en el Explorador de Windows.

<p align="center"><img src="docs/images/es/launcher.png" alt="Lanzador para buscar un proyecto y abrirlo con su cuenta" width="560"></p>

### Límites, uso y costo

- **Límites** de 5 horas y semanal de cada cuenta de Claude Code y Codex, con el tiempo que falta para que se reinicien y, al ritmo que llevas, cuándo se acabarían.
- **Historial de uso** por día, proyecto, conversación, modelo y hora, con el costo estimado a precios de API.
- **Alertas** cuando te acercas a un límite, cuando una conversación lleva demasiado contexto o cuando una sesión puede necesitar renovarse.

![Actividad: consumo diario por herramienta](docs/images/es/activity.png)

### Mira qué hacen tus agentes

Un gráfico en vivo de las conversaciones de Claude Code, Codex y Antigravity: cuál le encargó algo a cuál, qué está haciendo cada una y qué respondió. Haz clic en un círculo para leerlo paso a paso.

![Agentes: una conversación de Claude Code que encargó tareas a Codex, a Antigravity y a sus propios subagentes](docs/images/es/agents.png)

Además, Windows te avisa cuando Claude Code o Codex terminan un trabajo largo, te preguntan algo o esperan tu permiso.

### Un chat que conoce tus proyectos

Escribe lo que necesites y elige quién responde: Claude Code, Codex o Gemini. Pregunta qué quedó a medias, qué hiciste esta semana o qué programa tiene abierto un puerto.

También puede ejecutar comandos y cambiar archivos. Tú decides hasta dónde llega, desde **Solo leer** hasta **Automático**. Cuando pide permiso, dice con palabras sencillas para qué es, y puedes ver el comando exacto antes de permitirlo.

| Pregunta sobre tus proyectos | Permite cada acción |
| --- | --- |
| ![Chat que dice qué quedó a medias y guarda una nota](docs/images/es/chat.png) | ![Tarjeta que explica un comando y pide permiso](docs/images/es/chat-permission.png) |

### Notas y recordatorios

Dile al chat lo que quieres recordar y lo guarda en su lugar, en tu bóveda de Obsidian o en la carpeta que elijas. Se puede deshacer, y ahí mismo puedes leer y editar tus notas.

Pídele que te recuerde algo o que revise algo por su cuenta cada viernes. También puedes dictar o soltar una grabación: el audio se convierte en texto en tu equipo.

| Tus notas, por carpeta | Recordatorios y tareas programadas |
| --- | --- |
| ![Lista de notas: las últimas y las carpetas](docs/images/es/chat-notes.png) | ![Recordatorios y tareas programadas desde el chat](docs/images/es/chat-reminders.png) |

**Ctrl+Alt+J** abre una línea para anotar algo sin dejar lo que estás haciendo:

<p align="center"><img src="docs/images/es/quick-note.png" alt="Nota rápida" width="560"></p>

### Todo a la vista

El widget flotante muestra tus límites, cuándo se reinician y cómo va tu uso. Desde ahí abres tus proyectos y el chat, y tú eliges qué se ve.

<p align="center"><img src="docs/images/es/widget-projects.png" alt="Widget con los límites y los proyectos" width="700"></p>

### Y además

- Español e inglés, con tema claro y oscuro.
- Copia de tu configuración en OneDrive, Google Drive, Dropbox o iCloud, sin incluir sesiones.
- Una extensión de VS Code que muestra la cuenta de cada ventana y la corrige si no es la que toca.
- Una guía de inicio y una comprobación del sistema que dicen qué falta y cómo obtenerlo.
- Un aviso cuando hay una versión nueva.

## Privacidad

- Vértice **no pide, copia ni guarda contraseñas, claves ni sesiones**: inicias sesión dentro de Claude Code o Codex. Del archivo de sesión de Codex solo toma tu correo y tu plan, para mostrarlos.
- Los límites, el uso y la vista Agentes se leen de los archivos que esas herramientas escriben en tu equipo.
- El chat usa las herramientas que ya tienes. Tu mensaje, y lo que haga falta para responderlo, llega al proveedor del agente que elijas y gasta de los límites de tu cuenta.
- Una vez al día mira en GitHub si hay una versión nueva. No envía nada tuyo y lo puedes apagar.

Más detalles en [Datos y privacidad](docs/es/data-and-privacy.md).

## Instalar

Necesitas Windows 10 u 11, VS Code, y Claude Code o Codex. Antigravity es opcional.

1. Descarga **`vertice.exe`** de la [última versión](https://github.com/asanchezx96/vertice-myaa/releases/latest).
2. Ábrelo. Se instala solo para tu usuario, sin permisos de administrador.
3. Sigue la guía de inicio: dice qué falta en tu equipo y te ayuda a conectar una cuenta y agregar un proyecto.

> [!NOTE]
> El archivo no está firmado, así que Windows puede avisar «Windows protegió tu PC»: elige **Más información › Ejecutar de todas formas**. GitHub compila cada versión a partir de este código y la revisa con Microsoft Defender, y en su página está el SHA-256 para [comprobar tu descarga](docs/es/getting-started.md#comprobar-la-descarga).

[Primeros pasos](docs/es/getting-started.md) lo explica paso a paso.

### Compilarlo tú

Necesitas Node.js 20 o posterior, Rust (MSVC) y las Build Tools de Visual Studio. En PowerShell:

```powershell
git clone https://github.com/asanchezx96/vertice-myaa.git
cd vertice-myaa
.\install.ps1
```

## Documentación

[Primeros pasos](docs/es/getting-started.md) · [Guía de uso](docs/es/user-guide.md) · [Datos y privacidad](docs/es/data-and-privacy.md) · [Solución de problemas](docs/es/troubleshooting.md) · [Desarrollo](docs/es/development.md)

## Licencia

Puedes usar, modificar y compartir Vértice gratis, también en el trabajo, pero no venderlo ni vender un servicio basado principalmente en él: [Apache License 2.0 con la Commons Clause](LICENSE).
