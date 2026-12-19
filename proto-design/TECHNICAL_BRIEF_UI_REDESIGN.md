# Brief Técnico Exhaustivo — Rediseño Integral de la UI de RustQ (`crates/rustq-ui`)

- **Repositorio:** `samuelrubiodev/rustq`
- **Rama de trabajo:** `ui/redesign` (creada desde `dev` en `81bca7c3`)
- **Crate afectado:** `crates/rustq-ui` (+ recursos en `resources/icons/` y `resources/locales/{es,en}.toml`)
- **Prototipo interactivo de referencia:** [`proto-design/rustq-prototype.html`](./rustq-prototype.html)
- **Sistema de diseño y tokens:** [`proto-design/DESIGN.md`](./DESIGN.md)

---

## 1. Contexto, Diagnóstico del Estado Actual y Alcance

### 1.1 Por qué se rediseña `crates/rustq-ui`
La implementación actual en `dev` presenta síntomas claros de diseño genérico (*AI slop*) que restan claridad y sensación de producto nativo:
1. **Exceso de cromo (5 capas antes del contenido):** `titlebar.rs` (`38 px`) + `sidebar.rs` (rail de `44 px`) + `render_inventory_pane` en `dashboard.rs` (`252 px`) + cabecera de VM + barra de 7 pestañas + `render_statusbar` (`28 px`).
2. **Tics visuales repetitivos:** barras laterales naranjas de `2 px` en filas seleccionadas y botones del rail, naranja saturado `#E85D04` aplicado sin jerarquía (logo `"R"`, badges, bordes, botones), grises planos sin profundidad (`#0E0E0E`, `#131313`) con bordes duros `#242424`.
3. **Modo General sobrecargado:** `render_general_tab` en `dashboard.rs` (~1.150 líneas) mezcla formularios largos, banners ruidosos y controles técnicos sin foco visual ni separación limpia entre usuario cotidiano (**Modo Simple**) y usuario técnico (**Modo Avanzado**).
4. **Fricción UX de hipervisor:** edición de parámetros en frío (CPU, RAM, TPM, SecureBoot) expuesta igual esté la VM detenida o en ejecución, sin indicar que en QEMU los cambios de hardware requieren reinicio.

### 1.2 Invariantes de Arquitectura (Qué NO tocar)
Este rediseño es **estrictamente de capa de presentación (`crates/rustq-ui`) y recursos (`resources/`)**:
- **NO modificar** lógica de negocio ni contratos de `crates/rustq-core`, `crates/rustq-compat`, `crates/rustq-qemu`, `crates/rustq-platform` ni `crates/rustq-runtime`.
- **NO alterar** `AppServices`, `CompatServices`, `VmSpec`, `LaunchPlan`, `CompatResolution`, `DiagnosisReport` ni `RecoverySession`.
- **NO introducir** dependencias pesadas ni crates de UI externos innecesarios; mantener GPUI puro (`gpui`, `gpui_platform`) con los patrones del workspace.
- **Mantener 100 % de la funcionalidad existente:** creación de VMs, detección automática de ISO y asistente Windows 11, diagnósticos y recuperación de `rustq-compat`, snapshots, almacenamiento, red/reenvío de puertos, logs QEMU/QMP, descargas de runtime e i18n (`es.toml` / `en.toml`).

---

## 2. Arquitectura Visual Aprobada y Coherencia Simple ↔ Avanzado

El diseño aprobado fusiona dos cualidades que deben convivir en toda la aplicación:
1. **Serenidad espacial nativa** (sidebar flotante *inset*, viewport protagonista con relación `16:10`, bordes *hairline* `rgba`, sin cajas anidadas).
2. **Controles táctiles de precisión** (miniaturas visuales por SO, sliders discretos con relleno terracota activo, switches limpios y tema claro cerámica cálida con física real de elevación).

### 2.1 Regla de Oro de Coherencia entre Modos
**Modo Simple y Modo Avanzado son la MISMA aplicación**, con idéntica ventana, idéntico sidebar *inset*, idéntica altura de cabecera (`min_h: 50 px`, sin salto vertical al alternar) e idéntico acento terracota (`#CC6334` oscuro / `#C05626` claro):

