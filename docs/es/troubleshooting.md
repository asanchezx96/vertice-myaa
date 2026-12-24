# Solución de problemas e historial de versiones

[Vértice](../../README.es.md) · [Documentación](README.md) · [English](../en/troubleshooting.md)

## Solución de problemas

**Primero:** Ajustes › Sistema y privacidad › **Comprobar ahora**. Revisa todo lo necesario y dice cómo arreglar lo que falle.

| Síntoma | Qué hacer |
|---|---|
| Un proyecto se abrió con la cuenta equivocada (p. ej. tras reiniciar VS Code) | **⟳ Sincronizar ventanas** en Proyectos o en el menú de la bandeja. |
| Los límites no cambian | Son los últimos que dejó la herramienta: se actualizan al usarla con esa cuenta. Mira el «leído hace …». |
| Gemini sin límites | Abre Antigravity: sus límites solo se leen con él abierto. |
| Una tarjeta dice «formato no reconocido» | La herramienta cambió su formato; hay que actualizar el lector en `usage.rs` / `accounts.rs`. |
| Ctrl+Alt+U, Ctrl+Alt+P o Ctrl+Alt+J no hacen nada | Otro programa usa ese atajo. La app sigue funcionando desde la bandeja. |
| Una cuenta pide entrar de nuevo | **Conectar ↗** en Cuentas. |
| Dice que se cobra una clave de API en vez del plan | Hay una clave en las variables de Windows o en el `settings.json` de la cuenta, y Claude Code la prefiere. Quítala y vuelve a abrir Vértice (ver [Usar una clave de API](user-guide.md#usar-una-clave-de-api)). |
| No avisa de que hay una versión nueva | Ajustes › Sistema y privacidad › **Buscar una nueva**. Sin conexión, lo intenta de nuevo en una hora. |
| Los totales parecen incorrectos | Borra `usage-cache.json` en la carpeta de datos; se reconstruye solo. |
| La interfaz sale en otro idioma | Ajustes › General y avisos › Idioma. |
| «No se pudo instalar Vértice» al abrir el `.exe` | La app se abrió sin instalar. El motivo está en `%TEMP%\vertice-setup.log` (p. ej. un antivirus que bloquea la copia). Sal de Vértice y vuelve a abrir el `.exe`. |
| La Comprobación del sistema dice que falta la extensión de VS Code | Pulsa **Instalar** en esa fila. Si VS Code no aparece, instálalo primero (con «Agregar a PATH»). |

**Registro:** `vertice.log` en la carpeta de datos (arranque, errores al leer historiales o Antigravity, aperturas de VS Code fallidas, reaperturas, copias, restauraciones y avisos). En Ajustes: **Ver registro** y **Abrir carpeta de datos**.

## Cambios importantes

- **2.3.0** — guía de inicio que comprueba qué falta, claves de API, aviso de versiones nuevas, la vista Agentes, el chat con notas y recordatorios, y una licencia. Todo está en [sus notas](../releases/2.3.0.md).
- **2.3.0 — el `.exe` se instala solo**: abierto desde cualquier otra carpeta (una descarga, una copia que te pasaron), se instala en `%LOCALAPPDATA%\Programs\Vertice` con sus accesos, su entrada en Aplicaciones instaladas y la extensión de VS Code, y abre la copia instalada. `install.ps1` usa el mismo instalador (`setup.ps1`). La Comprobación del sistema revisa la instalación y la extensión, y la instala o actualiza con un botón.
- **2.2.0 — terminal con la cuenta**: un botón **>_** en Proyectos, el widget y el lanzador (**Ctrl+Enter**) abre Windows Terminal (o PowerShell) en el proyecto con su cuenta, así que `claude` y `codex` escritos ahí la usan.
- **2.1.0 — páginas en TypeScript y contrato con tipos**: las páginas son módulos ES de TypeScript estricto compilados con Vite (sin objetos globales `window.*`); los comandos, los eventos y cada tipo que intercambian se generan desde Rust con tauri-specta; los textos están en catálogos por idioma con tipos; ESLint, Prettier, Vitest, clippy, rustfmt y un workflow de GitHub Actions comprueban cada cambio. Compilar requiere Node.js.
- **2.1.0 — código en inglés e interfaz bilingüe**: código, comentarios, scripts (`install.ps1`, `uninstall.ps1`, `open.ps1`, `install-extension.ps1`), archivos de datos y registro en inglés; interfaz en inglés y español con selector en Ajustes. Los archivos de datos y las claves del registro de versiones anteriores se migran solos al primer arranque.
- **Antes se llamaba «AI Tokens»** y estaba hecha con Electron. El instalador quita sus accesos y su carpeta; los datos siguen en `%APPDATA%\com.faro.ai-tokens\`.
- **15/12/2026 — sin copias de sesiones**: las versiones anteriores guardaban copias de las sesiones para cambiar de cuenta. Ya no; esas copias (`accounts.dat` y las de Codex dentro de `.claude-cuentas`) se borraron. Ahora cada proyecto se abre con su cuenta.
- **15/12/2026 — sin `--user-data-dir`**: esa instancia aparte de VS Code borró extensiones que solo usaba el perfil del usuario. Se reinstalaron con `code --profile <perfil> --install-extension`, y ahora Vértice usa siempre el mismo VS Code.
