# Brief Técnico — Fase 2: Control Embebido Interactivo (60 FPS) + Enfoque de Ventana Externa de QEMU

**Rama destino:** `ui/redesign` (`samuelrubiodev/rustq`)  
**Base corroborada:** `crates/rustq-display` (RFB 3.8 ya implementado), `crates/rustq-ui/src/display_view.rs` (`VmDisplayView`), `crates/rustq-compat/src/plan.rs` (`DisplayBackend::None` ya existe), `crates/rustq-platform/src/os.rs`, `crates/rustq-qemu/src/runner.rs` y `emit.rs`.

**Objetivo doble:**
1. **Modo Embebido Interactivo (por defecto):** QEMU arranca con `-display none` (sin ventana externa molesta); el usuario controla teclado y ratón a **60 FPS** directamente dentro de RustQ (en el viewport o en modo pantalla expandida / completa) con latencia < 1 ms y liberación `Ctrl+Alt`.
2. **Modo Ventana Externa de QEMU (opcional en Ajustes):** QEMU arranca con su `-display` nativo (`sdl`/`gtk`/`cocoa`) + preview VNC, y el botón **`Abrir pantalla`** enfoca y trae al frente la ventana real de QEMU mediante su **`pid`**.

---

## 0. Invariantes obligatorios

- **`#![forbid(unsafe_code)]`** en todo el workspace (incluido el enfoque de ventana por `pid` en `rustq-platform`).
- **Cero fugas de texturas en `gpui 0.3.0`:** mantener `window.drop_image(prev)` / `cx.drop_image(old, None)` en cada reemplazo de frame (a 60 FPS una fuga consumiría >240 MB/s).
- **Cero jerga técnica (QMP/RFB)** en textos visibles al usuario.

---

## 1. Modo de pantalla (`crates/rustq-core` + `crates/rustq-qemu`)

### 1.1 `crates/rustq-core/src/domain.rs`
Añadir enum serializable (por defecto `Embedded`) en `AppSettings`:
```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DisplayWindowMode {
    #[default]
    Embedded,
    ExternalQemu,
}
```
Añadir campo en `AppSettings`:
```rust
#[serde(default)]
pub display_window_mode: DisplayWindowMode,
```
Y en `VmProcessInfo` (o `ManagedVmProcess`), registrar el modo efectivo con el que arrancó la VM (`pub display_mode: DisplayWindowMode`) para que el botón `Abrir pantalla` sepa siempre cómo actuar aunque el usuario cambie el ajuste después.

### 1.2 `crates/rustq-core/src/ports.rs` y `crates/rustq-qemu/src/runner.rs`
- En `VmProcessManager`, añadir:
  ```rust
  fn pid(&self, _vm_id: &str) -> Option<u32> { None }
  fn display_mode(&self, _vm_id: &str) -> DisplayWindowMode { DisplayWindowMode::Embedded }
  ```
- En `LocalVmProcessManager::start_planned_vm` (o al construir el `LaunchPlan` / emitir args en `emit.rs`):
  - Cuando `display_mode == DisplayWindowMode::Embedded` **y** `vnc_port.is_some()`: emitir `-display none` (reemplazando el backend SDL/GTK/Cocoa de `plan.devices.display_backend`).
  - Cuando `display_mode == DisplayWindowMode::ExternalQemu` (o si `vnc_port.is_none()`): mantener `-display <backend>` normal + `-vnc 127.0.0.1:{port - 5900},share=force-shared`.
- Implementar `pid(&self, vm_id)` (devolviendo `Some(proc.child.id())` tras `prune_exited`) y `display_mode(&self, vm_id)`.

---

## 2. Enfoque nativo de ventana externa por `pid` (`crates/rustq-platform/src/os.rs`)

Añadir `pub fn focus_window_by_pid(pid: u32) -> CoreResult<()>` (100 % Rust seguro, siguiendo el mismo patrón de `open_in_file_manager`):

- **Windows (`#[cfg(target_os = "windows")]`):**
  - Ejecutar `powershell.exe -NoProfile -NonInteractive -WindowStyle Hidden -Command ...` con `CREATE_NO_WINDOW` (`0x0800_0000` vía `std::os::windows::process::CommandExt::creation_flags`):
    - Localizar `$p = Get-Process -Id {pid} -ErrorAction Stop`, comprobar `$h = $p.MainWindowHandle`, restaurar si está minimizada (`ShowWindow($h, 9)`) y traer al frente (`SetForegroundWindow($h)`), con fallback a `(New-Object -ComObject WScript.Shell).AppActivate({pid})`.