| Aspecto | Modo Simple (`advanced_mode == false`) | Modo Avanzado (`advanced_mode == true`) |
| :--- | :--- | :--- |
| **Sidebar** | Idéntico: marca + búsqueda + lista con miniaturas `56×36 px` + nav + selector `Simple \| Avanzado` al pie | Idéntico |
| **Cabecera de VM** | Título + pill clicable `rustq-compat` + línea `● Estado · uptime` + accesos rápidos (**ISO/CD**, Red, Carpetas) + CTA primario contextual | Título + pill clicable `rustq-compat` + línea `● Estado · uptime` + `Pausar`, `Apagar` y CTA primario contextual |
| **CTA Primario (Terracota)** | **Sin botón "Console"**. Detenida → **`Iniciar`** · En ejecución → **`Abrir pantalla`** · Pausada → **`Reanudar`** | Detenida → **`Iniciar`** · En ejecución → **`Abrir pantalla`** (o `Consola` solo si la VM es headless/sin GPU) · Pausada → **`Reanudar`** |
| **Navegación de detalle** | Ninguna (vista única limpia) | Barra segmentada: `Resumen · Hardware · Almacenamiento · Snapshots · Red · Logs` |
| **Cuerpo principal** | Viewport protagonista `16:10` con barra flotante (`Pausar · Apagar · Snapshot · Pantalla completa`) + franja inferior sin cajas con micro-iconos (`vCPU · RAM · Disco · Acelerador · Firmware`) + `Editar specs ›` | `Resumen` / `Hardware`: split `55% / 45%` (izq: preview `16:10` + barra plegable `LaunchPlan & comando QEMU`; der: sliders discretos CPU/RAM + barra disco + toggles 2×2). `Almacenamiento`, `Snapshots`, `Red`, `Logs`: **ancho completo** |
| **Comportamiento de `Editar specs ›`** | Abre popover/sheet rápido (vCPU, RAM, ISO) **sin expulsar** al usuario al Modo Avanzado (con enlace discreto *"Más opciones en Avanzado →"*) | No aplica (ya está en vista con pestañas) |

### 2.2 Máquina de Estados de Ciclo de Vida de la VM
Todos los controles deben reflejar honestamente el estado real de la VM:
- **`Stopped` (Detenida):** punto gris apagado; viewport muestra velo oscuro discreto (`rgba(12,12,16,0.74)`) con CTA centrado `Iniciar <Nombre>`; cabecera muestra `Iniciar`; hardware editable directamente.
- **`Starting` (Iniciando):** deshabilita doble clic en `Iniciar`, muestra estado `Iniciando…`.
- **`Running` (En ejecución):** punto verde (`theme.success`); línea `En ejecución · HH:MM:SS`; cabecera muestra `Abrir pantalla` (Simple) o `Pausar` + `Apagar` + `Abrir pantalla` (Avanzado); en Hardware aparece el aviso discreto de edición en frío (ver §6.5).
- **`Paused` (Pausada):** punto ámbar (`theme.warning`); CTA primario cambia a `Reanudar`.
- **`Stopping` (Apagando ACPI):** feedback visual mientras QEMU procesa `system_powerdown`, ofreciendo opción secundaria `Forzar apagado` (`theme.danger`) si el huésped no responde.
- **`PreflightBlocked` (Error de compatibilidad):** la pill `rustq-compat` pasa a severidad roja (`danger`), muestra icono `✕`, y al hacer clic abre el popover con el diagnóstico exacto y las acciones de recuperación de `rustq-compat`.

---

## 3. Especificación Completa de `crates/rustq-ui/src/theme.rs`

Reemplazar la paleta plana actual por esta estructura completa (`Hsla` precalculado). Todos los colores han sido verificados para cumplir contraste AA (`text_muted` > 4.6:1 en oscuro y claro) y física óptica correcta en Modo Claro (ranuras hundidas más oscuras `#E7E4DC`, elementos elevados en blanco puro `#FFFFFF`, marco de monitor siempre oscuro `#18181B`).

