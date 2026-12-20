# RustQ Design System (`DESIGN.md` v2) — Web → GPUI

Especificación de diseño auditada (Craft Visual + UX Hipervisor QEMU + Ingeniería GPUI) para **RustQ** (`samuelrubiodev/rustq`, `crates/rustq-ui`).

---

## 1. Principios Anti-Slop y Coherencia Simple ↔ Avanzado

1. **Un único sidebar flotante *inset* (`252 px`):** agrupa marca, búsqueda, lista de VMs con miniaturas de SO (`56×36 px`), navegación secundaria y control segmentado `Simple | Avanzado`. Se eliminan el rail de 44 px y la barra de estado inferior fija.
2. **Cromo nativo por plataforma (cero semáforos macOS falsos):**
   - **Windows / Linux (CSD):** banda superior arrastrable fina (`30 px`, `.window_control_area(WindowControlArea::Drag)`) con controles nativos `— □ ×` a la derecha (`WindowControlArea::Min | Max | Close`).
   - **macOS:** `TitlebarOptions { appears_transparent: true, traffic_light_position: Some(point(px(22.0), px(22.0))) }` reservando espacio superior izquierdo en el sidebar.
3. **Progresión coherente Simple ↔ Avanzado:**
   - **Modo Simple:** sin `Console` ni flags QEMU. CTA primario contextual (`Iniciar` si detenida / `Abrir pantalla` si en ejecución), pill clicable de `rustq-compat` (con popover de diagnóstico preflight y recuperación en 1 clic), accesos rápidos de **ISO/CD**, Red y Carpetas, viewport protagonista 16:10 con barra flotante con iconos y franja inferior de specs con micro-iconos.
   - **Modo Avanzado:** exactamente la misma ventana, cabecera de altura constante (`● En ejecución · uptime` siempre visible) y mismo acento terracota. Añade barra segmentada (`Resumen · Hardware · Almacenamiento · Snapshots · Red · Logs`), preview bloqueado a `16:10` + barra plegable `LaunchPlan`, sliders discretos con relleno terracota y aviso explícito de **edición en frío** (*"cambios de hardware aplican al reiniciar"* + barra inline `Aplicar / Descartar`).
   - **Layout por pestaña:** `Resumen` y `Hardware` usan split `55% / 45%`; `Almacenamiento` (con montaje/expulsión ISO en caliente vía QMP), `Snapshots`, `Red` y `Logs` (QEMU + QMP + Serial) ocupan ancho completo.
4. **Física óptica del Modo Claro:** ranuras hundidas (`.mode-segmented`, `.adv-tabs`) en cerámica más oscura (`#E7E4DC`); pestañas activas y fila seleccionada en blanco puro (`#FFFFFF`) con micro-sombra. El marco del viewport (`bezel_bg`) permanece oscuro obsidiana (`#18181B`) en ambos temas.

---

## 2. Tabla Completa de `ThemePalette` (`gpui::Hsla` en `crates/rustq-ui/src/theme.rs`)

| Token (`Hsla`) | Dark (Obsidian) | Light (Warm Ceramic) | Uso |
| :--- | :--- | :--- | :--- |
| `window_bg` | `#151518` | `#FAF9F6` | Fondo raíz de ventana |
| `sidebar_bg` | `#1D1D21` | `#F1EFEA` | Sidebar *inset* y paneles suaves |
| `surface` | `#232328` | `#FFFFFF` | Botones secundarios y tarjetas |
| `surface_elevated` | `#2C2C33` | `#FFFFFF` | Fila seleccionada y tab activa |
| `surface_hover` | `#26262D` | `#E8E5DE` | Estado hover |
| `surface_active` | `#34343D` | `#E2DED5` | Estado active/pressed |
| `control_bg` | `#17171B` | `#E7E4DC` | Ranuras hundidas (segmented / search dark) |
| `bezel_bg` | `#1B1B1F` | `#18181B` | Marco físico del viewport VM |
| `terminal_bg` / `terminal_fg` | `#111114` / `#D4D4D8` | `#17171A` / `#E4E4E7` | Comando QEMU y logs (siempre oscuro) |
| `pill_float_bg` / `pill_float_fg` | `rgba(20,20,24,0.84)` / `#F4F4F5` | `rgba(20,20,24,0.84)` / `#F4F4F5` | Barra flotante sobre viewport |
| `border` / `border_subtle` / `border_strong` | `rgba(255,255,255, 0.08 / 0.048 / 0.14)` | `rgba(24,24,27, 0.09 / 0.055 / 0.16)` | Bordes hairline |
| `top_specular` | `rgba(255,255,255,0.06)` | `rgba(255,255,255,0.90)` | Quad superior 1 px (reemplaza `inset box-shadow`) |
| `text_primary` / `text_secondary` / `text_muted` | `#F4F4F5` / `#A6A6B0` / `#888893` | `#18181B` / `#524E49` / `#706B63` | Tipografía (`text_muted` > 4.6:1) |
| `accent` / `accent_hover` / `accent_fg` | `#CC6334` / `#DA6F3E` / `#FFFFFF` | `#C05626` / `#AA4A1F` / `#FFFDFB` | CTA primario, fill de slider y switches ON |
| `accent_soft` / `accent_border` | `rgba(204,99,52, 0.15 / 0.34)` | `rgba(192,86,38, 0.11 / 0.28)` | Barra de cambios pendientes |
| `success` / `success_text` / `success_soft` / `success_border` | `#34D399` / `#86EFAC` / `0.12` / `0.18` | `#16A34A` / `#166534` / `0.10` / `0.20` | Estado activo y pill `WHPX Ready` |
| `warning` / `warning_text` / `warning_soft` / `warning_border` | `#FBBF24` / `#FDE68A` / `0.12` / `0.22` | `#D97706` / `#92400E` / `0.11` / `0.22` | Fallback TCG / avisos `rustq-compat` |
| `danger` / `danger_soft` | `#F87171` / `rgba(239,68,68,0.14)` | `#DC2626` / `rgba(220,38,38,0.10)` | Forzar apagado / errores críticos |
| `slider_track` / `slider_thumb_bg` / `slider_thumb_ring` | `#313139` / `#27272D` / `#E4E4E7` | `#DDD9D0` / `#FFFFFF` / `#18181B` | Sliders discretos CPU/RAM |
| `switch_knob_off` / `switch_knob_on` | `#9E9EA8` / `#FFFFFF` | `#FFFFFF` / `#FFFFFF` | Switches (OFF apagado en oscuro) |
| `focus_ring` | `rgba(204,99,52,0.55)` | `rgba(192,86,38,0.45)` | Anillo de foco de teclado |