- **macOS (`#[cfg(target_os = "macos")]`):**
  - `osascript -e 'tell application "System Events" to set frontmost of first process whose unix id is {pid} to true'`.
- **Linux (`#[cfg(target_os = "linux")]`):**
  - Intentar `xdotool search --pid {pid} windowactivate` (si `xdotool` está en `PATH`); si falla o es Wayland, devolver `CoreError::Platform(...)` descriptivo para que la UI muestre el aviso amigable.

---

## 3. Latencia < 1 ms y mapeo KeySym en `crates/rustq-display`

### 3.1 Socket dividido en lector + escritor (`TcpStream::try_clone()`) — ¡CRÍTICO!
Actualmente un solo hilo alterna lectura de `FramebufferUpdate` (con `read_timeout` de 250 ms) y envío de comandos. Si se envían teclas/ratón por ese mismo bucle, el ratón tendrá saltos de 100–250 ms.

**Solución limpia (100 % `std`, cero `unsafe`):**
- Tras completar el handshake RFB en `RfbClient`, clonar el socket con `let writer = Arc::new(Mutex::new(stream.try_clone()?))`.
- **Hilo lector:** lee únicamente mensajes del servidor (`FramebufferUpdate`, `DesktopSize`, etc.) y actualiza el framebuffer. Envía `FramebufferUpdateRequest` a través de `writer` (respetando el `AtomicU32` de `target_fps`: **8 FPS** en preview, **60 FPS** en modo interactivo).
- **Escritura inmediata desde UI (`send_key_event`, `send_pointer_event`):** bloquean brevemente `writer` y escriben los 6 u 8 bytes directamente al socket TCP (`set_nodelay(true)`) en **< 1 ms**, sin esperar al hilo lector ni al timer de FPS.
- **Coalescencia de ratón:** si llegan muchos `MouseMove` seguidos, basta con enviar el último o limitar envío a ~120 Hz para no saturar el buffer TCP.

### 3.2 Nuevo módulo `crates/rustq-display/src/keysym.rs`
Función pura `pub fn gpui_key_to_x11_keysym(key: &str, key_char: Option<&str>) -> Option<u32>` cubriendo:
- Control y navegación: `enter` (`0xFF0D`), `backspace` (`0xFF08`), `tab` (`0xFF09`), `escape` (`0xFF1B`), `space` (`0x0020`), `left/up/right/down` (`0xFF51..=0xFF54`), `home` (`0xFF50`), `end` (`0xFF57`), `pageup` (`0xFF55`), `pagedown` (`0xFF56`), `insert` (`0xFF63`), `delete` (`0xFFFF`).
- Funciones: `f1..=f12` (`0xFFBE..=0xFFC9`).
- Modificadores: `shift` (`0xFFE1`), `control` (`0xFFE3`), `alt` (`0xFFE9`), `platform`/`super`/`meta` (`0xFFEB`), `capslock` (`0xFFE5`).
- Caracteres imprimibles (`key_char` o `key` de 1 carácter):
  - `0x0020..=0x00FF` → `ch as u32` (Latin-1 directo, incluye `ñ`, `á`, `é`, `¿`, etc.).
  - `> 0x00FF` → `0x0100_0000 | (ch as u32)` (estándar X11 Unicode KeySym).
- Helper `pub fn send_ctrl_alt_del(session: &VncDisplaySession)`: envía `Ctrl down`, `Alt down`, `Delete down`, `Delete up`, `Alt up`, `Ctrl up`.
- Añadir tests unitarios en `keysym.rs` para teclas especiales, ASCII, `ñ`/`á` y `F1..F12`.

---

## 4. Interacción completa y consola expandida en `crates/rustq-ui`

### 4.1 `crates/rustq-ui/src/display_view.rs` (`VmDisplayView`)
Añadir:
- `focus_handle: FocusHandle` (creado con `cx.focus_handle()`).
- `captured: bool` (indica si la entrada teclado/ratón está capturada hacia la VM).
- `buttons_mask: u8` (estado actual de botones RFB: bit 0 izq, bit 1 medio, bit 2 der).
- `guest_size: (u32, u32)` (ancho/alto real del último `DisplayFrame`).
- `viewport_bounds: Arc<Mutex<Option<gpui::Bounds<gpui::Pixels>>>>` (medido en cada frame con `gpui::canvas` para proyectar coordenadas exactas).