```rust
use gpui::{Hsla, Pixels, WindowAppearance, px, rgb, rgba};
use rustq_core::ThemeMode;

pub struct Tokens;

impl Tokens {
    pub const CHROME_HEIGHT: Pixels = px(30.0);
    pub const SIDEBAR_WIDTH: Pixels = px(252.0);
    pub const WINDOW_PADDING: Pixels = px(10.0);
    pub const WORKSPACE_GAP: Pixels = px(14.0);
    pub const HEADER_MIN_HEIGHT: Pixels = px(50.0);

    pub const RADIUS_SIDEBAR: Pixels = px(11.0);
    pub const RADIUS_PANEL: Pixels = px(10.0);
    pub const RADIUS_CONTROL: Pixels = px(8.0);
    pub const RADIUS_SM: Pixels = px(6.0);
    pub const RADIUS_PILL: Pixels = px(999.0);

    pub const THUMB_W: Pixels = px(56.0);
    pub const THUMB_H: Pixels = px(36.0);
}

#[derive(Debug, Clone, Copy)]
pub struct ThemePalette {
    pub is_dark: bool,

    // Superficies principales
    pub app_bg: Hsla,            // Fondo raíz de ventana
    pub sidebar_bg: Hsla,        // Sidebar inset y paneles suaves (SoftPanel)
    pub surface: Hsla,           // Botones secundarios y cards
    pub surface_elevated: Hsla,  // Fila seleccionada, tab activa, popover
    pub surface_hover: Hsla,
    pub surface_active: Hsla,
    pub control_bg: Hsla,        // Ranuras hundidas (segmented controls, search dark)
    pub bezel_bg: Hsla,          // Marco físico del viewport VM (oscuro en ambos temas)

    // Terminal / LaunchPlan / Barra flotante (siempre oscuros para legibilidad)
    pub terminal_bg: Hsla,
    pub terminal_fg: Hsla,
    pub terminal_muted: Hsla,
    pub pill_float_bg: Hsla,
    pub pill_float_fg: Hsla,
    pub pill_float_border: Hsla,

    // Bordes hairline y brillo superior especular (1px quad)
    pub border: Hsla,
    pub border_subtle: Hsla,
    pub border_strong: Hsla,
    pub top_specular: Hsla,

    // Tipografía
    pub text_primary: Hsla,
    pub text_secondary: Hsla,
    pub text_muted: Hsla,
    pub text_on_accent: Hsla,

    // Acento Terracota (reservado a CTA principal, slider fill y switches ON)
    pub accent: Hsla,
    pub accent_hover: Hsla,
    pub accent_subtle: Hsla,
    pub accent_border: Hsla,

    // Semánticos
    pub success: Hsla,
    pub success_fg: Hsla,
    pub success_text: Hsla,
    pub success_subtle: Hsla,
    pub success_border: Hsla,

    pub warning: Hsla,
    pub warning_fg: Hsla,
    pub warning_text: Hsla,
    pub warning_subtle: Hsla,
    pub warning_border: Hsla,

    pub danger: Hsla,
    pub danger_subtle: Hsla,
    pub info: Hsla,
    pub info_subtle: Hsla,

    // Controles táctiles y foco
    pub slider_track: Hsla,
    pub slider_thumb_bg: Hsla,
    pub slider_thumb_ring: Hsla,
    pub switch_knob_off: Hsla,
    pub switch_knob_on: Hsla,
    pub focus_ring: Hsla,
}
```

### Valores exactos para `ThemePalette::dark()` y `ThemePalette::light()`
- **Dark (Obsidian):**
  - `app_bg: rgb(0x151518)`, `sidebar_bg: rgb(0x1D1D21)`, `surface: rgb(0x232328)`, `surface_elevated: rgb(0x2C2C33)`, `surface_hover: rgb(0x26262D)`, `surface_active: rgb(0x34343D)`, `control_bg: rgb(0x17171B)`, `bezel_bg: rgb(0x1B1B1F)`
  - `terminal_bg: rgb(0x111114)`, `terminal_fg: rgb(0xD4D4D8)`, `terminal_muted: rgb(0x86868F)`
  - `pill_float_bg: rgba(0x141418D6)`, `pill_float_fg: rgb(0xF4F4F5)`, `pill_float_border: rgba(0xFFFFFF24)`
  - `border: rgba(0xFFFFFF14)`, `border_subtle: rgba(0xFFFFFF0C)`, `border_strong: rgba(0xFFFFFF24)`, `top_specular: rgba(0xFFFFFF0F)`
  - `text_primary: rgb(0xF4F4F5)`, `text_secondary: rgb(0xA6A6B0)`, `text_muted: rgb(0x888893)`, `text_on_accent: rgb(0xFFFFFF)`
  - `accent: rgb(0xCC6334)`, `accent_hover: rgb(0xDA6F3E)`, `accent_subtle: rgba(0xCC633426)`, `accent_border: rgba(0xCC633457)`
  - `success: rgb(0x34D399)`, `success_fg: rgb(0x0A1F14)`, `success_text: rgb(0x86EFAC)`, `success_subtle: rgba(0x22C55E1F)`, `success_border: rgba(0x4ADE802E)`
  - `warning: rgb(0xFBBF24)`, `warning_fg: rgb(0x261904)`, `warning_text: rgb(0xFDE68A)`, `warning_subtle: rgba(0xF59E0B1F)`, `warning_border: rgba(0xFBBF2438)`
  - `danger: rgb(0xF87171)`, `danger_subtle: rgba(0xEF444424)`, `info: rgb(0x60A5FA)`, `info_subtle: rgba(0x60A5FA20)`
  - `slider_track: rgb(0x313139)`, `slider_thumb_bg: rgb(0x27272D)`, `slider_thumb_ring: rgb(0xE4E4E7)`, `switch_knob_off: rgb(0x9E9EA8)`, `switch_knob_on: rgb(0xFFFFFF)`, `focus_ring: rgba(0xCC63348C)`
