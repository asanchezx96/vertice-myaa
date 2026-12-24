# Guía de uso

[Vértice](../../README.es.md) · [Documentación](README.md) · [English](../en/user-guide.md)

## Qué es

**Vértice** es una app para la bandeja de Windows que reúne la gestión de cuentas y proyectos con el seguimiento de tus herramientas de IA para programar.

- **Cuentas y sesiones.** Usa varias cuentas de Claude Code y Codex al mismo tiempo. Puedes separar tu trabajo personal y profesional con sesiones independientes.
- **Proyectos y espacios de trabajo.** Asigna una cuenta a cada proyecto y ábrelo en VS Code o en la terminal con esa sesión. La extensión de VS Code muestra la cuenta que usa cada ventana.
- **Uso, cuotas y costos.** Revisa el historial de tokens, los costos estimados a precios de API, cuándo se reinician tus cuotas y los avisos de límite. El panel incluye datos de la cuenta activa de Gemini en Antigravity.

Vértice usa **Tauri 2**, con un backend en Rust y una interfaz TypeScript compilada con Vite. Se instala como un único `.exe` de unos 5 MB.

| Herramienta | Consumo | Límites | Varias cuentas |
|---|:-:|:-:|:-:|
| Claude Code | ✅ | ✅ | ✅ |
| Codex | ✅ | ✅ | ✅ |
| Gemini (Antigravity) | ✅ (aproximado) | ✅ (con Antigravity abierto) | ❌ una sola |

## Para qué sirve

| Problema | Lo que hace Vértice |
|---|---|
| «¿Cuánto me queda antes del límite?» | Muestra el límite de 5 h y el semanal de cada cuenta, cuándo se reinician y, si vas rápido, cuándo llegarías al 100 %. |
| «Me quedé bloqueado sin darme cuenta» | Notificaciones de Windows al 80 %, al 95 % y cuando el límite se reinicia. |
| «Tengo cuenta de trabajo y personal» | Cada proyecto se abre en VS Code con su cuenta; puedes tener varias abiertas a la vez. |
| «¿Me compensa el plan que pago?» | Compara lo que pagas al mes con lo que costaría tu uso a precio de API, y cuenta cuántas veces llegaste al tope. |
| «¿Qué proyecto o conversación gasta más?» | Consumo por proyecto, por modelo y por hora del día, y las conversaciones más caras. |
| «Esta conversación ya va muy pesada» | Señala las conversaciones con más de 150 mil tokens de contexto, para usar `/compact` o empezar otra. |
| «Se me va a perder el límite semanal» | Aviso «úsalo o piérdelo» cuando quedan menos de 6 h y has usado como mucho el 60 %. |