---

## 3. Reglas Estrictas de Ingeniería GPUI (Taffy Flexbox)

1. **Cero CSS Grid y cero `translateX` / `inset box-shadow`:**
   - Toggles 2×2 implementados con filas Flexbox (`.chunks(2)` + `.flex_1().min_w_0()`).
   - Switch knob posicionado con `justify_start()` / `justify_end()` dentro de `p(px(2.0))`.
   - Barra flotante centrada con `.absolute().bottom(px(36.0)).left_0().right_0().flex().justify_center()` y `.occlude()` solo en la pill interior.
   - Brillo superior de 1 px mediante quad absoluto `.top_0().left_0().right_0().h(px(1.0)).bg(theme.top_specular)` dentro de `.relative().overflow_hidden()`.
2. **Invariante de scroll y truncado:** todo ancestro de un contenedor scrollable lleva `.min_h_0()` y todo ancestro de texto truncado lleva `.min_w_0()`. Tamaño mínimo de ventana: `960×620 px`.
3. **Fronteras `RenderOnce` vs `Entity<T> + Render`:**
   - **`RenderOnce` (sin estado):** `CompatPill`, `ToggleCard`, `SoftPanel`, `FieldRow`, `SegmentedControl`, `VmThumbnail`.
   - **`Entity<T> + Render` (estado / alta frecuencia):**
     - `VmDisplayView`: renderiza framebuffer vivo con `img(ImageSource::Render(Arc<RenderImage>))` liberando el frame anterior con `window.drop_image(...)`; aislado para que 60 FPS no disparen re-layout global.
     - `UptimeBadge`: tick de 1 s aislado.
     - `TactileSlider`: stops discretos (`CPU_STOPS`, `RAM_STOPS`), mide `Bounds<Pixels>` con `canvas()` y soporta drag a nivel ventana + teclado (`Left`/`Right`).
     - `LogsTabView`: virtualizado con `uniform_list`.
4. **Captura de entrada en VM:** `KeyContext` separado (`"VmDisplayCaptured"` vs `"Workspace"`) con indicador discreto de liberación (`Ctrl+Alt`).

---

## 4. Patrones de Vistas Internas (Tanda 1 — v3)

Para evitar que las vistas secundarias hereden muros de texto clave-valor o tarjetas anidadas, todas las pantallas internas se construyen con estos bloques reutilizables:

1. **`SettingsList` (1 contenedor + filas con `border_subtle`):** usado en `Motor QEMU`, `Avanzado` y `Almacenamiento` (y base para `Red` y `Ajustes`). Cada fila tiene etiqueta + subtítulo breve a la izquierda y control compacto (`Select`, `SegmentedInline`, `Switch` o `Button`) a la derecha.
2. **Acordeones de detalle (`DisclosureRow`):** rutas largas, digests SHA-256, `runtime-manifest.toml` y comandos de gestores nativos (`WinGet` / `Scoop` / `Homebrew` / `apt`) permanecen colapsados por defecto cuando el estado ya está resuelto.
3. **Cajones inline (`InlineDrawer`):** acciones puntuales como *Ampliar capacidad* o *Añadir disco secundario* se despliegan en línea dentro de su bloque (`theme.control_bg`) solo al pulsar su botón, sin banners de alerta permanentes ni formularios siempre abiertos.
4. **Cromo de ventana limpio:** el título izquierdo de la barra superior es siempre **`RustQ`** (la versión del motor QEMU vive en el badge discreto del sidebar `Motor QEMU · ● 11.1.0`).

---

## 5. Patrones de Vistas Restantes (Tanda 2 — v4)

1. **Un único CTA terracota por pantalla:** en vistas dentro de una VM (`Logs`, `Snapshots`, `Red`, `Almacenamiento`), el botón de cabecera (`Iniciar` / `Abrir pantalla`) conserva el único relleno terracota sólido; las acciones secundarias destacadas como `Analizar diagnóstico` usan `accent_soft` + `accent_border`.
2. **Ajustes por categorías (`SettingsTab`):** `Ajustes` se divide en 4 pestañas (`General`, `Motor y rutas`, `Compatibilidad`, `Valores por defecto`) usando la misma barra segmentada `adv-tabs`, eliminando el scroll largo.
3. **Asistente 62/38 (`Nueva máquina`):** presets compactos + `SettingsList` con `TactileSlider` a la izquierda y tarjeta de `Resumen` fija a la derecha con un único CTA `Crear máquina virtual`.
4. **Línea temporal y terminal (`Snapshots` y `Logs`):** `Snapshots` usa puntos de timeline + cajón inline para creación; `Logs` usa barra de filtros `SegInline` + terminal virtualizada `flex_1().min_h_0()`.