- **Light (Warm Ceramic):**
  - `app_bg: rgb(0xFAF9F6)`, `sidebar_bg: rgb(0xF1EFEA)`, `surface: rgb(0xFFFFFF)`, `surface_elevated: rgb(0xFFFFFF)`, `surface_hover: rgb(0xE8E5DE)`, `surface_active: rgb(0xE2DED5)`, `control_bg: rgb(0xE7E4DC)`, `bezel_bg: rgb(0x18181B)`
  - `terminal_bg: rgb(0x17171A)`, `terminal_fg: rgb(0xE4E4E7)`, `terminal_muted: rgb(0x9A9AA6)`
  - `pill_float_bg: rgba(0x141418D6)`, `pill_float_fg: rgb(0xF4F4F5)`, `pill_float_border: rgba(0xFFFFFF26)`
  - `border: rgba(0x18181B17)`, `border_subtle: rgba(0x18181B0E)`, `border_strong: rgba(0x18181B29)`, `top_specular: rgba(0xFFFFFFE6)`
  - `text_primary: rgb(0x18181B)`, `text_secondary: rgb(0x524E49)`, `text_muted: rgb(0x706B63)`, `text_on_accent: rgb(0xFFFDFB)`
  - `accent: rgb(0xC05626)`, `accent_hover: rgb(0xAA4A1F)`, `accent_subtle: rgba(0xC056261C)`, `accent_border: rgba(0xC0562647)`
  - `success: rgb(0x16A34A)`, `success_fg: rgb(0xFFFFFF)`, `success_text: rgb(0x166534)`, `success_subtle: rgba(0x16A34A1A)`, `success_border: rgba(0x16A34A33)`
  - `warning: rgb(0xD97706)`, `warning_fg: rgb(0xFFFFFF)`, `warning_text: rgb(0x92400E)`, `warning_subtle: rgba(0xD977061C)`, `warning_border: rgba(0xD9770638)`
  - `danger: rgb(0xDC2626)`, `danger_subtle: rgba(0xDC26261A)`, `info: rgb(0x2563EB)`, `info_subtle: rgba(0x2563EB18)`
  - `slider_track: rgb(0xDDD9D0)`, `slider_thumb_bg: rgb(0xFFFFFF)`, `slider_thumb_ring: rgb(0x18181B)`, `switch_knob_off: rgb(0xFFFFFF)`, `switch_knob_on: rgb(0xFFFFFF)`, `focus_ring: rgba(0xC0562673)`

---

## 4. Cromo de Ventana Multiplataforma (`lib.rs`, `views/titlebar.rs`, `app.rs`)

### 4.1 `crates/rustq-ui/src/lib.rs`
- Mantener `window_min_size: Some(size(px(960.0), px(640.0)))`.
- En `TitlebarOptions`:
  - `#[cfg(target_os = "macos")]`: `traffic_light_position: Some(point(px(22.0), px(18.0)))` y `appears_transparent: true`.
  - `#[cfg(not(target_os = "macos"))]`: `traffic_light_position: None` y `appears_transparent: true`.

### 4.2 `crates/rustq-ui/src/views/titlebar.rs`
- Reducir la altura de `38 px` a **`30 px` (`Tokens::CHROME_HEIGHT`)** y **eliminar el `border_b_1()`** para evitar sensación de doble cabecera.
- Izquierda (zona `.flex_1().window_control_area(WindowControlArea::Drag)`):
  - En Windows/Linux: texto discreto `10.5 px` en `theme.text_muted` con el estado del motor QEMU y el host (ej. `QEMU 9.2.1 · Host Windows 11 (WHPX)`), absorbiendo la información útil del antiguo `render_statusbar` que se elimina por completo.
  - En macOS: dejar hueco limpio a la izquierda (~`76 px`) para los semáforos reales de `NSWindow` (nunca pintar semáforos falsos).
