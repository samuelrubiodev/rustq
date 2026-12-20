# Brief Técnico — Rediseño Tanda 1 (Motor QEMU · Avanzado · Almacenamiento)

**Rama destino:** `ui/redesign` (`samuelrubiodev/rustq`)  
**Alcance:** Sustituir las 3 vistas internas que conservaron el layout antiguo tras la migración del *shell* + pulir título de ventana y entrada del sidebar.  
**Prototipo interactivo de referencia:** `proto-design/rustq-prototype.html` (v3)  
**Capturas de referencia:**
- `proto-design/screenshots/proto-v3-engine-dark.png`
- `proto-design/screenshots/proto-v3-engine-light.png`
- `proto-design/screenshots/proto-v3-advanced-dark.png`
- `proto-design/screenshots/proto-v3-storage-dark.png`

---

## 0. Reglas transversales obligatorias (no negociables)

1. **Cero jerga QMP en textos visibles al usuario** (respetar los commits `451d98a`, `f7c84bd`, `c6de3e8` en `ui/redesign`).
2. **Patrón único `SettingsList` (1 contenedor + filas con divisores `border_subtle`):** queda prohibido apilar tarjetas anidadas (`card` dentro de `card`) o bloques clave-valor de 5+ filas con rutas absolutas sin colapsar.
3. **100 % GPUI Taffy Flexbox:** cero CSS Grid, cero `translateX`, todo ancestro de scroll con `.min_h_0()` y todo ancestro de texto truncado con `.min_w_0()`.
4. **Coherencia Dark (Obsidian) / Light (Warm Ceramic):** usar exclusivamente tokens de `ThemePalette` (`theme.rs`). Las ranuras de controles segmentados inline (`.seg-inline`) usan `theme.control_bg` (`#17171B` dark / `#E7E4DC` light) y la opción activa usa `theme.surface_elevated` (`#2C2C33` dark / `#FFFFFF` light).

---

## 1. Título de ventana (`crates/rustq-ui/src/views/titlebar.rs`)

### Problema actual
`render_titlebar` llama a `build_chrome_telemetry(app)` y pinta `"QEMU 11.1.0 · Host Windows (WHPX)"` como título de la ventana.

### Cambio exacto
- Sustituir el texto izquierdo de la banda arrastrable (`30 px`) por el nombre limpio de la aplicación: **`"RustQ"`** (`text_xs()`, `FontWeight::MEDIUM`, `theme.text_secondary`).
- Mantener `.window_control_area(WindowControlArea::Drag)` en la banda y los controles nativos `— □ ×` a la derecha (`WindowControlArea::Min | Max | Close`).
- La versión de QEMU ya vive en el indicador discreto del sidebar (`Motor QEMU · ● 11.1.0`) y en la vista `Motor QEMU`.

---

## 2. Entrada del sidebar (`crates/rustq-ui/src/views/sidebar.rs`)

### Problema actual
El enlace `NavRoute::Downloads` dice `"Downloads & ISOs"`, pero la aplicación **no** tiene gestor ni descargador de ISOs (y no se añadirá de momento).

### Cambio exacto
- Renombrar el texto del enlace `NavRoute::Downloads` en `locales/*.toml` y `sidebar.rs` a **`Motor QEMU`** (`QEMU Engine` en inglés).
- Cambiar el icono a un icono de chip/motor (`icons/cpu.svg`).
- Añadir a la derecha de `sidebar_nav_link` un indicador compacto de estado conectado a `app.engine_state`:
  - `EngineScanState::Completed(QemuDetectionReport::Found(inst))` → punto verde (`theme.success`, `6 px`) + `inst.version` en `tabular-nums` (`11 px`, `theme.text_muted`).
  - `EngineScanState::Completed(QemuDetectionReport::Missing { .. })` → punto ámbar (`theme.warning`) + etiqueta corta `"Falta"` / `"Missing"`.
  - `EngineScanState::Scanning` → texto `"..."` en `theme.text_muted`.

---

## 3. Vista `Motor QEMU` (`crates/rustq-ui/src/views/downloads.rs`)

### Diagnóstico del problema actual
Cuando QEMU `11.1.0` ya está instalado y verificado (`QemuDetectionReport::Found`), la pantalla actual sigue mostrando dos tarjetas enormes con rutas completas de Windows, un SHA-256 de 64 caracteres a la vista, un botón primario naranja *"Download & Install Runtime"* (como si faltara) y abajo tarjetas de WinGet/Scoop ocupando media pantalla.