## Cómo se usa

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
| **Ctrl+Alt+J** | [Nota rápida](#nota-rápida-ctrlaltj): escribirle al chat sin abrirlo. |

### Lanzador de proyectos (Ctrl+Alt+P)

Sale una cajita: escribe parte del nombre (valen letras sueltas en orden, p. ej. «fpr» → faro-project), muévete con **↑/↓** y pulsa **Enter** para abrirlo en VS Code con su cuenta. Los que más abres salen primero. **Esc** o un clic fuera la cierra.

### Widget flotante

Tarjeta pequeña siempre encima, semitransparente (60 %) y del todo visible al pasar el cursor. En una fila (Claude | Codex | Gemini) muestra por herramienta:

- el límite de 5 h y el semanal en barras (Gemini: la cuota del modelo más gastado);
- el tiempo hasta el reinicio;
- una mini gráfica de tokens (entrada + salida) de los últimos 14 días con el total de hoy.

Uso:

- **Arrastrar**: lo mueves donde quieras; recuerda la posición.
- **Arrastrar el borde izquierdo o derecho**: cambia el ancho. Al angostarlo, las columnas pasan una debajo de otra; en el diseño de filas se omiten la gráfica, el consumo de hoy y el reinicio, en ese orden, cuando ya no caben. Cada diseño recuerda su ancho, y un doble clic en el borde (o **Automático**, en *Ajustes › Widget flotante*) vuelve al automático.
- **Doble clic**: abre el panel.
- **Clic derecho**: abrir panel, refrescar u ocultar.
- Mostrar/ocultar: *Widget flotante* en el menú de la bandeja, o el acceso **Vértice widget**.

### Chat

El botón **💬** del widget abre una ventana pequeña con una sola conversación, donde escribes lo que necesites: una nota, una pregunta sobre un proyecto, sobre tus notas o sobre cualquier tema. No hay que elegir proyecto ni decir si es una nota o una pregunta: el agente deduce qué es y a qué te refieres. También se abre desde el menú de la bandeja, y el **💬** de cada proyecto del widget la abre con su nombre ya escrito.

- **Preguntas**: el agente lee y busca en los archivos de los proyectos que agregaste a Vértice para contestar. Si preguntas por el código de uno que no está, te dice que no está asignado a Vértice. También sabe qué hay en tus notas («¿qué tengo para mañana?») qué están haciendo tus agentes en ese momento y [qué pasa en tu equipo](#qué-pasa-en-tu-equipo).
- **De qué empresa se habla**: se elige arriba, junto a «Chat». Aparecen los grupos de tus proyectos y las carpetas principales de tus notas. Con uno elegido, el agente solo recibe sus proyectos, sus notas y las que están sueltas en la carpeta principal, y lo nuevo se guarda en su carpeta. Se queda así hasta que elijas otro; **Todo** quita el límite.
- **Responder por partes**: haz clic en una o varias líneas de una respuesta para contestar a esas líneas; otro clic las quita, y **Quitar** o **Esc**, todas. Una respuesta con una lista se queda **fijada arriba** en cuanto sigues escribiendo, con su propio desplazamiento, así que no hay que volver a subir. Lo que pidas cambia ahí mismo, sin volver a escribir la lista: una línea se puede cambiar, marcar (hecha, ya no va o atendida), **mover** a otra sección o junto a otra línea («pásala a hoy», «ponla primero») y **quitar**. Una línea movida conserva su número; una quitada deja de verse, y arriba se cuenta cuántas hay. **Deshacer**, en la respuesta, lo devuelve como estaba. También vale contestar por número («la 4 ya quedó»). Los números de la lista se conservan: si eliges el 11 y el 13, la respuesta habla del **11** y del **13**, y lo que haya que distinguir dentro de uno va como 11.1, 11.2. Mientras esté fijada, cualquier otra lista va con letras, para que un número sea siempre de la de arriba. Cualquier respuesta larga se puede fijar con la **chincheta** de su esquina o con **Fijar arriba**, al final; **Desfijar** la devuelve a su lugar en la conversación, sin borrar nada. La **barra** entre la respuesta fijada y la conversación se arrastra para repartir el alto; doble clic lo vuelve automático.
- **Quién responde**: se elige abajo, el agente junto con su modelo. Cada mensaje puede ir a uno distinto, porque la conversación se envía con él. Se pueden usar Claude Code, Codex y Gemini (Antigravity), si están instalados: Vértice usa la línea de comandos de cada uno o, si no la hay, la que traen las extensiones de Claude Code y Codex para VS Code.
- **Configuración**: el resto está en la app, en **Ajustes › Chat**: la cuenta que responde, la carpeta de las notas y la transcripción de grabaciones.
- **Imágenes**: pégalas con **Ctrl+V** (hasta 6 por mensaje), con texto o sin él. En la conversación, un clic las amplía. Una imagen no se guarda en las notas: se guarda lo que dice.
- **Dictar**: el botón del micrófono escribe en el mensaje lo que digas; otro clic termina y **Esc** lo descarta. Se transcribe en tu equipo, con lo mismo que las [grabaciones](#grabaciones), que hay que instalar una vez. Un dictado dura como mucho cinco minutos.
- **Nombres de proyectos**: basta con mencionarlos. **@** los busca por parte del nombre.
- **Sin esperar**: puedes seguir escribiendo mientras responde; lo nuevo espera su turno.
- **Ventana**: se mueve junto con el widget. Si la arrastras a otro sitio, lo sigue desde ahí; al cerrarla y abrirla vuelve a su lado. **Minimizar** (o **Esc**, o el **💬** del widget) la quita de en medio tal como está, con lo que tuvieras escrito, y el **💬** la trae de vuelta; **cerrarla** descarta lo que no hayas enviado. En los dos casos, una respuesta en curso continúa. **+** vacía la conversación.
- **Qué puede hacer**: además de contestar, el agente ejecuta comandos y cambia archivos de tus proyectos cuando se lo pides. Hasta dónde llega sin preguntarte se elige abajo, junto a quién responde:
  - **Solo leer**: lee y contesta. Si le pides un cambio en un proyecto, lo anota como tarea.
  - **Preguntar** (el de inicio): te pide permiso antes de ejecutar un comando o cambiar un archivo. Claude Code y Codex no lo piden para los comandos que solo leen; Gemini lo pide para todos.
  - **Aceptar ediciones**: cambia los archivos de tus proyectos sin preguntar. Los comandos te los sigue pidiendo, y también borrar un archivo, los archivos de fuera de tus proyectos y los que empiezan por punto o están en una carpeta que empieza por punto (`.env`, `.git`…).
  - **Automático**: el propio agente juzga qué es seguro. Lo que le parece arriesgado te lo pregunta o no lo hace.
- **Cuando pide permiso**: una tarjeta dice con palabras para qué es. El interruptor **Para qué es | Comando** enseña el comando tal cual; en un archivo, el cambio línea por línea. **Permitir** vale para eso; **Permitir todo en esta respuesta**, para lo que falte hasta que termine de contestar; con **No permitir**, sigue sin hacerlo y te dice qué quedó pendiente. La explicación la escribe el agente: si algo no te cuadra, mira el comando. Mientras no contestes no hace nada, y si el chat no está a la vista te llega un aviso.
- **Consumo**: cada mensaje gasta de los límites de la cuenta. Lo que llevas gastado en el chat está en **Actividad › Chat**. Con Claude Code y Codex no queda una conversación en la herramienta, así que no aparece en las demás pestañas de Actividad ni en Agentes.
- **Formato**: lo que escribes y lo que responde el agente se muestran con formato Markdown.
- **Teclas**: **Enter** envía, **Mayús+Enter** baja de línea y **Esc** minimiza (antes, cierra la nota abierta o quita las líneas elegidas).

El botón se puede quitar en **Ajustes › Widget flotante**.

#### Recordatorios y tareas programadas

Se piden con tus palabras, y la respuesta enseña lo que quedó programado, con su día y su hora.

| Le dices | Qué pasa |
|---|---|
| «Recuérdame mañana a las 15:00 que tengo que llamar a Ana» | A esa hora sale un aviso de Windows que se queda en pantalla hasta que lo atiendas, con **Hecho**, **En 10 min** y **En 1 hora**. |
| «Recuérdame cada lunes a las 9 enviar el informe» | Igual, y se repite. Puede ser cada día, ciertos días de la semana o cada mes. |
| «Cada viernes a las 17:00 dime qué proyectos tienen cambios sin subir» | A esa hora lo hace el agente por su cuenta, y te llega un aviso con lo principal; la respuesta completa queda en el chat. |
| «¿Qué tengo programado?», «el de Ana pásalo a las 17:00», «quita lo de los lunes» | Te lo dice, lo cambia o lo quita. |

- **Lo pendiente**: un recordatorio que ya sonó se queda arriba en el chat, y con un punto en el **💬** del widget, hasta que pulses **Hecho** o lo pospongas (10 minutos, 1 hora o mañana a la misma hora).
- **El reloj de arriba**, en el chat, enseña todo lo programado y permite quitarlo. Aparece cuando hay algo.
- **Si el equipo estaba apagado** o Vértice cerrado a esa hora, te avisa en cuanto arranca. Lo que se repite suena una sola vez, aunque se haya pasado varias.
- **Las tareas programadas solo leen**, elijas el modo que elijas: nadie estaría delante para dar permiso. Cada una gasta de los límites de la cuenta, como un mensaje, y la hace el último agente que usaste en el chat.
- **Deshacer**, en la respuesta, quita lo que se programó.

En **Ajustes › Chat › Por su cuenta** hay dos ya preparadas, apagadas de inicio, con el día y la hora que elijas:

- **Resumen de la mañana**: lo que hay para hoy en tus notas, lo atrasado, los recordatorios del día y los proyectos que quedaron a medias. Si a esa hora el equipo estaba apagado, llega al encenderlo, salvo que hayan pasado más de seis horas.
- **Qué hice esta semana**: lo mismo que se cuenta abajo, cada semana.

#### Qué hiciste

Pregunta «¿qué hice hoy?», «¿qué hice esta semana?» o «hazme el reporte del mes pasado de la empresa tal». Lo cuenta por empresa y proyecto con tus commits (los que llevan tu correo de git), lo que les pediste a Claude Code y a Codex y lo que anotaste.

El **tiempo es una estimación**: suma los ratos entre un mensaje o un commit y el siguiente, sin contar las pausas de más de 15 minutos. No sabe de reuniones ni de lo que hiciste fuera del editor.

#### Qué pasa en tu equipo

Pregúntalo con tus palabras. Funciona en cualquier modo, también en **Solo leer**, porque quien lo busca es Vértice.

| Preguntas | Qué te dice |
|---|---|
| «¿Quién está usando el puerto 3000?», «¿qué proyecto tiene un puerto abierto?» | El programa, el proyecto y la carpeta de los que es, desde cuándo y quién lo abrió: tú desde VS Code o una terminal, o un agente. |
| «¿Qué contenedores tengo?» | Los de Docker, con sus puertos y su proyecto si salen de un archivo compose. Si Docker Desktop está cerrado, desde cuándo. |
| «¿Quién estaba usando Docker?», «¿qué agente usó ffmpeg ayer?» | Las conversaciones de Claude Code, Codex y Antigravity que lo ejecutaron, con su proyecto, la hora y los comandos. |

- **Mira todo el equipo**, aunque tengas una empresa elegida arriba: un puerto puede tenerlo abierto un proyecto de otra.
- **Quién usó algo** se busca en los últimos dos días y, si no lo usó nadie, en el último mes, lo que puede tardar hasta 20 segundos. Si dices qué días («la semana pasada»), solo en esos.
- **Lo que no puede saber**: lo que escribiste tú en una terminal, porque eso se guarda sin hora; qué puertos estuvieron abiertos antes, salvo que los nombre un comando de un agente; y la carpeta de los servicios de Windows y de lo que se ejecuta como administrador.

#### Nota rápida (Ctrl+Alt+J)

Desde cualquier programa abre una línea para escribirle al chat sin abrirlo: algo que anotar, un recordatorio o una pregunta. **Enter** lo envía y la línea se cierra; el resultado llega con un aviso y queda en el chat. Responde el agente que tengas elegido en él y con su mismo modo, pero sobre todos tus proyectos y notas, aunque el chat esté limitado a una empresa.

#### Notas

Lo que haya que guardar va a su lugar en tus notas, y la respuesta dice a cuál.

- **Dónde se guardan**: en la carpeta que elijas en **Ajustes › Chat**. Puede ser una bóveda de Obsidian (Vértice encuentra las que haya en el equipo), la carpeta de otra aplicación que use archivos de texto o Markdown, o una nueva en *Documentos*.
- **Leerlas y cambiarlas aquí**: el botón de la hoja, arriba, enseña tus notas: las últimas que cambiaron y, debajo, tus carpetas, plegadas y con cuántas notas tiene cada una. Un clic abre la carpeta o la nota, en la misma ventana, y se recuerda qué carpetas dejaste abiertas. Al escribir en el buscador quedan solo las que tienen esas palabras en su nombre o en el de su carpeta, con o sin acentos. También se maneja con las flechas y **Enter**. Una nota se abre además desde los enlaces de las respuestas y de otras notas. Se pueden marcar sus tareas y, con **Editar**, cambiar el texto (**Ctrl+S** guarda). Si la nota cambió en otro sitio mientras la editabas, no se guarda y te lo dice. La flecha de la derecha la abre en su aplicación.
- **Cómo se acomodan**: siguiendo el orden que ya tienen tus notas. Lo que tú digas manda: «esto es urgente», «va en el proyecto tal». Si dices una regla para siempre («a partir de ahora, lo de facturas va en Finanzas»), se guarda en la nota *Reglas de mis notas*, que puedes editar.
- **Reglas de inicio**: el chat trae unas cuantas (cómo numerar, qué hacer con lo urgente o con lo que ya estaba anotado) y las sigue desde el primer mensaje, aunque no haya carpeta de notas. Al elegir una carpeta se escriben en *Reglas de mis notas* para que las veas y las cambies: lo que diga esa nota manda. Si ya tienes una nota con ese nombre, se queda como está.
- **Fechas**: todo es de hoy si no dices otra cosa. Si una tarea es para otro día («mañana», «el viernes», «el 5 de enero»), queda con esa fecha y en el lugar que tus notas tengan para ella.
- **Lo que ya estaba**: si algo ya está anotado o ya está hecho, lo dice y no lo repite. Si la nota es de uno de tus proyectos, **¿Ya está en el código?** lo busca en sus archivos.
- **Dudas**: lo que no se pueda acomodar con seguridad no se adivina ni te interrumpe. Se guarda y se pregunta al pulsar **Terminar**, o al decir que ya terminaste, con respuestas sugeridas. Lo que no contestes queda para la próxima vez.
- **Deshacer**: cada respuesta se puede deshacer, salvo que lo que escribió haya cambiado después. Además, lo que escribiste queda palabra por palabra en *Sesiones de notas*, un archivo por día, con el lugar al que fue cada cosa.

#### Grabaciones

El botón de la onda de sonido, o soltar archivos de audio o video en la ventana, pasa una grabación a texto y acomoda lo que dice. La transcripción y un resumen quedan en la carpeta *Reuniones*, con el día de la grabación (el de su nombre o su carpeta y, si no lo dice, el del archivo).

Se transcribe en tu propio equipo. La primera vez hay que instalar con qué hacerlo, en **Ajustes › Chat**: Vértice mira el procesador, la memoria, la tarjeta gráfica y el espacio libre, y recomienda una opción. Las grabaciones que sueltes antes de instalarla esperan y se transcriben al terminar.

| Opción | Cuándo conviene |
|---|---|
| **Con la tarjeta gráfica** | Con una tarjeta NVIDIA de 4 GB o más. La más exacta y la más rápida. |
| **Con el procesador** | Sin esa tarjeta, con 8 hilos y 8 GB de memoria o más. Igual de exacta, más lenta. |
| **Ligera** | Con menos memoria o un procesador más modesto. Se equivoca más, sobre todo en los nombres. |
| **Mínima** | Para equipos con muy poca memoria. Hay que revisar el texto. |

También se lo puedes preguntar al agente: «¿qué me conviene para transcribir?». Una transcripción automática no dice quién habla y puede tener palabras mal reconocidas.

### Notificaciones

Se activan o desactivan en **Ajustes**, salvo los recordatorios y las respuestas del chat, que salen porque los pediste.

| Aviso | Cuándo sale |
|---|---|
| **Alertas de límite** (activadas por defecto) | Cuando el límite de 5 h o el semanal de una cuenta pasa del 80 % y del 95 % (con la proyección si la hay), y cuando ese límite se reinicia. Una vez por periodo, también tras reiniciar la app. |
| **Úsalo o piérdelo** | Cuando a un límite semanal le quedan menos de 6 h para reiniciarse y has usado como mucho el 60 %. Una vez por semana y cuenta. |
| **Resumen semanal** | El lunes desde las 8:00 (o la primera vez que se abre la app esa semana): tokens y costo estimado de la semana anterior por herramienta, cambio frente a la semana previa y proyecto principal. |
| **Agentes que terminan o te esperan** (activado por defecto) | Cuando Claude Code o Codex acaban un trabajo de más de un minuto, te preguntan algo o esperan tu permiso, en VS Code o en una terminal. No sale si tienes delante la ventana de ese proyecto. Antigravity no se detecta. |
| **Proyectos a medias** (activado por defecto) | De lunes a viernes, desde las 9:00: cambios sin confirmar o sin subir desde hace más de dos días, una vez por semana cada proyecto. Y cuando fallan las revisiones de GitHub de algo que acabas de subir, si tienes instalado y conectado su programa [`gh`](https://cli.github.com); el aviso abre la revisión. |
| **Recordatorios** | A la hora que pediste, con botones para marcarlos o posponerlos. |
| **Chat** | Cuando una respuesta termina, o pide permiso, y el chat no está a la vista. También con el resultado de una tarea programada. |

**Notificaciones con destino**: al hacer clic en un aviso mientras está en pantalla se abre el panel en la sección que toca (límites → Inicio, resumen semanal → Actividad, sesión → Cuentas, agentes → Agentes, proyectos → Proyectos) o el chat, si es suyo. Windows no avisa a la app de los clics hechos después desde el Centro de notificaciones.

## Secciones del panel

El menú lateral recuerda la última sección abierta. El panel está pensado para alguien sin conocimientos técnicos:

- cada sección tiene una frase que dice para qué sirve;
- los términos difíciles llevan un **«?»** que los explica al pasar el ratón;
- los datos avanzados (caché, tabla por modelo, ramas de git, archivos de instrucciones 📄, registro) solo aparecen con **Ajustes › Mostrar detalles técnicos**.

| Menú | Contenido |
|---|---|
| Inicio | Límites de cada cuenta y consumo de hoy y de la semana. |
| Actividad | Consumo por periodo, modelo, hora y proyecto. |
| Agentes | Lo que Claude Code, Codex y Antigravity se piden y se responden, en vivo. |
| Cuentas | Cuentas, sesiones, plan y veces que se llegó al tope. |
| Proyectos | Proyectos y la cuenta con la que se abre cada uno. |
| Alertas | Uso elevado, conversaciones largas y avisos de sesión. |
| Ajustes | Idioma, avisos, accesos, copia de seguridad, diagnóstico… |

### Inicio

- **Una tarjeta por herramienta**: límites de **cada cuenta** y su reinicio, tokens y costo estimado de hoy y de 7 días, y la gráfica de 14 días.
- **Guía de inicio**, mientras falte algo: qué instalar, conectar una cuenta, agregar un proyecto y empezar a trabajar (ver [Primeros pasos](getting-started.md#conectar-tu-primera-cuenta)).
- **Proyección**: bajo un límite sale «Al ritmo actual alcanzarás el 100 % en …» cuando, al ritmo medio desde que empezó ese periodo, se llegaría al 100 % antes del reinicio.

### Actividad

Filtros: periodo (**hoy / 7 / 30 / 90 días**) y **Todos / Sin caché**.

- **Totales por herramienta** con su costo y el **cambio** frente al periodo anterior del mismo largo (▲ más, ▼ menos).
- **Gráfica por día** y **tabla por modelo**, con costo y **Caché %** (parte de la entrada leída de la caché, que cuesta mucho menos; en ámbar si es menos de la mitad).
- **Horarios**: cuadrícula día de la semana × hora con los tokens del periodo y la franja más activa.
- **Por proyecto**: carpeta donde corrió cada conversación, la cuenta de esa carpeta, tokens, Caché %, cambio (periodos de hasta 30 días) y costo.
- **Conversaciones**: título (lo primero que pediste), proyecto, herramienta, última actividad, modelo principal, tokens y costo total.
- **Chat**: lo gastado en el [chat](#chat) de Vértice por agente, con su total y su gráfica diaria. Se cuenta desde que existe esta pestaña. De una respuesta que detienes se cuenta lo que Claude Code haya informado hasta ese momento; Codex y Gemini solo informan al terminar. El de Gemini también está en las otras pestañas, porque Antigravity guarda su historial.

### Agentes

Cuando una conversación de Claude Code pone a trabajar a Codex o a Antigravity, aquí se ve **quién le pidió qué a quién y qué respondió**, mientras ocurre.

- **Cada círculo es una conversación** (naranja Claude Code, azul Codex, verde Antigravity; el blanco eres tú) y **los puntos a su alrededor** son lo que dijo e hizo: mensajes, comandos, imágenes, errores en rojo. Un círculo relleno y con brillo está trabajando ahora; uno hueco está en pausa o terminó.
- **Las líneas son encargos.** Continua: se vio el comando con el que Claude Code lanzó a la otra herramienta. Punteada: se dedujo por la carpeta y la hora («probable»). Las líneas finas de Antigravity son sus propios subagentes.
- **Clic en un círculo, un punto o una línea** abre a la derecha lo que le dijeron, lo que respondió y el paso a paso, lo más reciente arriba. Las imágenes generadas se ven ahí mismo; clic para ampliarlas.
- **Proyecto** filtra por la carpeta donde se abrió la conversación de Claude Code y **Conversación** deja una sola con todo lo que lanzó (también desde el panel de detalle, «Ver solo esta conversación»); **1 h / 4 h / 12 h / 24 h** dice cuánto atrás mirar. Se puede arrastrar, hacer zoom con la rueda y mover los círculos; **Ajustar** vuelve a mostrar todo.

Solo lee mientras la sección está abierta, y nada se guarda ni sale del equipo (ver [Datos y privacidad](data-and-privacy.md)). El razonamiento interno que las herramientas no escriben en su historial no aparece.

### Cuentas

Tus cuentas (la de tu VS Code normal y las que crees), quién está conectado en Claude y en Codex, y sus límites. Gemini aparece aparte y de solo lectura. Bajo cada herramienta:

- **Plan**: pones lo que pagas al mes y se compara con lo que costaría el uso de los últimos 30 días a precio de API («4,1× de aprovechamiento»). El uso de un proyecto cuenta para la cuenta que lo abre (la normal si ninguna).
- **Topes**: cuántas veces llegó al 100 % (5 h o semanal) en 30 días, cuánto tiempo quedó parada, y el pico semanal de las últimas 4 semanas.
  - 3 topes o más → «tu plan se queda corto».
  - Sin topes y 3 semanas por debajo del 50 % → «un plan inferior podría bastar».
- **Clave de API** o **Proveedor de nube** en lugar de los límites, cuando esa cuenta no usa un plan (ver [Usar una clave de API](#usar-una-clave-de-api)).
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

### Alertas

Reúne cuentas cerca de su límite, conversaciones activas con mucho contexto y problemas de sesión o de lectura de datos.

Entre las conversaciones de Claude Code y Codex activas en las últimas seis horas, Alertas destaca las que usaron más de 150 000 tokens de contexto en el último turno. También estima cuánto costaría el próximo mensaje con la caché vigente o vencida.

### Ajustes

- **Idioma** (English / Español), iniciar con Windows, widget, tema.
- Alertas de límite, resumen semanal, y avisos de agentes y de proyectos.
- **Chat**: agente, modelo y cuenta que responden, carpeta de las notas, transcripción de grabaciones y dictados, y lo que hace por su cuenta (resumen de la mañana y de la semana).
- Menú del Explorador, accesos del menú Inicio, atajos de teclado.
- Copia en la nube.
- **Comprobación del sistema** («Comprobar ahora»): VS Code, Claude Code y Codex instalados, PowerShell, la instalación de Vértice y su extensión de VS Code (con botón **Instalar** / **Actualizar**), carpeta de datos, historiales, Antigravity, sesión de cada cuenta, inicio con Windows, menú del Explorador, atajos y antigüedad de la tabla de precios, con cómo arreglar lo que falle.
- **Versión**: cuál tienes, un botón para buscar una nueva y si Vértice te avisa de ellas.
- **Mostrar detalles técnicos**, registro y carpeta de datos.

## Gestionar cuentas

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

### Usar una clave de API

Con una clave de API se cobra cada uso y no hay límites de 5 horas ni semanales. Vértice muestra **Clave de API** en esa cuenta y lo que ha costado en los últimos 30 días a precios de API, que es una estimación: lo real está en la consola de tu proveedor.

- **Claude Code**: pulsa **Tengo una clave de API** en la cuenta, abre su archivo de ajustes, escribe la clave entre las comillas y pulsa **Actualizar**. La clave queda en el `settings.json` de esa cuenta, de donde la toma Claude Code.
- **Codex**: pulsa **Conectar ↗** y elige **Use API Key** en el panel de Codex de esa ventana.
- **Amazon Bedrock, Google Vertex AI o Microsoft Foundry**: configúralos en Claude Code como siempre. La cuenta muestra **Proveedor de nube**.

**Si pagas un plan y además tienes una clave**, Claude Code usa la clave. Si está en las variables de Windows (`ANTHROPIC_API_KEY`), lo hace en todas las cuentas. Vértice te lo advierte en Cuentas, en Alertas y en la Comprobación del sistema. Para usar tu plan, quita esa variable y vuelve a abrir Vértice.

### Quitar una cuenta

Con **✕**. Sus proyectos pasan a la cuenta normal. Su carpeta de sesión **se queda en el disco** (bórrala a mano si quieres).

### Notas

- No existe «cambiar de cuenta»: cada proyecto se abre directamente con la suya, y se pueden tener varias abiertas a la vez.
- **Gemini: una sola cuenta**, la que tenga iniciada Antigravity.

## Gestionar proyectos y espacios de trabajo

Cada carpeta o workspace que agregues se abre en VS Code con la cuenta que elijas.

### Agregar y gestionar

- **+ Agregar carpeta** / **+ Workspace**: eliges la cuenta y luego la carpeta o el `.code-workspace` (puedes marcar varios).
- En cada fila: cambiar la cuenta desde su lista desplegable (se aplica al elegirla), **Abrir**, o quitarla con **✕** (no borra nada del disco).
- La lista es un **árbol**: las carpetas padre comunes se agrupan (p. ej. `C:\proyectos` › `acme` › tienda) y cada grupo se pliega con un clic.

### Cómo se abre

- Siempre en **tu mismo VS Code** (extensiones, ajustes e historial de siempre), en una ventana nueva.
- Solo esa ventana recibe `CLAUDE_CONFIG_DIR` / `CODEX_HOME` con la carpeta de la cuenta: VS Code pasa el entorno de la línea de comandos solo a la ventana que abre.
- Si la carpeta ya está abierta en otra ventana, **Abrir** la trae al frente o pregunta si reabrirla.
- **Perfil de VS Code**: una carpeta ya abierta antes conserva su perfil. Una carpeta nueva, o la ventana para iniciar sesión, recibe `--profile` con el perfil que más usas, para no abrirse con el predeterminado (con otras extensiones, p. ej. sin Codex).
- No se usa `--user-data-dir`: esa instancia aparte no conoce tus perfiles y llegó a borrar del disco extensiones que solo usaba tu perfil.

### Terminal con la cuenta

El botón **>_** (en Proyectos, en cada proyecto del widget y en el lanzador, o **Ctrl+Enter** ahí) abre Windows Terminal (o PowerShell si no está instalado) en la carpeta del proyecto con su cuenta: la propia shell pone `CLAUDE_CONFIG_DIR` / `CODEX_HOME`, así que `claude` y `codex` usan esa cuenta. Con la cuenta normal las quita. Las terminales que abras por tu cuenta siguen con la cuenta normal.

### Al reiniciar VS Code

Las ventanas que VS Code restaura vuelven **sin** las variables de la cuenta. **⟳ Sincronizar ventanas** (en Proyectos o en el menú de la bandeja) revisa las carpetas con cuenta propia y cierra y vuelve a abrir solo las que están abiertas sin ella (`open.ps1 -Reopen`, sin preguntar; sale con código 10 si reabrió). La [extensión de VS Code](#extensión-de-vs-code) también lo hace sola.

### Abrir sin entrar al panel

Los dos se activan solos la primera vez y se quitan en Ajustes.

- **Menú del Explorador**: clic derecho en una carpeta, dentro de una carpeta o en un `.code-workspace` → **Abrir en VS Code con su cuenta**. En Windows 11 está en «Mostrar más opciones» (o Mayús + clic derecho). En los `.code-workspace` también sale en el menú corto: **Abrir con → VS Code con su cuenta**.
  - Una opción en el primer nivel del menú de Windows 11 exigiría instalar la app como paquete MSIX, así que no se usa.
  - Claves del registro: `HKCU\Software\Classes\…\shell\VerticeVSCode` y `HKCU\Software\Classes\Vertice.VSCodeAccount`.
- **Menú Inicio** → carpeta **VS Code (Vértice)**, con un acceso por proyecto: escribe su nombre en Inicio y pulsa Enter.

Ambos ejecutan `vertice.exe --open <ruta>`. Una subcarpeta usa la cuenta de la carpeta agregada que la contiene; una carpeta fuera de la lista se abre normal. Si la app está en la bandeja lo hace ella; si no, se abre, lanza VS Code y se cierra.

## Extensión de VS Code

**Problema:** una ventana abierta **desde dentro de VS Code** (Archivo › Abrir reciente, arrastrar una carpeta…) hereda el entorno de la ventana desde la que se abrió, así que Claude Code y Codex usarían la cuenta equivocada.

**Solución:** Vértice instala al instalarse una pequeña extensión (`vscode/`, va dentro del `.exe`), en el perfil predeterminado y en cada perfil tuyo, que lo corrige sola, sin clics:

- Arranca antes que Claude Code y Codex y, si el proyecto es de otra cuenta, pone `CLAUDE_CONFIG_DIR` / `CODEX_HOME` de la suya en el proceso de extensiones de esa ventana y en sus terminales nuevas.
- Si Claude Code o Codex ya estaban en marcha (un panel restaurado), Vértice reabre la ventana con su cuenta sin preguntar (`vertice.exe --reopen <ruta>` → `open.ps1 -Force`).
- Muestra en la **barra de estado** la cuenta de la ventana.
- Comando: **Vértice: reabrir este proyecto con su cuenta**.
- Sigue el idioma de Vértice (o el de VS Code si Vértice no tiene uno guardado).

Solo lee `folders.json` y `settings.json` de Vértice.

Si falta en algún perfil o es de otra versión (p. ej. instalaste VS Code después que Vértice), **Ajustes › Comprobación del sistema** lo dice y ofrece **Instalar** o **Actualizar**, con la copia que trae el `.exe`. Desde la carpeta del proyecto también se puede:

```powershell
.\vscode\install-extension.ps1
```

## Capturas de pantalla

Las capturas usan cuentas, proyectos y datos inventados.

- [Inicio](../images/es/home.png)
- [Actividad](../images/es/activity.png)
- [Agentes](../images/es/agents.png)
- [Cuentas](../images/es/accounts.png)
- [Proyectos](../images/es/projects.png)
- [Alertas](../images/es/alerts.png)
- [Ajustes](../images/es/settings.png)
- [Lanzador de proyectos](../images/es/launcher.png)
- [Widget](../images/es/widget.png)
- [Widget con proyectos](../images/es/widget-projects.png)
- [Chat](../images/es/chat.png)
- [Permiso en el chat](../images/es/chat-permission.png)
- [Notas en el chat](../images/es/chat-notes.png)
- [Recordatorios y tareas programadas](../images/es/chat-reminders.png)
- [Nota rápida](../images/es/quick-note.png)
