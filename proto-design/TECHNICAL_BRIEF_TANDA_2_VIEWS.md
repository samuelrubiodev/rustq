# Brief Técnico — Rediseño Tanda 2 (Nueva Máquina · Ajustes · Snapshots · Red · Logs)

**Rama destino:** `ui/redesign` (`samuelrubiodev/rustq`)  
**Alcance:** Completar el rediseño de las 5 vistas restantes de `crates/rustq-ui` para que **toda** la aplicación comparta el mismo lenguaje visual, jerarquía y patrones Taffy Flexbox sin ninguna pantalla heredada del diseño antiguo.  
**Prerrequisito / Complemento:** `proto-design/TECHNICAL_BRIEF_TANDA_1_VIEWS.md` (componentes reutilizables `SettingsList`, `DisclosureRow`, `InlineDrawer`, `SegInline`, `Tag`).  
**Prototipo interactivo de referencia:** `proto-design/rustq-prototype.html` (v4)  
**Capturas de referencia:**
- `proto-design/screenshots/proto-v4-create-dark.png`
- `proto-design/screenshots/proto-v4-settings-dark.png`
- `proto-design/screenshots/proto-v4-snapshots-dark.png`
- `proto-design/screenshots/proto-v4-network-dark.png`
- `proto-design/screenshots/proto-v4-logs-dark.png`

---

## 0. Reglas de implementación transversales

1. **Un único CTA terracota (`ButtonVariant::Primary`) por pantalla visible:**
   - En `Logs`, `Analizar diagnóstico` **no** puede ser terracota sólido porque compite con el botón `Iniciar` de la cabecera de VM; debe usar acento suave (`bg(theme.accent_soft)`, `border_color(theme.accent_border)`, `text_color(theme.text_primary)`).
   - En `Nueva máquina`, el único CTA terracota es `Crear máquina virtual` dentro del panel derecho de Resumen.
   - En `Ajustes`, `Guardar cambios` aparece atenuado (`opacity(0.55)`) cuando no hay cambios pendientes y en terracota vivo solo cuando `draft_settings != settings`.
2. **Cero jerga QMP en textos de usuario** (respetar `451d98a`, `f7c84bd`, `c6de3e8`).
3. **100 % GPUI Taffy Flexbox:** cero CSS Grid, cero `translateX`, `.min_h_0()` en todo ancestro scrollable y `.min_w_0()` en todo ancestro de texto truncado.
4. **Coherencia Dark / Light:** todos los colores salen de `ThemePalette` (`theme.rs`).

---

## 1. Vista `Nueva máquina` (`crates/rustq-ui/src/views/create_vm.rs` → `render_create_vm`)

### Diagnóstico del problema actual
El formulario actual apila múltiples tarjetas verticales largas (Presets, Sistema, Recursos, Disco, Opciones avanzadas) obligando a hacer mucho scroll antes de llegar a los controles clave.

### Nuevo layout (2 columnas Flexbox `62% / 38%`, sin scroll innecesario en el caso estándar)

1. **Cabecera de página:**
   - Título `Nueva máquina virtual` + subtítulo breve (*"Elige un perfil y una ISO; RustQ configura firmware, aceleración y compatibilidad automáticamente."*).
   - Banner condicional `no_qemu_warning` si no hay QEMU detectado.