- Derecha (`#[cfg(not(target_os = "macos"))]`): botones `—`, `□`, `×` (`34×24 px`, `rounded(px(5.0))`) con `WindowControlArea::Min`, `WindowControlArea::Max` y `WindowControlArea::Close` (hover rojo `#DC2626` solo en `×`).
- **Eliminar** el botón `"R"` gigante y la pill `Simple / Avanzado` de `titlebar.rs` (el selector de modo vive ahora en la base del sidebar).

---

## 5. Layout Raíz y Sidebar Unificado *Inset* (`app.rs` + `views/sidebar.rs`)

### 5.1 Árbol Raíz en `impl Render for RustQApp` (`app.rs`)
```rust
div()
    .flex()
    .flex_col()
    .size_full()
    .bg(theme.app_bg)
    .text_color(theme.text_primary)
    // 1. Banda superior fina (30px, arrastrable)
    .child(views::titlebar::render_titlebar(self, &theme, window, cx))
    // 2. Cuerpo principal con padding 0 10px 10px y gap 14px
    .child(
        div()
            .flex()
            .flex_1()
            .min_h_0() // INVARIANTE TAFFY OBLIGATORIA
            .px(Tokens::WINDOW_PADDING)
            .pb(Tokens::WINDOW_PADDING)
            .gap(Tokens::WORKSPACE_GAP)
            // Sidebar inset unificado (252px)
            .child(views::sidebar::render_sidebar(self, &theme, cx))
            // Workspace principal
            .child(
                div()
                    .flex_1()
                    .min_w_0() // INVARIANTE TAFFY OBLIGATORIA
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .child(/* Dashboard | CreateVm | Downloads | Settings */)
            )
    )
// SIN render_statusbar() al pie
```

### 5.2 Sidebar Unificado (`views/sidebar.rs`)
Absorbe `render_inventory_pane` de `dashboard.rs` y elimina el rail de `44 px`:
1. **Contenedor:** `w(Tokens::SIDEBAR_WIDTH)`, `h_full()`, `flex_shrink_0()`, `relative()`, `overflow_hidden()`, `rounded(Tokens::RADIUS_SIDEBAR)`, `bg(theme.sidebar_bg)`, `border_1()`, `border_color(theme.border)`, `p(px(12.0))`, `gap(px(12.0))`.
2. **Quad especular superior de 1 px** (sustituye a `inset box-shadow` no soportado por GPUI):
   ```rust
   div().absolute().top_0().left_0().right_0().h(px(1.0)).bg(theme.top_specular)
   ```
3. **Fila de marca:** icono de chip/logo `20×20` + `"RustQ"` (`15.5 px`, `FontWeight::SEMIBOLD`) a la izquierda; botón fantasma de tema (`26×26`, icono sol/luna, sin borde) a la derecha.
4. **Buscador:** `h(px(32.0))`, `rounded(Tokens::RADIUS_CONTROL)`, fondo `theme.control_bg` (dark) o `theme.surface` (light), icono lupa + `app.inventory_filter_input.clone()`.
5. **Lista scrollable de VMs (`flex_1().min_h_0().overflow_y_scroll()`):**
   - Cada fila (`px(10.0)`, `py(px(9.0))`, `rounded(px(10.0))`, `gap(px(12.0))`):
     - Izquierda (`flex_1().min_w_0()`): nombre de la VM (`13.5 px`, `FontWeight::MEDIUM`, `.truncate()`) + sublínea con punto de estado `6×6` (`success` / `warning` / `text_muted`) y etiqueta (`En ejecución` / `Pausada` / `Detenida`).
     - Derecha: miniatura `56×36 px` (`rounded(px(6.0))`) según `GuestOsProfile` (assets SVG embebidos en `resources/icons/os-*.svg` o último `RenderImage` en caché si está corriendo).
   - Fila seleccionada: `bg(theme.surface_elevated)` + `border_1().border_color(theme.border)` + `BoxShadow` suave en modo claro. **PROHIBIDA la barra vertical naranja de 2 px.**
6. **Divisor hairline** (`h(px(1.0)).bg(theme.border_subtle)`).
7. **Navegación secundaria:** 3 filas limpias (`+ Nueva máquina`, `Descargas e ISOs`, `Ajustes`).
8. **Selector segmentado de modo al pie:** contenedor `bg(theme.control_bg)`, `p(px(3.0))`, `rounded(px(9.0))`, con 2 botones `flex_1()` (`Simple` | `Avanzado`); el activo usa `bg(theme.surface_elevated)` y `text_primary`.

---

## 6. Inventario de Componentes GPUI (`components.rs` y nuevos módulos)