### Nuevo estado de UI en `RustQApp` (o estado local de vista)
Añadir dos booleanos de acordeón (por defecto `false`):
- `engine_alt_install_open: bool` (despliega comandos WinGet / Scoop / Homebrew / apt / dnf / pacman).
- `engine_tech_details_open: bool` (despliega rutas exactas, SHA-256 y `runtime-manifest.toml`).

### Estructura exacta de `render_downloads` (de arriba a abajo)

1. **Cabecera de página (1 fila):**
   - Izquierda: título `Motor QEMU` + subtítulo breve (*"Detección automática del runtime, verificación SHA-256 y gestión local sin instaladores externos."*).
   - Derecha: botón **compacto** `Reescanear` (`h(px(28.0))`, `px(10.0)`, `ButtonVariant::Secondary`, icono `refresh-cw.svg` de `12 px`). **Nunca** `ButtonVariant::Primary` ni botón grande.

2. **Banner de advertencia de hipervisor (condicional):**
   - Mantener `.when_some(app.capabilities.hypervisor_note.as_ref(), ...)` tal cual.

3. **Hero Status Strip (1 sola tarjeta limpia, `bg(theme.sidebar_bg)`, `border_1()`, `rounded(px(10.0))`, `p(px(16.0))`):**
   - Izquierda: caja de icono `40×40 px` (`bg(theme.surface)`) + título (`"QEMU {version}"` o `"QEMU no detectado"`) + pill de estado (`Verificado` verde / `Requerido` ámbar) + subtítulo de 1 línea (*"Runtime portátil gestionado por RustQ · {platform}"* o explicación de descarga verificada).
   - Derecha (CTA contextual según estado):
     - **Si `Found`:** botón `Secondary` → `Buscar actualizaciones` (`refresh_runtime_manifest`).
     - **Si `Missing`:** botón `Primary` (terracota) → `Descargar QEMU {plan.version}` (`install_managed_runtime`).
   - Si `app.runtime_action` está en progreso (`Installing`), mostrar la barra de progreso inline (`format_stage`) justo debajo dentro de la misma tarjeta Hero.

4. **3 Fichas compactas de estado (solo cuando `Found`, fila Flexbox `.flex().gap(px(10.0))` con 3 `.flex_1().min_w_0()`):**
   - Ficha 1: `qemu-system-x86_64` (mono) + punto verde + `"Emulador x86_64 listo"`.
   - Ficha 2: `qemu-img` (mono) + punto verde + `"Gestión qcow2 / snapshots"`.
   - Ficha 3: `Acelerador {accel}` + punto verde/ámbar + `"Disponible · {logical_cpus} vCPU host"`.

5. **Lista unificada `SettingsList` (1 solo contenedor con filas separadas por `border_b_1().border_color(theme.border_subtle)`):**
   - **Fila 1 — `Origen detectado` (100 % fiel a `QemuSource`):**
     - Izquierda: título `Origen detectado` + tag neutral con la fuente real (`QemuSource::Manual` → `"Ruta manual"`, `QemuSource::Portable` → `"Runtime de RustQ"`, `QemuSource::WellKnownLocation` → `"Instalación del sistema"`, `QemuSource::SystemPath` → `"PATH del sistema"`).
     - Subtítulo: `"Detección automática por prioridad: Ruta manual → Runtime de RustQ → Sistema (PATH)."`.
     - Derecha: botón `Secondary` compacto (`h(px(30.0))`) → `Definir ruta manual…` (navega a `NavRoute::Settings` o abre el selector de ruta existente).
     - **Nota crítica:** NO crear un segmented control falso de 3 modos (`Portátil | Manual | Sistema`), porque el backend usa detección automática por prioridad.
   - **Fila 2 — `Importar paquete portátil (.zip)`:**
     - Izquierda: título + subtítulo (*"Instala un archivo ZIP local de QEMU sin conexión, validando sus binarios al extraer."*).
     - Derecha: botón `Secondary` compacto → `Importar ZIP…` (acción `import_local_runtime_archive`).
   - **Fila 3 (Acordeón colapsable, cerrado por defecto) — `Instalación alternativa del sistema (WinGet / Scoop)`** *(o Homebrew / apt según SO en `native_install_options_for_host()`)*:
     - Al hacer clic alterna `engine_alt_install_open`.
     - Contenido desplegado: una fila compacta estilo terminal (`theme.terminal_bg`) por opción con etiqueta + comando mono + botón `Copiar`.
   - **Fila 4 (Acordeón colapsable, cerrado por defecto) — `Detalles técnicos, rutas y verificación SHA-256`:**
     - Al hacer clic alterna `engine_tech_details_open`.
     - Contenido desplegado: pares compactos `kv-line` (clave gris izq., valor mono truncado der. con `.min_w_0()`):
       - `Directorio raíz` (`inst.root_dir`)
       - `qemu-system-x86_64` (`inst.system_x86_64`)
       - `qemu-img` (`inst.qemu_img`)
       - `SHA-256 ({plan.version})` (`plan.sha256`)
       - `Manifest override` (`override_manifest_path`)
     - Pie del acordeón (alineado a la derecha): botones mini `Abrir carpeta runtime` y `Reinstalar {plan.version}` (que dispara `install_managed_runtime` sin gritar en la vista principal).