2. **Contenedor split (`flex().flex_1().min_h_0().gap(px(16.0))`):**
   - **Columna izquierda (`w(relative(0.62)).min_w_0().min_h_0().overflow_y_scroll().flex().flex_col().gap(px(12.0))`):**
     1. **Fila de 4 Presets compactos (`flex().gap(px(8.0))`, cada uno `flex_1().min_w_0()`):**
        - `Windows 11` (`UEFI · TPM 2.0`)
        - `Ubuntu / Linux` (`UEFI · VirtIO`)
        - `Arch Linux` (`Ligera · OVMF`)
        - `Otro SO` (`Manual`)
        - Preset seleccionado: `bg(theme.accent_soft)`, `border_color(theme.accent_border)`. No seleccionado: `bg(theme.sidebar_bg)`, `border_color(theme.border)`.
     2. **Un único bloque `SettingsList` con 6 filas limpias:**
        - **Fila `Nombre`:** etiqueta + subtítulo izq., `TextInput` compacto (`w(px(220.0))`) der.
        - **Fila `Imagen ISO de instalación`:** etiqueta + nombre del archivo ISO en mono (o `"Ninguna seleccionada"`) izq., botón `Secondary` compacto `Seleccionar ISO…` / `Cambiar ISO…` der.
        - **Fila `Núcleos de CPU` (layout vertical):** fila superior `Núcleos de CPU` + valor `"{cpu} vCPU ({pct}% del host)"` en `tabular-nums`, debajo `TactileSlider` discreto (`CPU_STOPS`, mismo componente que en Hardware).
        - **Fila `Memoria RAM` (layout vertical):** fila superior `Memoria RAM` + valor `"{ram} GB (de {host_gb} GB host)"` en `tabular-nums`, debajo `TactileSlider` discreto (`RAM_STOPS`).
        - **Fila `Disco virtual (qcow2)`:** etiqueta + subtítulo (*"Crece bajo demanda según los datos reales del sistema."*) izq., input numérico (`72 px`) + `"GiB"` der.
        - **Fila acordeón `Opciones avanzadas (Firmware, TPM, Acelerador)` (cerrado por defecto, conectado al `advanced_toggle` existente):**
          - Al abrir, muestra en formato `kv` / filas compactas: `Firmware` (`UEFI / BIOS`), `Seguridad` (`SecureBoot` y `TPM 2.0` con switches táctiles `sw-track` + `tpm_model` si aplica), `Acelerador`, `Resolución inicial` y `Assist media` si el perfil lo soporta.

   - **Columna derecha (`flex_1().min_w_0()`, tarjeta fija `SummaryCard` en `bg(theme.sidebar_bg)`, `border_1()`, `p(px(16.0))`):**
     - Cabecera: `Resumen` a la izquierda + pill verde/ámbar de `rustq-compat` a la derecha (`WHPX · OVMF · VirtIO` o `WHPX · SecureBoot · TPM 2.0`).
     - Bloque central con separadores `border_subtle` y 4 líneas `kv-line`:
       - `Sistema`
       - `Recursos` (`4 vCPU · 8 GB RAM`)
       - `Disco` (`64 GiB qcow2`)
       - `Red y pantalla` (`NAT VirtIO · VirtIO-GPU`)
     - Acordeón compacto `Ver comando` + `Copiar` (sin menciones a QMP).
     - Nota discreta de destino: `"Se guardará en …\\RustQ\\machines\\"`.
     - Botón `Primary` a ancho completo (`w_full().h(px(36.0))`): **`Crear máquina virtual`** (o `"Creando…"` cuando está en progreso).

---

## 2. Vista `Ajustes` (`crates/rustq-ui/src/views/settings.rs` → `render_settings`)

### Diagnóstico del problema actual
Apila 5 tarjetas grandes (`Apariencia`, `Pantalla`, `Motor y rutas`, `Experiencia y compatibilidad`, `Valores por defecto`) en un scroll vertical interminable.

### Nuevo estado de UI en `RustQApp`
Añadir enum de pestaña interna (por defecto `SettingsTab::General`):
```rust
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum SettingsTab {
    #[default]
    General,
    EnginePaths,
    Compatibility,
    Defaults,
}
```

### Estructura exacta de `render_settings`

1. **Cabecera de página (1 fila):**
   - Izquierda: título `Ajustes` + subtítulo (*"Apariencia, rutas locales, compatibilidad y valores por defecto."*).
   - Derecha: botón mini `Restablecer` (`action_reset`) + botón `Primary` compacto `Guardar cambios` (`action_save`, visualmente atenuado cuando no hay cambios pendientes).
2. **Barra de pestañas segmentadas (`adv-tabs`, idéntica a la barra de VM):**
   - `General` · `Motor y rutas` · `Compatibilidad` · `Valores por defecto`
   - *(En modo Simple, `Valores por defecto` puede ocultarse o mantenerse accesible según `is_advanced`; `General`, `Motor y rutas` y `Compatibilidad` siempre visibles).*