### 6.1 Frontera `RenderOnce` vs `Entity<T> + Render`
Para sostener 120 FPS y evitar re-layouts innecesarios de Taffy:
- **Stateless (`#[derive(IntoElement)]` + `RenderOnce`):** `CompatPill`, `ToggleCard`, `SoftPanel`, `FieldRow`, `SegmentedControl`, `VmThumbnail`, `IconButton`.
- **Stateful (`Entity<T>` + `Render`):**
  - `TactileSlider` (`crates/rustq-ui/src/tactile_slider.rs`): gestiona drag de ratón a nivel ventana, foco (`FocusHandle`) y teclado (`Left`/`Right`/`Home`/`End`).
  - `VmDisplayView` (cuando exista framebuffer vivo): recibe `Arc<RenderImage>` a 30–60 FPS liberando el anterior con `window.drop_image(...)`, aislado del árbol del dashboard.
  - `UptimeBadge`: actualiza el contador `HH:MM:SS` cada 1 s sin invalidar toda la ventana.
  - `LogsTabView`: virtualizado con `uniform_list` + `UniformListScrollHandle`.

### 6.2 `CompatPill` + `CompatPreflightPopover` (Integración con `rustq-compat`)
- Sustituye al banner ancho de `compat_ui.rs` en el caso feliz.
- **Severidades:**
  - `LaunchReadiness::Ready` → fondo `success_subtle`, borde `success_border`, círculo sólido `15×15` `success` con icono `✓` en `success_fg`.
  - `LaunchReadiness::ReadyWithWarnings` → fondo `warning_subtle`, borde `warning_border`, círculo sólido `15×15` `warning` con icono `!` en `warning_fg`.
  - `LaunchReadiness::Blocked` → fondo `danger_subtle`, borde `danger`, círculo sólido `15×15` `danger` con `✕`.
- **Interacción:** hacer clic alterna `app.compat_popover_open: bool`, mostrando un popover flotante (`absolute().top(px(56.0)).left_0().w(px(390.0)).occlude()`) con:
  1. Lista de verificaciones preflight (acelerador, firmware, `swtpm`, disco, VirtIO).
  2. Si hay `DiagnosisReport` o `RecoverySession` en `app.vm_diagnoses` / `app.vm_recovery_sessions`, botones de recuperación directa en 1 clic (reutilizando los handlers ya existentes en `app_compat_ops.rs`).

### 6.3 `TactileSlider` (Discreto, Matemáticamente Honesto, GPUI-native)
- **Paradas discretas (NUNCA escalas lineales con ticks desalineados):**
  - `CPU_STOPS: &[u16] = &[1, 2, 4, 6, 8, 12, 16]` (filtrando hasta `app.capabilities.logical_cpus`).
  - `RAM_STOPS_GIB: &[u32] = &[2, 4, 8, 16, 24, 32]` (filtrando hasta el 80 % de RAM del host si se conoce).
- **Renderizado en GPUI:**
  - Contenedor hit-target `h(px(24.0)).relative().flex().items_center().cursor_pointer()`.
  - Track base `w_full().h(px(5.0)).rounded_full().bg(theme.slider_track)`.
  - Relleno activo `absolute().left_0().h(px(5.0)).w(relative(pct)).rounded_full().bg(theme.accent)`.
  - Thumb `absolute().left(relative(pct)).ml(px(-7.5)).size(px(15.0)).rounded_full().bg(theme.slider_thumb_bg).border_2().border_color(theme.slider_thumb_ring)` + `BoxShadow` exterior.
  - Medir `Bounds<Pixels>` del track con `canvas()` para mapear `event.position.x` al índice más cercano en `on_mouse_down` y `on_mouse_move` (capturando drag hasta `on_mouse_up`).
  - Fila inferior de etiquetas con `flex().justify_between()`, donde el índice activo resalta en `theme.text_primary` + `FontWeight::SEMIBOLD`. Como los stops están indexados uniformemente `0..N-1`, el thumb cae **exactamente sobre cada etiqueta**.

### 6.4 `ToggleCard` y `Switch` (100 % Flexbox, Cero CSS Grid ni `translateX`)
- Agrupar los 4 toggles (`VirtIO Display`, `TPM 2.0`, `SecureBoot`, `Red Puente`) en 2 filas Flexbox:
  ```rust
  div().flex().flex_col().gap(px(8.0)).children(
      toggles.chunks(2).map(|row| {
          div().flex().gap(px(8.0)).children(
              row.iter().map(|item| render_toggle_card(item, theme).flex_1().min_w_0())
          )
      })
  )
  ```
