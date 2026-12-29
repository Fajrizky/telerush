<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/branding/telerush-wordmark-dark.svg">
  <source media="(prefers-color-scheme: light)" srcset="docs/branding/telerush-wordmark-light.svg">
  <img alt="TeleRush" src="docs/branding/telerush-wordmark-light.svg" width="320">
</picture>

**Un cliente de Telegram de escritorio más sereno.**

Un proyecto no oficial y ligero de cliente de Telegram para escritorio, basado en prototipos de interfaz nativa y datos sintéticos compartidos de chats.

Comparamos cuatro prototipos nativos de escritorio con el mismo historial sintético. En el benchmark de Apple Silicon macOS, la compilación líder (Rust + Rune + TDLib) abre una demostración de chat de 100,000 mensajes con una huella física mediana de **58 MiB** en 176 lanzamientos.

[![Status: early alpha](https://img.shields.io/badge/status-early%20alpha-505D5C?style=flat-square)](#status-and-license)
[![Platform: macOS · Linux · Windows](https://img.shields.io/badge/platform-macOS%20%C2%B7%20Linux%20%C2%B7%20Windows-00695F?style=flat-square)](#status-and-license)
[![TDLib: 1.8.72](https://img.shields.io/badge/TDLib-1.8.72-00695F?style=flat-square)](native/tdlib/README.md)
[![License: Apache-2.0](https://img.shields.io/badge/license-Apache--2.0-505D5C?style=flat-square)](LICENSE)

[Por qué TeleRush](#why-telerush) · [Benchmarks](#benchmarks) · [Cómo funciona](#how-it-works) · [Dentro de Rune](#inside-the-rune-app) · [Inicio rápido](#quick-start) · [Inicio de sesión real](#trying-your-real-telegram-account) · [Hoja de ruta](#where-the-project-is-headed)

[English](README.md) · [Bahasa Indonesia](README.id.md) · [简体中文](README.zh-CN.md) · [Español](README.es.md)

</div>

> [!NOTE]
> TeleRush es un proyecto experimental no oficial de escritorio que compara cuatro prototipos de interfaz nativa. Aún no se ha elegido un toolkit de producción y la compatibilidad de plataformas varía según el prototipo. Para probarlo con seguridad, ejecuta Rune con `--demo`; iniciar Rune sin esa opción puede conectarse a una cuenta real de Telegram.

<a id="quick-start"></a>

## Inicio rápido

Esta es la **ruta de inicio rápido de Rune para macOS Apple Silicon**, no un comando universal de compilación de escritorio. Requiere Xcode Command Line Tools y una toolchain actual de Rust. Los artefactos de lanzamiento para Linux y Windows son experimentales; consulta [Estado y licencia](#status-and-license) para conocer su alcance.

Los comandos de aquí usan `--offline --locked` una vez que las dependencias de Cargo estén guardadas localmente. En una máquina nueva, descarga primero las dependencias bloqueadas y luego compila e inicia Rune sin conexión:

```sh
# Solo la primera vez (guarda las dependencias bloqueadas de Cargo):
cargo fetch --locked --manifest-path app/Cargo.toml
cargo fetch --locked --manifest-path fixtures/Cargo.toml

# Compilar e iniciar la demo offline de Rune:
cargo build --offline --locked --release --manifest-path app/Cargo.toml
./app/target/release/telerush-rune --demo
```

¿Quieres probar otros stacks? Consulta [Blood](prototypes/blood/README.md), [Iced](prototypes/iced/README.md) o [Slint](prototypes/slint/README.md).

<a id="why-telerush"></a>

## Por qué TeleRush

| Idea | Cómo se ve en la práctica |
| --- | --- |
| Medir la RAM en vez de adivinar | Creamos cuatro prototipos nativos para Apple Silicon con exactamente el mismo historial de chat ficticio y realizamos 176 lanzamientos cronometrados. Rust + Rune + TDLib lidera con 58 MiB, 37 MiB menos que el prototipo Slint en la misma pantalla. |
| Diseñado para leerse como una transcripción | Borde izquierdo constante, colores macOS claros y oscuros serenos, un único acento teal para el foco y la selección, botones de 44 × 44 pt con etiquetas VoiceOver y control completo mediante teclado. |
| Sandbox offline seguro | Blood, Iced y Slint solo funcionan sin conexión. Rune ofrece la opción explícita `--demo` para chats locales ficticios; el inicio normal abre directamente el acceso/chat real. |
| Ver qué recursos usa la app | Pulsa `Cmd+Shift+D` en Rune para abrir Resources & Diagnostics. Muestra cifras en vivo de CPU, RAM y disco cuando las necesitas, y deja de consultar por completo al cerrarla o pausarla. |

<a id="benchmarks"></a>

## Benchmarks

Justo después del inicio, Rust + Rune + TDLib usa menos RAM en la demo de chat completa (**58 MiB**), apenas por delante de Blood (**60 MiB**). Si solo abres una ventana vacía sin TDLib, Blood es el más ligero (**35 MiB**).

```mermaid
xychart-beta
    title "Memoria tras el inicio (menos es mejor, MiB)"
    x-axis ["Rust + Rune", "Blood", "Rust + Iced", "Rust + Slint"]
    y-axis "RAM (MiB)" 0 --> 100
    bar [58, 60, 71, 95]
    line [42, 35, 64, 85]
```

Las barras muestran la demo de chat completa con TDLib cargado (`58`, `60`, `71`, `95` MiB). La línea muestra el nivel base de una ventana vacía sin TDLib (`42`, `35`, `64`, `85` MiB).

| Prototipo | Vacío (MiB) | Vacío + TDLib (MiB) | Demo de chat (MiB) | Demo de chat + TDLib (MiB) | Demo de chat + TDLib (visual) |
| --- | ---: | ---: | ---: | ---: | --- |
| **Rust + Rune** | **42** | **43** | **56** | **58** | `██████░░░░` 58 MiB |
| Blood | 35 | 37 | 58 | 60 | `██████░░░░` 60 MiB |
| Rust + Iced | 64 | 65 | 69 | 71 | `███████░░░` 71 MiB |
| Rust + Slint | 85 | 87 | 94 | 95 | `█████████░` 95 MiB |

Estas son **mediciones de Apple Silicon macOS**, no resultados multiplataforma. Las realizamos en un Mac arm64 (macOS 27.2.1) con una ventana de 1000 × 700 durante 176 lanzamientos (1 calentamiento y 10 mediciones por fila). El modo TDLib carga `libtdjson` 1.8.72 y ejecuta una breve comprobación del analizador de texto (`getTextEntities`).

Una salvedad importante: estas cifras miden el *physical footprint* de macOS (el coste real de memoria informado para un solo proceso) unos 3 segundos después del inicio. Todavía no indican la RAM en reposo a largo plazo, la velocidad de inicio, la fluidez del desplazamiento ni la sincronización de cuentas reales. Por eso Rust + Rune + TDLib es nuestro candidato principal, pero aún no la elección definitiva. Consulta el [informe completo del benchmark](benchmarks/2026-12-27-ram.md) y el [protocolo del benchmark](benchmarks/README.md) para más detalles.

<a id="how-it-works"></a>

## Cómo funciona

El modo demo y el modo Telegram real están completamente separados. Los mensajes de una cuenta real nunca se mezclan con los chats ficticios de demostración.

```mermaid
flowchart LR
    subgraph Demo["Demo sin conexión (--demo en Rune)"]
        A["Ejecutar prototipo de demo<br/>(o telerush-rune --demo)"] --> B["Chats locales ficticios<br/>(1.000 chats, sin red)"] --> C["Ventana de demo de macOS"]
    end

    subgraph Live["Cuenta real (predeterminada en Rune)"]
        D["Ejecutar TeleRush / telerush-rune"] --> E["TDLib local 1.8.72<br/>+ database.key local"] --> F["Servidores de Telegram"] --> G["Bandeja de entrada real"]
    end
```

Así se comparan actualmente los cuatro prototipos:

| Prototipo | Creado con | Barra lateral | Borradores | Modos |
| --- | --- | --- | --- | --- |
| [Rune](app/Cargo.toml) | Rust + Rune | Virtualizada (renderiza las filas visibles) | Guardados por chat | Inicio de sesión real (predeterminado) y `--demo` |
| [Blood](prototypes/blood/README.md) | Blood (`ui.app`, Clang 16+) | 1,000 botones (todos se crean al inicio) | Se borran al cambiar | Solo demo offline |
| [Iced](prototypes/iced/README.md) | Rust + Iced 0.14 (`tiny-skia`) | Lista desplazable | Se borran al cambiar | Solo demo offline |
| [Slint](prototypes/slint/README.md) | Rust + Slint 1.19.1 (`winit` + `FemtoVG`) | Lista desplazable | Se borran al cambiar | Solo demo offline (consulta la nota de licencia de Slint) |

<a id="inside-the-rune-app"></a>

## Dentro de la app Rune

Así organiza Rune su ventana de tres paneles en macOS:

```text
┌────────┬──────────────────────┬──────────────────────────────────────────┐
│  All   │  Search chats...     │  Chat Title         Older  Newer  Latest │
│ Unread ├──────────────────────┼──────────────────────────────────────────┤
│ Pinned │ [AB] Alice     10:42 │  ┌─────────────────────────┐             │
│ Drafts │      See you at 5!   │  │ Alice                   │             │
│  Mute  │                      │  │ Did you check the build?│             │
│        │ [CD] Dev Team  09:15 │  └─────────────────────────┘             │
│        │      Draft: Pushing  │                  ┌─────────────────────┐ │
│        │                      │                  │ You                 │ │
│        │ [EF] Notes     Mon   │                  │ Yep, 58 MiB on Mac. │ │
│        │      Saved locally   │                  └─────────────────────┘ │
│  Diag  │                      ├──────────────────────────────────────────┤
│  Sets  │                      │  Message...                      [Send]  │
└────────┴──────────────────────┴──────────────────────────────────────────┘
```

| Área | Funciones de Rune |
| --- | --- |
| Navegación y descubrimiento | Barra estrecha de carpetas (`All`, `Unread`, `Pinned`, `Drafts`, `Muted`, `Archived`), búsqueda de chats, búsqueda global de mensajes entre chats, búsqueda de **New chat** por contacto o `@username`, acceso directo a **Saved Messages**, ordenación, aviso del estado de conexión, estado en línea/última conexión y menús contextuales con clic derecho (fijar, silenciar, marcar como no leído, archivar, borrar borrador, copiar nombre). |
| Lectura y mensajería | Chats privados, Groups, Channels de solo lectura y Supergroup Forum Topics (borradores aislados por tema). Copia mediante selección arrastrada, entidades de texto enriquecido de TDLib (negrita, cursiva, código monoespaciado, bloques preformateados, spoiler, enlaces, menciones), formato markdown al enviar, responder/citar, selector de reenvío, reacciones rápidas con emoji, aviso de mensaje fijado, salto a un mensaje con resaltado, votación interactiva en encuestas, fijar/desfijar mensajes, Edit y Delete en el lugar, Join/Leave chat, sincronización de borradores del servidor y menús de burbuja con clic derecho. |
| Archivos, medios y seguridad | Chat Info con archivos compartidos, subida de fotos/documentos con texto, adjuntos mediante arrastrar y soltar, pegar imágenes del portapapeles (`Cmd+Shift+V` en macOS), miniaturas de fotos integradas y visor de imágenes (BMP + convertidores alternativos del OS en macOS, Linux y Windows), tarjetas Voice/Video/Video note/Sticker con descargas y **Open in player**, vistas previas seguras de texto de 16 KiB y confirmación antes de abrir cualquier enlace web. |
| Ajustes y diagnóstico | Settings local (`~/Library/Application Support/TeleRush/settings.json` en macOS) para apariencia, tamaño de texto, densidad, ancho de la barra lateral y atajo de envío, además del panel Resources & Diagnostics bajo demanda (`Cmd+Shift+D`). |

### Atajos de teclado

| Atajo | Función |
| --- | --- |
| `Cmd+1` a `Cmd+6` | Cambiar carpetas de la barra lateral (`All`, `Unread`, `Pinned`, `Drafts`, `Muted`, `Archived`) |
| `Alt+Up` / `Alt+Down` | Ir al chat anterior o siguiente de la lista filtrada |
| `Cmd+K` | Enfocar la búsqueda de chats (vuelve a la barra lateral en ventanas estrechas) |
| `Cmd+F` | Abrir y enfocar la búsqueda de mensajes dentro del chat |
| `Cmd+Shift+V` | Preparar una imagen PNG del portapapeles para enviarla (macOS) |
| `Cmd+,` | Abrir Settings |
| `Cmd+Shift+D` | Alternar Resources & Diagnostics |
| `Escape` | Cerrar el diálogo, visor, confirmación, Settings o Diagnostics abierto |

<a id="trying-your-real-telegram-account"></a>

## Probar tu cuenta real de Telegram

> [!CAUTION]
> Iniciar Rune sin `--demo` conecta tu cuenta real de Telegram. Los mensajes y archivos que envíes llegarán a personas reales, y cargar el historial o los medios usará tu conexión de red (o datos móviles). Si solo quieres explorar la interfaz, usa `--demo`.

1. Compila Rune como se indicó arriba y configura la [biblioteca TDLib local](native/tdlib/README.md). Comprueba que funciona con `./app/target/release/telerush-rune --tdlib-check` (esto no se conecta a Telegram).
2. Las compilaciones empaquetadas incluyen el par de API de la aplicación TeleRush durante la compilación. Las compilaciones desde código fuente pueden reutilizar un par de API existente guardado en Keychain; sin ninguno de los dos, esa compilación no se conectará.
3. Abre TeleRush (o ejecuta `./app/target/release/telerush-rune`):

   ```sh
   ./app/target/release/telerush-rune
   ```

4. Rune se conecta automáticamente al iniciarse. Una compilación con par integrado usa su par incorporado sin leer credenciales de API de Keychain y guarda localmente la clave de la base de datos TDLib en `~/Library/Application Support/TeleRush/database.key` (`0600`), por lo que no aparece una solicitud de Keychain para dicha clave. Si ya habías iniciado sesión, la sesión puede reabrirse sin escanear un nuevo QR.
5. Si aparece un código QR, abre Telegram en tu teléfono, ve a **Settings > Devices > Link Desktop Device** y escanéalo. Si utilizas verificación en dos pasos, introduce la contraseña solo en el campo de contraseña. Nunca compartas un QR de inicio de sesión ni una captura.

Al cerrar la ventana, la sesión queda lista para la próxima vez. Cerrar sesión solo confirma que TeleRush borró los datos localmente; no garantiza que la sesión se haya revocado en los servidores de Telegram. Revisa **Settings > Devices** en tu teléfono y finaliza cualquier sesión de TeleRush pendiente (aunque hayas cancelado un escaneo QR). Lee [SECURITY.md](SECURITY.md) antes de probar y [PRIVACY.md](PRIVACY.md) para saber cómo funcionan el almacenamiento local, la limpieza al cerrar sesión y las notificaciones.

<details>
<summary><strong>Consejos para la bandeja real, límites de archivos, confirmaciones de lectura y notificaciones</strong></summary>

Prueba primero **Saved Messages** para una comprobación privada y segura. Verifica el título del chat antes de enviar y luego mira el teléfono para confirmar que llegó el mensaje. Cierra la ventana, vuelve a abrirla con `--login` y pulsa **Connect** para probar la restauración de sesión.

La bandeja real admite chats privados, grupos normales, canales de difusión de solo lectura, temas de foros de supergrupos y chats archivados (`chatListArchive`). No admite Secret chats. Usa los controles del historial para cargar mensajes antiguos, saltar a un mensaje fijado/citado/encontrado en la búsqueda o volver a los mensajes recientes. Un hueco en el historial local no significa que Telegram haya borrado nada.

Las confirmaciones de lectura solo se envían para mensajes entrantes visibles en pantalla cuando la ventana Rune recupera el foco. Desplazarse mientras la ventana conserva el foco no envía una confirmación de lectura por ahora (detalles en [PRIVACY.md](PRIVACY.md)).

El tamaño de los archivos se comprueba antes de subirlos: hasta 10 MiB para fotos JPEG/PNG y 20 MiB para documentos. No modifiques el archivo hasta que termine la subida. Las descargas exportan hasta 20 MiB a `~/Downloads/TeleRush-*.download` (el límite se aplica al archivo exportado, no al tráfico de red total ni a la caché de TDLib). Trata los archivos recibidos como no confiables.

Las notificaciones de escritorio son opcionales y solo aparecen mientras TeleRush está abierto. Las alertas ocultan el remitente, el chat y el texto del mensaje. Si macOS bloquea el banner, revisa Focus y System Settings > Notifications. Las notificaciones locales de AppleScript pueden aparecer bajo Script Editor en vez de TeleRush.

</details>

## Opciones útiles

| Opción | Qué ocurre |
| --- | --- |
| `(no flags)` | En Blood, Iced y Slint, abre la demo offline. En Rune, abre directamente el acceso/chat y se conecta automáticamente (igual que `--login`). |
| `--demo` | En Rune, abre la demo offline con 1,000 chats ficticios (100,000 mensajes cada uno, 256 visibles a la vez). |
| `--empty` | Abre una ventana vacía de 1000 × 700 para comprobaciones de memoria base (funciona con los cuatro prototipos). |
| `--tdlib-check` | Ejecuta una breve prueba offline del analizador TDLib `getTextEntities` sin abrir una ventana (requiere la [compilación local de TDLib](native/tdlib/README.md)). |
| `--tdlib` | Ejecuta primero `--tdlib-check` y luego abre la demo offline. Sigue sin iniciar sesión en Telegram. |
| `--login` | Abre explícitamente la ventana de acceso/chat de Rune (ahora es el comportamiento predeterminado al iniciarlo sin opciones). |

## Estructura del proyecto y comprobaciones locales

```text
telerush/
├── prototypes/
│   ├── rune/        # Rust + Rune (candidato principal, incluye --login opcional)
│   ├── blood/       # Blood ui.app (consulta prototypes/blood/README.md)
│   ├── iced/        # Rust + Iced 0.14 (consulta prototypes/iced/README.md)
│   └── slint/       # Rust + Slint 1.19.1 (consulta prototypes/slint/README.md)
├── fixtures/        # Generador compartido de chats ficticios (consulta fixtures/README.md)
├── native/tdlib/    # Compilación local TDLib 1.8.72 y smoke test (consulta native/tdlib/README.md)
├── benchmarks/      # Muestreador de lanzamientos, runner e informes de RAM (consulta benchmarks/README.md)
├── docs/branding/   # Recursos de marca (wordmarks SVG, icono de app, vista previa social)
└── release/         # Empaquetado local offline y comprobaciones de licencia (consulta release/README.md)
```

Ejecuta estas comprobaciones offline rápidas desde la raíz del proyecto sin abrir ninguna ventana:

```sh
cargo test --offline --locked --manifest-path fixtures/Cargo.toml
python3 -B -m unittest discover -s benchmarks
```

También puedes recalcular los resúmenes del benchmark desde un CSV local sin iniciar aplicaciones: `python3 -B benchmarks/compare.py --summary <csv>`. Para compilar o probar cada prototipo por separado, consulta [CONTRIBUTING.md](CONTRIBUTING.md).

<a id="where-the-project-is-headed"></a>

## Hacia dónde va el proyecto

```mermaid
flowchart LR
    S1["1. Four offline demos<br/>& 176 RAM tests (Done)"] --> S2["2. Virtualize Blood<br/>sidebar (Next)"]
    S2 --> S3["3. Measure idle RAM,<br/>CPU & scroll speed"]
    S3 --> S4["4. Pick the final<br/>desktop toolkit"]
```

Si quieres colaborar, esto es lo que más necesitamos:

- Virtualizar la barra lateral de Blood para compararla justamente con Rune usando la misma lista de 1,000 chats.
- Medir RAM y CPU en reposo sostenido, tiempo de inicio y fluidez del desplazamiento.
- Probar la navegación por teclado y VoiceOver con la apariencia clara y oscura de macOS.

Consulta [ROADMAP.md](ROADMAP.md) para el plan completo, [CONTRIBUTING.md](CONTRIBUTING.md) para las reglas de compilación offline y [DESIGN.md](DESIGN.md) para las comprobaciones de interfaz.

## Documentación y enlaces

| Documento | Contenido |
| --- | --- |
| [ROADMAP.md](ROADMAP.md) | Qué está hecho, qué sigue y alcance de las pruebas reales |
| [DESIGN.md](DESIGN.md) | Colores, espaciado, controles de teclado y criterios de aceptación |
| [BRANDING.md](BRANDING.md) | Identidad oficial de marca, tokens de color, recursos del logo y pautas de voz |
| [CONTRIBUTING.md](CONTRIBUTING.md) | Reglas de compilación offline, comandos de prototipos y cómo informar cambios |
| [SECURITY.md](SECURITY.md) | Seguridad de cuentas, gestión de Keychain/API, datos locales e informes privados |
| [PRIVACY.md](PRIVACY.md) | Almacenamiento, sondeo de diagnósticos, limpieza al cerrar sesión y límites actuales |
| [CHANGELOG.md](CHANGELOG.md) | Estado alpha y actualizaciones de Rune aún no publicadas |
| [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md) | Expectativas de la comunidad |
| [benchmarks/2026-12-27-ram.md](benchmarks/2026-12-27-ram.md) | Informe completo del benchmark de RAM y detalles de configuración |
| [release/README.md](release/README.md) | Pasos de empaquetado local para Apple Silicon y lista de verificación de lanzamiento |

<a id="status-and-license"></a>

## Estado y licencia

TeleRush es un proyecto experimental en alpha inicial. GitHub Releases incluye artefactos para tres plataformas:

- **macOS (Apple Silicon, plataforma principal del benchmark):** `TeleRush-<tag>-arm64.dmg` y `TeleRush-<tag>-arm64.zip`, que contienen `TeleRush.app` (`io.github.fajrizky.telerush`). Las compilaciones tienen firma ad-hoc para pruebas personales; no están firmadas con Developer ID ni notarizadas por Apple.
- **Linux (`x86_64`, inicial/experimental):** `TeleRush-<tag>-linux-x86_64.tar.gz` (`telerush-rune` + `libtdjson.so`).
- **Windows (`x86_64`, inicial/experimental):** `TeleRush-<tag>-windows-x86_64.zip` (`telerush-rune.exe` + `tdjson.dll`).

Los checksums se publican junto a cada lanzamiento en `SHA256SUMS`. También puedes compilar localmente desde el código fuente con los comandos offline anteriores. Ten en cuenta que las compilaciones para Linux y Windows todavía no se han sometido a benchmarks ni a pruebas de sesiones reales con la misma profundidad que macOS Apple Silicon.

El proyecto está en `Fajrizky/telerush` y es de código abierto bajo la licencia [Apache-2.0](LICENSE). Si planeas distribuir por tu cuenta el prototipo Slint, consulta primero [prototypes/slint/README.md](prototypes/slint/README.md), ya que Slint tiene sus propias reglas de licencia.