3. **Contenido de cada pestaña (1 único `SettingsList`, cabe sin scroll):**
   - **`General`:**
     - `Idioma` → `SegInline` (`Español | English`)
     - `Tema de interfaz` → `SegInline` (`Sistema | Oscuro | Claro`)
     - `Modo avanzado por defecto` → switch táctil (`sw-track`)
     - `Resolución inicial del invitado` (y `Resolución de ventana` si está en Avanzado) → `Select` compacto
   - **`Motor y rutas`:**
     - `Detección automática de QEMU` → switch táctil (`sw-track`)
     - `Ruta manual de QEMU` → muestra ruta truncada o `"Sin ruta manual"` + botones `Elegir carpeta…` y `Limpiar` (solo si hay ruta)
     - `Carpeta de máquinas virtuales` → ruta truncada + botón `Cambiar carpeta…`
     - `Archivo de configuración` → fila compacta read-only con ruta truncada (`settings.toml`)
   - **`Compatibilidad`:**
     - `Política estricta de compatibilidad` → switch táctil (`sw-track`, explica que evita degradar silenciosamente a emulación software)
     - `Base de conocimiento (rustq-compat)` → tag verde `Al día`, subtítulo con esquema + nº de reglas + capas (`kb_rules_label`, `kb_schema_label`, `kb_layers_label`), botón `Secondary` `Sincronizar ahora` (`kb_sync_action`)
   - **`Valores por defecto`:**
     - `Núcleos CPU por defecto` → stepper compacto `-  4 vCPU  +`
     - `Memoria RAM por defecto` → stepper compacto `-  8 GB  +`
     - `Tamaño de disco por defecto` → stepper compacto `-  64 GiB  +`
     - `Formato de disco` → `SegInline` (`qcow2 | raw`)
     - `Acelerador preferido` → `Select` (`Automático | WHPX | KVM | HVF | TCG`)

---

## 3. Pestaña `Snapshots` (`crates/rustq-ui/src/views/storage_snapshots.rs` → `render_snapshots_tab`)

### Nuevo estado de UI
- `snapshots_new_open: bool` (por defecto `false`, despliega el cajón inline de creación).

### Estructura exacta de `render_snapshots_tab`

1. **Banners condicionales (solo cuando apliquen):**
   - Disco `raw` (`snapshots_raw_warning`), VM en ejecución (`snapshots_running_warning`) o operación de disco en curso (`disk_op_busy_label`).
2. **Fila de cabecera de sección:**
   - Izquierda: kicker `PUNTOS DE RESTAURACIÓN (QCOW2)` + tag numérico con el conteo.
   - Derecha: botón `Secondary` compacto `+ Nuevo snapshot` (alterna `snapshots_new_open`; deshabilitado si disco raw o VM en ejecución) + botón icono `28×28 px` `Actualizar`.
3. **Un único `SettingsList`:**
   - Si `snapshots_new_open == true`: primera fila `InlineDrawer` (`bg(theme.control_bg)`) con input de nombre (`w(px(200.0))`) + botón `Primary` `Crear`.
   - Si la lista está vacía: 1 sola fila discreta (`"Aún no hay snapshots. Crea uno antes de hacer cambios importantes."`).
   - Por cada snapshot:
     - Izquierda: punto de línea temporal (`8×8 px`, borde `theme.accent`; relleno `theme.accent` si es el último) + nombre en mono (`12.5 px`) + tag `Último` (solo en el más reciente) + subtítulo `tabular-nums` (`"{date} · {size}"`).
     - Derecha: botón `Secondary` compacto `Restaurar` + botón `danger-ghost` (`theme.danger`, hover `theme.danger_soft`) `Eliminar`.

---

## 4. Pestaña `Red` (`crates/rustq-ui/src/views/network_logs.rs` → `render_network_tab`)

### Nuevo estado de UI
- `net_add_rule_open: bool` (por defecto `false`).

### Estructura exacta de `render_network_tab`