- Switch sin `translateX`:
  ```rust
  div()
      .w(px(30.0)).h(px(17.0)).rounded_full().p(px(2.0))
      .bg(if checked { theme.accent } else { theme.slider_track })
      .flex().items_center()
      .when(checked, |el| el.justify_end())
      .when(!checked, |el| el.justify_start())
      .child(
          div()
              .size(px(13.0)).rounded_full()
              .bg(if checked { theme.switch_knob_on } else { theme.switch_knob_off })
      )
  ```

### 6.5 Modelo de Edición En Frío vs En Vivo (`ColdEditNoticeBar`)
- Añadir en `RustQApp` un estado ligero `pending_hardware_vm_id: Option<String>` (o comparar `edit_draft` vs `active_launches[vm.id].plan`).
- Cuando `is_running == true` y se abre la pestaña `Hardware`:
  - Sin cambios aún: mostrar franja discreta (`bg(theme.sidebar_bg)`, `border(theme.border)`): *"VM en ejecución · los cambios de hardware aplican al reiniciar"*.
  - Con cambios modificados: la franja pasa a `bg(theme.accent_subtle)` + `border(theme.accent_border)` con texto *"Cambios pendientes (aplican al reiniciar)"* y dos botones compactos: `Aplicar y reiniciar` (acento terracota) y `Descartar`.

### 6.6 Barra Flotante sobre el Viewport (Sin `translateX`)
```rust
div()
    .absolute().bottom(px(36.0)).left_0().right_0()
    .flex().justify_center()
    .child(
        div()
            .occlude()
            .on_mouse_down(|_, _, cx| cx.stop_propagation())
            .flex().items_center().gap(px(2.0))
            .px(px(5.0)).py(px(4.0))
            .rounded_full()
            .bg(theme.pill_float_bg)
            .border_1().border_color(theme.pill_float_border)
            .shadow(vec![/* drop shadow 0 12px 32px rgba(0,0,0,0.5) */])
            // Botones con icono 13px + texto: Pausar, Apagar, Snapshot, Pantalla completa
    )
```

---

## 7. Refactorización Pantalla por Pantalla

1. **`views/dashboard.rs`:**
   - Eliminar `render_inventory_pane` (movido a `views/sidebar.rs`).
   - Extraer `render_vm_header` compartido por Simple y Avanzado (altura constante `min_h(px(50.0))`, siempre incluye `CompatPill` y la línea `● Estado · uptime`).
   - `render_simple_stage`:
     - Cabecera con 3 botones de icono rápidos (`ISO/CD` con badge numérico si hay ISO montada, `Red`, `Carpetas compartidas`) + CTA primario (`Iniciar` / `Abrir pantalla` / `Reanudar`). **Nunca mostrar `Console` aquí.**
     - Viewport 16:10 protagonista + barra flotante (si `is_running`).
     - Franja inferior sin cajas con micro-iconos (`vCPU · RAM · Disco · Acelerador · Firmware`) + `Editar specs ›` (abre popover ligero con vCPU, RAM e ISO sin cambiar el modo global a Avanzado).
   - `render_advanced_stage`:
     - Barra segmentada (`Resumen · Hardware · Almacenamiento · Snapshots · Red · Logs`).
     - En `Resumen` y `Hardware`: split `w(relative(0.55))` / `flex_1()` con `min_w_0().min_h_0()`. El viewport izquierdo **no** debe estirarse a 1:1: fijar relación panorámica (`16:10` / altura controlada) y colocar debajo la tarjeta plegable `LaunchPlan y comando QEMU` (chevron clicable + comando + `Copiar`).
     - En `Almacenamiento`, `Snapshots`, `Red` y `Logs`: **ancho completo** (`flex_1().min_h_0().overflow_y_scroll()`), incluyendo montaje/expulsión de ISO en caliente en `Almacenamiento` y vista virtualizada con `uniform_list` en `Logs`.
   - `render_empty_workspace`: diseño sereno centrado cuando `app.machines.is_empty()`, con 1 CTA principal `+ Nueva máquina` y sin listas numeradas rígidas.
2. **`views/create_vm.rs`:** mantener el asistente inteligente con detección automática de ISO (`iso_facts_cache` y perfil Windows 11 VirtIO/TPM), pero usando `SoftPanel`, `FieldRow`, `CompatPill` y `TactileSlider` en lugar de tarjetas genéricas.
3. **`views/downloads.rs` y `views/settings.rs`:** adoptar `SoftPanel` + `FieldRow` + `CompatPill` para el estado del motor QEMU y verificación SHA-256.