---

## 4. Pestaña `Avanzado` (`crates/rustq-ui/src/views/advanced.rs`)

### Diagnóstico del problema actual
1. Tarjeta naranja enorme para el procesador del host aunque todo esté en automático y funcionando bien.
2. Muro horizontal de 8 botones para `-cpu` (`Auto | Westmere | Skylake-Client | ...`).
3. Caja aislada con botón plano `OFF` para `Hyper-V enlightenments` en vez del switch táctil del sistema de diseño, y sin distinguir si la VM es Windows o Linux.

### Estructura exacta de `render_advanced_tab` (de arriba a abajo)

1. **Franja de perfil de host (1 sola línea neutra, `bg(theme.sidebar_bg)`, `border_1().border_color(theme.border)` — SIN borde naranja):**
   - Izquierda: icono CPU + nombre del procesador (`host_cpu_name`) + tag compacto (`host_cpu_badge_label`, ej. `Híbrida P+E` en tono `warn` sutil) + texto inline `"Perfil auto: -cpu Westmere · -accel whpx"`.
   - Derecha: botón compacto `Restablecer recomendados` (deshabilitado / atenuado si no hay overrides manuales; acentuado si el usuario modificó algún ajuste).

2. **Lista unificada `SettingsList` (4 filas con divisores `border_subtle`):**
   - **Fila 1 — `Modelo de CPU invitado` (`-cpu`):**
     - Izquierda: título + tag mono `-cpu` + 1 línea de explicación dinámica (en híbridas Intel bajo WHPX explica por qué `Auto` elige `Westmere`).
     - Derecha: selector desplegable compacto (`Automático (Westmere) ▾` con menú popover/dropdown de las 8 opciones: `Auto`, `Westmere`, `Skylake-Client`, `Haswell`, `Nehalem`, `max`, `host`, `qemu64`). Sustituye por completo la fila de 8 botones.
   - **Fila 2 — `Controlador de interrupciones WHPX` (`kernel-irqchip`):** *(mostrar solo en hosts Windows/WHPX)*
     - Izquierda: título + tag mono `kernel-irqchip` + 1 línea de ayuda.
     - Derecha: control segmentado inline compacto (`seg-inline`, 3 opciones: `Auto | Off (legacy) | On`).
   - **Fila 3 — `Optimizaciones Hyper-V`:**
     - Izquierda: título + tag contextual (`"Recomendado"` si la VM es Windows; `"Solo Windows"` si es Linux/otro, atenuando la fila con menor opacidad para no confundir).
     - Derecha: **switch táctil estándar** (`sw-track` con Flexbox `justify_start/justify_end`, idéntico al de la pestaña Hardware — nunca un botón de texto `OFF`).
   - **Fila 4 (layout vertical) — `Argumentos extra de QEMU`:**
     - Cabecera + input monoespaciado (`theme.control_bg`) + fila de **chips clicables de quick-fixes** (`+ Reloj local`, `+ Sin audio`, `+ Puntero USB tablet`, `+ Disco sin caché`, usando `has_flag_sequence` para marcar activos con `theme.accent_soft` / `theme.accent_border` y `✓`).

3. **Tarjeta colapsable `Comando QEMU resultante` (`build_qemu_preview`):**
   - Fondo `theme.sidebar_bg`, línea de comando en `theme.terminal_bg` con botón `Copiar` a la derecha y etiqueta `"Perfil recomendado"` o `"Con ajustes manuales"`.

---