**Cálculo exacto de coordenadas con `ObjectFit::Contain`:**
```rust
fn map_window_point_to_guest(
    pos: Point<Pixels>,
    bounds: Bounds<Pixels>,
    guest_w: u32,
    guest_h: u32,
) -> Option<(u16, u16)>
```
1. Calcular escala `s = (bounds_w / guest_w).min(bounds_h / guest_h)`.
2. Calcular rectángulo renderizado real: `draw_w = guest_w * s`, `draw_h = guest_h * s`, `offset_x = bounds.origin.x + (bounds_w - draw_w) / 2.0`, `offset_y = bounds.origin.y + (bounds_h - draw_h) / 2.0`.
3. Mapear `gx = ((pos.x - offset_x) / draw_w * guest_w).clamp(0.0, guest_w - 1)` y análogo `gy`.

**Eventos y ritmo adaptativo:**
- Al hacer clic en el viewport (en modo `Embedded`):
  - Activar `self.captured = true`, `window.focus(&self.focus_handle)`, `session.send_command(DisplayCommand::SetTargetFps(60))` y bajar el timer de poll de `100 ms` a `16 ms`.
- Mientras `self.captured == true`:
  - `on_mouse_move`, `on_mouse_down`, `on_mouse_up`, `on_scroll_wheel` → envían `PointerEvent` al instante.
  - `on_key_down`, `on_key_up` → si se detecta **`Ctrl + Alt`** (ambos pulsados sin otra tecla, o `Ctrl+Alt+Escape`), soltar captura (`release_capture`: suelta todas las teclas modificadoras enviando `KeyEvent { down: false }` para evitar teclas "pegadas" en el invitado, pasa `captured = false`, vuelve a `SetTargetFps(8)` y poll `100 ms`). En caso contrario, traducir con `gpui_key_to_x11_keysym` y enviar `KeyEvent`.
- Si la ventana pierde el foco (`on_blur`), llamar a `release_capture` automáticamente.
- **Indicador discreto cuando está capturado:** pequeña pastilla translúcida en la parte superior del viewport: `Control activo · Ctrl+Alt para soltar` + botón compacto `Ctrl+Alt+Supr`.

### 4.2 Consola expandida (botón `Abrir pantalla` en `views/dashboard.rs` y `app.rs`)
- Añadir `pub display_expanded: bool` en `RustQApp`.
- Comportamiento del botón **`Abrir pantalla`** (y doble clic en el preview):
  - Si la VM arrancó en **`DisplayWindowMode::Embedded`**:
    - Pone `self.display_expanded = true` (oculta el sidebar y muestra el `VmDisplayView` ocupando toda la ventana de RustQ con una barra superior mínima de `36 px`: nombre de la VM, `Ctrl+Alt+Supr`, `Pausar`, `Apagar` y botón `← Volver`) y activa captura a 60 FPS.
  - Si la VM arrancó en **`DisplayWindowMode::ExternalQemu`**:
    - Obtiene `pid` desde `vm_runner.pid(&vm.id)` y llama a `rustq_platform::os::focus_window_by_pid(pid)` para traer la ventana externa de QEMU al frente.
- Al detenerse la VM (`sync_running_vms`), resetear automáticamente `self.display_expanded = false`.

### 4.3 Ajuste visible en `views/settings.rs` (`General`)
- Añadir fila limpia en `SettingsTab::General`:
  - **Título:** `Pantalla de máquinas virtuales`
  - **Subtítulo:** `Embebida dentro de RustQ (sin ventana extra) o en ventana externa nativa de QEMU.`
  - **Control:** `SegInline` de 2 opciones (`Embebida en RustQ` | `Ventana externa`).

---

## 5. Checklist de verificación antes de cerrar Fase 2

- [ ] En modo `Embebida en RustQ` (por defecto), al iniciar una VM **no** se abre ninguna ventana externa de QEMU (`-display none`) y el invitado se ve y se controla a 60 FPS dentro de RustQ.
- [ ] El puntero del ratón coincide con precisión píxel a píxel con el cursor del invitado (incluyendo con letterboxing 16:10 / 16:9 y tras cambios de resolución `DesktopSize`).
- [ ] Teclado funcional (texto normal, acentos/`ñ`, Enter, Backspace, flechas, `Ctrl+Alt+Supr`) y `Ctrl+Alt` suelta la captura limpiamente sin dejar teclas pegadas.
- [ ] Pulsar `Abrir pantalla` en modo Embebido expande la consola a toda la ventana de RustQ con botón `← Volver`.
- [ ] Cambiando a modo `Ventana externa` en Ajustes, QEMU abre su ventana nativa y pulsar `Abrir pantalla` la restaura y trae al frente mediante `focus_window_by_pid(pid)`.
- [ ] RAM estable tras varios minutos a 60 FPS (`window.drop_image` sin fugas).
- [ ] `cargo check --workspace` y `cargo test --workspace` pasan limpios con `#![forbid(unsafe_code)]`.