---

## 8. Plan de Implementación por Fases (Secuencia Recomendada)

Cada fase debe compilar y pasar `cargo test --workspace` antes de avanzar a la siguiente:

- **Fase 1 — Tokens y Assets (`theme.rs`, `assets.rs`, `resources/icons/`):**
  - Implementar `ThemePalette` y `Tokens` completos (§3).
  - Añadir/actualizar SVGs lineales (`1.75 px` stroke) faltantes: `disc.svg` (ISO), `globe.svg` (Red), `camera.svg` (Snapshot), `maximize-2.svg`, `pause.svg`, `power.svg`, `edit-2.svg`, `chevron-down.svg`, y miniaturas `os-windows.svg`, `os-ubuntu.svg`, `os-linux.svg`.
- **Fase 2 — Cromo Multiplataforma y Sidebar Unificado (`lib.rs`, `titlebar.rs`, `sidebar.rs`, `app.rs`):**
  - Implementar cromo `30 px` adaptativo Windows/Linux/macOS y eliminar `render_statusbar`.
  - Migrar `render_inventory_pane` a `sidebar.rs` con estilo flotante *inset*, miniaturas `56×36 px` y selector `Simple | Avanzado` al pie.
  - Verificar que `min_h_0()` y `min_w_0()` están presentes en toda la cadena flex.
- **Fase 3 — Primitivos Táctiles (`components.rs`, `tactile_slider.rs`):**
  - Crear `CompatPill`, `ToggleCard`, `SoftPanel`, `FieldRow`, `SegmentedControl` (`RenderOnce`) y `TactileSlider` (`Entity` con paradas discretas y drag).
- **Fase 4 — Dashboard Simple y Avanzado (`dashboard.rs`, `compat_ui.rs`):**
  - Implementar `render_vm_header`, `CompatPreflightPopover`, `render_simple_stage` (sin `Console`) y `render_advanced_stage` (split `55/45`, viewport `16:10`, `LaunchPlan` plegable y `ColdEditNoticeBar`).
- **Fase 5 — Resto de Pestañas y Vistas (`storage_snapshots.rs`, `network_logs.rs`, `create_vm.rs`, `downloads.rs`, `settings.rs`, `locales/`):**
  - Migrar `Storage`, `Snapshots`, `Network`, `Logs` (ancho completo + `uniform_list`) y las vistas secundarias a `SoftPanel` + `FieldRow`.
  - Añadir/actualizar claves nuevas en `resources/locales/es.toml` y `resources/locales/en.toml`.
- **Fase 6 — Teclado, Accesibilidad y Verificación Final:**
  - Atajos `Ctrl/Cmd+K` (enfocar búsqueda), `Ctrl/Cmd+N` (nueva VM), `Ctrl/Cmd+1..6` (pestañas avanzadas), `focus_ring` visible y liberación de foco en viewport.
  - Ejecutar:
    ```bash
    cargo fmt --all -- --check
    cargo clippy --workspace --all-targets -- -D warnings
    cargo test --workspace
    ```

---

## 9. Checklist de Aceptación Visual (Anti-Slop Gate)

Antes de hacer merge de `ui/redesign` a `dev`, verificar manualmente en Windows (y macOS/Linux si disponible) tanto en **Tema Oscuro** como en **Tema Claro**:
- [ ] Cero barras laterales naranjas de `2 px` en ningún elemento.
- [ ] Cero semáforos macOS dibujados manualmente en Windows/Linux; `— □ ×` funcionales y banda superior arrastrable.
- [ ] En Modo Simple **no existe** el botón `Console`; aparece `Iniciar` (detenida) o `Abrir pantalla` (en ejecución).
- [ ] En Modo Claro, los controles segmentados tienen fondo hundido `#E7E4DC` y pestaña activa blanca `#FFFFFF` con sombra sutil; el marco del viewport es oscuro `#18181B`.
- [ ] Cambiar entre `Simple` y `Avanzado` no provoca salto vertical en la cabecera de la VM.
- [ ] En `Hardware`, el thumb de cada slider cae exactamente alineado sobre su etiqueta numérica y el aviso de edición en frío aparece cuando la VM está en ejecución.
- [ ] Hacer clic en la pill `rustq-compat` abre el popover de preflight y muestra acciones de recuperación cuando existen diagnósticos.
- [ ] La ventana responde limpiamente en el tamaño mínimo (`960×640 px`) sin solapamientos ni desbordamientos.