## 5. Pestaña `Almacenamiento` (`crates/rustq-ui/src/views/storage_snapshots.rs` → `render_storage_tab`)

### Diagnóstico del problema actual
1. 4 filas de texto plano `DISK INSPECTION (QEMU-IMG)` para mostrar formato, tamaño virtual, tamaño real y ruta.
2. Bloque de alerta azul gigante + formulario siempre visible para `EXPAND PRIMARY DISK`.
3. Formulario siempre visible de `SECONDARY DATA DISKS` incluso cuando no hay ninguno.

### Nuevo estado de UI (booleanos locales, por defecto `false`)
- `storage_expand_open: bool`
- `storage_add_disk_open: bool`

### Estructura exacta de `render_storage_tab` (de arriba a abajo)

1. **Tarjeta Hero `Disco principal` (`bg(theme.sidebar_bg)`, `border_1()`, `p(px(16.0))`):**
   - **Fila superior:** icono de disco (`34×34 px`) + título `Disco principal` + tag mono `"{format} · {bus}"` + subtítulo `tabular-nums`: `"{actual_gib:.2} GiB reales en disco de {virtual_gib} GiB asignados ({pct}%)"`.
     - Derecha: botón `Secondary` compacto `Ampliar capacidad` (alterna `storage_expand_open`) + botón icono `30×30 px` `Reinspeccionar disco` (`refresh-cw.svg`).
   - **Barra visual de uso (`h(px(8.0))`, `rounded_full()`):** fondo `theme.slider_track`, relleno `theme.accent` proporcional a `actual / virtual` (mínimo visual `4%`).
   - **Fila de ruta:** ruta truncada a la izquierda (`…\RustQ\machines\linux\disk.qcow2`, `.min_w_0().truncate()`) + botones mini a la derecha `Abrir carpeta` y `Copiar ruta`.
   - **Cajón inline `Ampliar capacidad` (solo visible si `storage_expand_open == true`):**
     - Contenedor `bg(theme.control_bg)`, `rounded(px(8.0))`, `p(px(10.0))`:
     - Izquierda: `"Nueva capacidad máxima (GiB)"` + nota discreta de 1 línea (*"Solo aumenta el tamaño virtual; después extiende la partición dentro del SO invitado."* — sin banner azul gigante).
     - Derecha: input numérico (`72 px`) + `"GiB"` + botón `Primary` compacto `Ampliar`.

2. **Sección `DISCOS SECUNDARIOS`:**
   - Kicker superior en mayúsculas (`11 px`, `theme.text_muted`) a la izquierda + botón mini `+ Añadir disco` (alterna `storage_add_disk_open`) a la derecha.
   - Contenedor `SettingsList`:
     - Si `storage_add_disk_open == true`: primera fila en `theme.control_bg` con input de tamaño (`GiB`) + botón `Primary` `Crear`.
     - Si no hay discos secundarios: 1 sola fila sobria (*"No hay discos secundarios conectados a esta máquina."*).
     - Por cada disco secundario: nombre mono + tag `qcow2 · VirtIO` + capacidad `GiB` + botón mini `Desconectar`.

3. **Sección `UNIDAD ÓPTICA`:**
   - Kicker superior `UNIDAD ÓPTICA` + `SettingsList` de 1 fila:
     - Izquierda: `Imagen ISO de instalación (CD/DVD)` + tag verde `Montada` (si hay ISO) + nombre del archivo ISO (o `"Sin imagen ISO conectada"`).
     - Derecha: `Expulsar` (si hay ISO) + `Seleccionar ISO…` / `Cambiar ISO…`.

---

## 6. Checklist de verificación antes de dar por cerrada la Tanda 1

- [ ] Título de ventana muestra únicamente `RustQ` en Windows/Linux.
- [ ] Sidebar muestra `Motor QEMU` con punto de estado + versión (sin mención a "ISOs").
- [ ] En `Motor QEMU` con QEMU instalado, no hay ningún botón naranja primario gritando "Download & Install", ni rutas/SHA-256/WinGet desplegados por defecto.
- [ ] En `Motor QEMU`, `Origen detectado` refleja `QemuSource` real sin selector falso de 3 modos.
- [ ] En `Avanzado`, desaparecen la caja naranja de CPU, los 8 botones de `-cpu` y el botón plano `OFF` de Hyper-V.
- [ ] En `Almacenamiento`, la barra de uso es proporcional, los cajones de ampliar/añadir disco son inline y colapsables, y `cargo check --workspace` pasa limpio.