1. **Aviso condicional si la VM está en ejecución** (`net_running_locked`, formato `cold-hint` discreto, no banner gigante).
2. **Sección `INTERFAZ DE RED` (`SettingsList` de 2 filas):**
   - **Fila 1 — `Modo de red`:** subtítulo dinámico según modo + `SegInline` (`NAT (Internet) | Aislada`).
   - **Fila 2 — `Adaptador de red`:** atenuada y deshabilitada si `Aislada`; `Select` compacto (`VirtIO (recomendado) | Intel e1000 | Realtek rtl8139`).
   - *(Nota: si el control `field_resolution` seguía en `render_network_tab`, moverlo a `Hardware` o eliminarlo de `Red` para que la pestaña sea 100 % coherente).*
3. **Sección `REDIRECCIÓN DE PUERTOS (HOST → INVITADO)` (solo visible cuando `NAT`):**
   - Kicker superior izq. + botón mini `+ Añadir regla` der. (alterna `net_add_rule_open`).
   - `SettingsList`:
     - Si `net_add_rule_open == true`: fila `InlineDrawer` (`bg(theme.control_bg)`) con `Select` (`TCP | UDP`), input `Host` (`72 px`), `→ Invitado`, input `Guest` (`72 px`) y botón `Primary` `Añadir`.
     - Por cada regla: tag mono `TCP`/`UDP` + `127.0.0.1:{host_port} → :{guest_port}` en mono `tabular-nums` + etiqueta opcional + botón `danger-ghost` `Quitar`.
     - Si está vacío: 1 sola fila sobria (`"Sin reglas de redirección configuradas."`).

---

## 5. Pestaña `Logs` (`crates/rustq-ui/src/views/network_logs.rs` → `render_logs_tab`)

### Nuevo estado de UI
- `logs_filter: LogFilter` (`All | WarningsErrors | System`, por defecto `All`).

### Estructura exacta de `render_logs_tab`

1. **Barra superior compacta (`flex().items_center().justify_between().gap(px(10.0))`):**
   - Izquierda: `SegInline` de filtro (`Todos | Avisos y errores | Sistema`).
   - Derecha: grupo de botones compactos (`h(px(28.0))`):
     - `Analizar diagnóstico` (`compat.diag_analyze_btn`): estilo **acento suave** (`bg(theme.accent_soft)`, `border_color(theme.accent_border)`), nunca naranja sólido para no competir con `Iniciar`.
     - `Copiar`, `Exportar`, `Limpiar` (`mini-btn` / `Secondary` compacto).
2. **Tarjeta condicional de diagnóstico y recuperación** (`render_diagnosis_and_recovery_card`): se muestra entre la barra y la terminal únicamente cuando existe un diagnóstico activo.
3. **Terminal de logs a toda altura (`flex_1().min_h_0()`):**
   - Contenedor `bg(theme.terminal_bg)`, `border_1()`, `rounded(px(10.0))`, `p(px(12.0))`, scroll virtualizado con `uniform_list`.
   - Cada línea muestra `[HH:MM:SS]` en `theme.terminal_muted` y mensaje en `theme.terminal_fg` (coloreado con `theme.warn` en avisos, `theme.danger` en errores y `theme.ok` en hitos OK).

---

## 6. Checklist de verificación final (Tanda 1 + Tanda 2)

- [ ] `Nueva máquina` usa split 62/38 con presets compactos, sliders táctiles, acordeón avanzado cerrado por defecto y resumen sticky con único CTA terracota.
- [ ] `Ajustes` está organizado en 4 pestañas (`General`, `Motor y rutas`, `Compatibilidad`, `Valores por defecto`) sin scroll vertical largo.
- [ ] `Snapshots` usa puntos de línea temporal y cajón inline colapsable para crear snapshots.
- [ ] `Red` separa `NAT | Aislada`, usa `Select` para adaptador y cajón inline para añadir redirecciones de puertos.
- [ ] `Logs` mantiene un único CTA primario en pantalla (`Analizar diagnóstico` en acento suave), filtros rápidos y terminal virtualizada `flex_1().min_h_0()`.
- [ ] `cargo check --workspace` y `cargo test --workspace` pasan sin errores ni warnings nuevos.
