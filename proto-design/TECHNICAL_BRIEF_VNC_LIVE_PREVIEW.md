# Brief Técnico — Previsualización en Vivo Embebida (`rustq-display` · VNC/RFB Local → GPUI)

**Rama destino:** `ui/redesign` (`samuelrubiodev/rustq`)  
**Objetivo (Fase 1):** Mostrar la pantalla en vivo de la máquina virtual seleccionada dentro del viewport (`render_stage_bezel`) de RustQ usando el servidor VNC local de QEMU sobre `127.0.0.1` + un micro-cliente RFB 3.8 en Rust puro, con consumo de RAM fijo (~4–8 MB), 0 % CPU en reposo y cero fugas de texturas en `gpui 0.3.0`.  
**Preparado para Fase 2:** La misma arquitectura permitirá después eliminar la ventana externa de QEMU (`-display none`, 60 FPS y envío de teclado/ratón) sin reescribir el protocolo.

---

## 0. Invariantes del repositorio corroborados (NO contradecir)

1. **`#![forbid(unsafe_code)]` en todo el workspace** (`Cargo.toml`: `[workspace.lints.rust] unsafe_code = "forbid"`). El nuevo crate `crates/rustq-display` debe ser **100 % Rust seguro**, sin `unsafe` y sin dependencias C nativas.
2. **Rust edition `2024`** y **`gpui = "0.3.0"`**.
3. **Coexistencia `-display` + `-vnc` en QEMU:** En Fase 1, QEMU sigue abriendo su ventana externa (`-display sdl/gtk/cocoa`) **y a la vez** sirve el framebuffer por `-vnc 127.0.0.1:<display>,share=force-shared`. Ambos conviven sin conflicto.
4. **Cero jerga técnica innecesaria en la UI** (sin mencionar QMP/RFB en textos visibles al usuario; si la conexión aún está arrancando o falla, se mantiene de forma transparente el placeholder actual *"Ejecutándose en ventana externa de QEMU"*).
5. **Previsualización del comando (`command_preview`):** Al igual que `qmp_port`, el puerto VNC efímero (`vnc_port`) es un detalle de ejecución en caliente y se pasa como `None` en las vistas previas de comando (`emit_launch_plan`).

---

## 1. Arquitectura de alto nivel

```
QEMU (-display <backend> -vnc 127.0.0.1:<port-5900>,share=force-shared)
        │  TCP loopback (RFB 3.8 · Raw + CopyRect + DesktopSize · BGRA32 LE)
        ▼
crates/rustq-display (hilo de fondo dedicado solo para la VM seleccionada)
        │  Único buffer Vec<u8> reutilizable (~4 MB @ 1280×800)
        │  Dirty rectangles in-place · 0% CPU en reposo · Throttled ~8 FPS
        ▼
crates/rustq-ui::display_view::VmDisplayView (Entity<VmDisplayView> aislada)
        │  Arc<gpui::RenderImage> + window.drop_image(prev_image) obligatorio
        ▼
views/dashboard.rs::render_stage_bezel (overlay intacto: pill flotante encima)
```

---

## 2. Cambios en `crates/rustq-core`

### 2.1 `crates/rustq-core/src/domain.rs`
Añadir `vnc_port: Option<u16>` a `VmProcessInfo`:
```rust
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VmProcessInfo {
    pub vm_id: String,
    pub pid: u32,
    pub qmp_port: Option<u16>,
    pub vnc_port: Option<u16>,
}
```

### 2.2 `crates/rustq-core/src/ports.rs`
En el trait `VmProcessManager`, añadir un método con implementación por defecto para no romper mocks/tests existentes:
```rust
fn vnc_port(&self, _vm_id: &str) -> Option<u16> {
    None
}
```

---

## 3. Cambios en `crates/rustq-qemu`

### 3.1 Asignación segura de puerto VNC (`>= 5900`) — ¡DETALLE CRÍTICO DE QEMU!
**Regla de QEMU:** `-vnc 127.0.0.1:<N>` escucha en el puerto TCP **`5900 + N`**.  
- Nunca pasar el puerto TCP directo sin restar `5900`, ni usar un puerto `< 5900`.
- Implementar `allocate_vnc_port() -> Option<u16>` (en `qmp.rs` o en un helper de `runner.rs`):
  - Enlazar `TcpListener::bind("127.0.0.1:0")` y verificar `port >= 5900` (en Windows/Linux/macOS los puertos efímeros del SO siempre son `>= 32768`, así que `port >= 5900` se cumple al primer intento; hacer un pequeño bucle de hasta 8 intentos como salvaguarda).
  - El número de display para QEMU es `let display_num = port - 5900;`.
  - Argumentos a emitir:
    ```rust
    args.push("-vnc".to_string());
    args.push(format!("127.0.0.1:{display_num},share=force-shared"));
    ```

### 3.2 `crates/rustq-qemu/src/emit.rs`
- Mantener `emit_launch_plan(plan, qmp_port, tpm_socket)` retrocompatible (llama internamente con `vnc_port: None`).
- Extender `EmittedFirmwarePaths` o añadir `emit_launch_plan_full(..., vnc_port: Option<u16>)` (o añadir `vnc_port: Option<u16>` a `emit_launch_plan_with_paths` actualizando sus llamadores internos).
- Solo emitir `-vnc 127.0.0.1:{port - 5900},share=force-shared` cuando `vnc_port` es `Some(port)` con `port >= 5900`.
- Añadir test unitario en `crates/rustq-qemu/src/lib.rs` verificando que `vnc_port: Some(5942)` emite `["-vnc", "127.0.0.1:42,share=force-shared"]` y `vnc_port: None` no emite `-vnc`.

### 3.3 `crates/rustq-qemu/src/runner.rs`
- En `ManagedVmProcess`, añadir `vnc_port: Option<u16>`.
- En `LocalVmProcessManager::start_planned_vm`:
  - Reservar `let vnc_port = allocate_vnc_port();`.
  - Pasarlo al emisor de argumentos junto a `qmp_port`.
  - Guardarlo en `ManagedVmProcess` y devolverlo en `VmProcessInfo { vm_id, pid, qmp_port, vnc_port }`.
- Implementar `VmProcessManager::vnc_port(&self, vm_id: &str) -> Option<u16>` en `LocalVmProcessManager` (haciendo `prune_exited` antes de leer, igual que `qmp_port_for`).

---

## 4. Nuevo crate `crates/rustq-display` (RFB 3.8 puro en Rust seguro)

Añadir `"crates/rustq-display"` a `Cargo.toml` (`members` y `[workspace.dependencies]`).  
Dependencias mínimas: `thiserror`, `tracing` (cero dependencias C, cero `unsafe`).

### 4.1 Diseño del protocolo RFB 3.8 (`crates/rustq-display/src/rfb.rs`)
Implementar únicamente el subconjunto necesario de RFC 6143 sobre `std::net::TcpStream` (`set_nodelay(true)`, `set_read_timeout(Some(Duration::from_millis(250)))` para poder salir limpiamente al pedir parada):

1. **Handshake:**
   - Leer versión del servidor (12 bytes, ej. `RFB 003.008\n`).
   - Responder `b"RFB 003.008\n"`.
   - Leer lista de tipos de seguridad (`u8` count + `count` bytes). Verificar que existe `1` (`SecurityType::None`). Responder `[1u8]`.
   - Leer `SecurityResult` (`u32` big-endian; `0` = OK).
   - Enviar `ClientInit` (`[1u8]` = `shared-flag = true`).
   - Leer `ServerInit`: `width: u16`, `height: u16`, `pixel_format: [u8; 16]`, `name_len: u32` + `name` bytes.

2. **Negociación de formato BGRA32 directo (cero conversión por píxel para GPUI):**
   - Enviar `SetPixelFormat` (msg type `0`, 20 bytes) pidiendo exactamente **BGRA8 little-endian** (`[B, G, R, X]`):
     - `bits_per_pixel = 32`
     - `depth = 24`
     - `big_endian_flag = 0`
     - `true_colour_flag = 1`
     - `red_max = 255`, `green_max = 255`, `blue_max = 255`
     - `red_shift = 16`, `green_shift = 8`, `blue_shift = 0`
   - Al recibir rectángulos `Raw`, solo se fija el canal alpha (`pixel[3] = 255`) en el rectángulo sucio. **Cero swizzle RGB↔BGR**.

3. **Codificaciones (`SetEncodings`, msg type `2`):**
   - Pedir en orden:
     - `CopyRect` (`1`) — ideal al arrastrar ventanas o hacer scroll en el invitado.
     - `Raw` (`0`) — rapidísimo en loopback `127.0.0.1` sin coste de compresión CPU.
     - `DesktopSize` (`-223` / `0xFFFFFF21u32 as i32`) — pseudo-encoding obligatorio para redimensionar el framebuffer automáticamente cuando el SO invitado cambia de resolución (ej. de UEFI 800×600 al escritorio 1280×800).

4. **Bucle orientado a eventos (0 % CPU en reposo):**
   - Primera petición: `FramebufferUpdateRequest { incremental: 0, x: 0, y: 0, w, h }`.
   - Siguientes peticiones: `FramebufferUpdateRequest { incremental: 1, x: 0, y: 0, w, h }`.
   - En cada `FramebufferUpdate` (msg type `0`):
     - Aplicar cada rectángulo (`Raw`, `CopyRect`, `DesktopSize`) *in-place* sobre el único `Vec<u8>` (`width * height * 4`).
     - Limitar memoria por seguridad: rechazar dimensiones absurdas (`width == 0 || height == 0 || width > 4096 || height > 4096`).
     - Ignorar limpiamente `SetColourMapEntries (1)`, `Bell (2)` y `ServerCutText (3)` (consumiendo sus bytes exactos para no desincronizar el stream).
   - **Throttling en modo Preview:** dormir lo que falte hasta `125 ms` (**~8 FPS**) antes de enviar el siguiente `FramebufferUpdateRequest(incremental=1)`. Si el invitado no cambia nada, QEMU simplemente no responde hasta que haya un cambio real → **0 % CPU**.
   - **Reconexión inicial:** cuando la VM acaba de arrancar, QEMU puede tardar 150–800 ms en abrir el socket VNC. Reintentar conexión con backoff corto (`100 ms → 250 ms → 500 ms`, hasta ~10 s) mientras `stop` sea `false`.

### 4.2 API pública de `rustq-display` (`crates/rustq-display/src/lib.rs`)
```rust
pub struct DisplayFrame {
    pub width: u32,
    pub height: u32,
    pub generation: u64,
    /// BGRA8 little-endian (alpha = 255), listo para gpui::RenderImage.
    pub bgra: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayConnectionState {
    Disconnected,
    Connecting,
    Connected,
    Failed,
}

pub enum DisplayCommand {
    SetTargetFps(u32), // Fase 1: 8 FPS (preview) | 0 (pausado/minimizado) | Fase 2: 60 FPS
    KeyEvent { keysym: u32, down: bool },         // Preparado para Fase 2
    PointerEvent { x: u16, y: u16, buttons: u8 }, // Preparado para Fase 2
    Disconnect,
}

pub struct VncDisplaySession { /* handle con Arc<AtomicBool> stop + Sender<DisplayCommand> + JoinHandle */ }
```
- Al hacer `Drop` de `VncDisplaySession`, se activa `stop`, se cierra el socket y el hilo termina limpiamente sin fugas.
- El callback/canal hacia la UI entrega solo el **último frame** (política *latest-wins* / `Arc<Mutex<Option<DisplayFrame>>>` + señal de notificación) para que nunca se acumulen frames en cola si la UI va más lenta.

### 4.3 Tests unitarios obligatorios en `rustq-display`
- Test con `TcpListener` mock en `127.0.0.1:0` que simula un servidor RFB 3.8 mínimo:
  1. Verifica handshake + `SetPixelFormat` BGRA32 + `SetEncodings`.
  2. Envía un rectángulo `Raw` 4×4 y verifica que el buffer BGRA queda con alpha `255` y colores exactos.
  3. Envía un rectángulo `CopyRect` y verifica la copia correcta en el framebuffer.
  4. Envía un pseudo-rectángulo `DesktopSize` (ej. 8×6) y verifica que el buffer se redimensiona limpiamente.

---

## 5. Integración en `crates/rustq-ui` (`gpui 0.3.0`)

### 5.1 Nuevo módulo `crates/rustq-ui/src/display_view.rs` (`Entity<VmDisplayView>`)
**Por qué entidad aislada:** evita disparar `cx.notify()` sobre toda `RustQApp` 8 veces por segundo. Solo se repinta el viewport.

Responsabilidades de `VmDisplayView`:
- Campos:
  - `active_vm_id: Option<String>`
  - `active_port: Option<u16>`
  - `session: Option<VncDisplaySession>`
  - `latest_frame_slot: Arc<Mutex<Option<DisplayFrame>>>`
  - `current_image: Option<Arc<gpui::RenderImage>>`
  - `pending_drop_images: Vec<Arc<gpui::RenderImage>>`
  - `state: DisplayConnectionState`
- **Gestión estricta de memoria GPU en `gpui 0.3.0` (CRÍTICO):**
  - Comprobar la firma exacta de `gpui::RenderImage::new` en `gpui 0.3.0` (toma `SmallVec<[image::Frame; 1]>` donde el `RgbaImage` subyacente almacena bytes **BGRA**). Añadir `image` en `crates/rustq-ui/Cargo.toml` con la misma versión exacta que usa `gpui 0.3.0` (comprobar en `Cargo.lock`).
  - **SIEMPRE liberar la textura anterior en `render(window, cx)`:**
    ```rust
    for old in self.pending_drop_images.drain(..) {
        let _ = window.drop_image(old);
    }
    ```
    Cada vez que reemplazas `self.current_image` (por un frame nuevo, al cambiar de VM o al detenerla), empuja el `Arc<RenderImage>` anterior a `pending_drop_images` para que `window.drop_image(...)` lo libere en el siguiente `render` (o libéralo directamente si ya tienes `window`). **Si omites `window.drop_image`, GPUI filtrará ~4 MB de VRAM por frame.**
- **Ciclo de vida automático:**
  - Método `sync_target(&mut self, vm_id: Option<String>, vnc_port: Option<u16>, cx: &mut Context<Self>)`:
    - Si `(vm_id, vnc_port)` no cambió → no hacer nada.
    - Si cambió o es `None` → cerrar `self.session` anterior, mover `self.current_image.take()` a `pending_drop_images` y, si hay nuevo `(Some(id), Some(port))`, iniciar nueva `VncDisplaySession` + tarea `cx.spawn` que despierta la vista solo cuando `generation` avanza.
  - Solo existe **una** sesión VNC activa a la vez (la VM seleccionada actualmente). VMs no seleccionadas = **0 MB y 0 % CPU**.

### 5.2 Conexión en `crates/rustq-ui/src/app.rs` y `crates/rustq-ui/src/views/dashboard.rs`
- En `RustQApp`: guardar `pub display_view: Entity<VmDisplayView>` (inicializada en `RustQApp::new` con `cx.new(|_| VmDisplayView::new())`).
- En `sync_running_vms` y al cambiar de VM seleccionada (o al cambiar de ruta fuera de `NavRoute::Dashboard`): llamar a `self.display_view.update(cx, |dv, cx| dv.sync_target(target_vm_id, target_vnc_port, cx))`.
  - Si el usuario abre `Ajustes`, `Motor QEMU` o `Nueva máquina`, pasar `(None, None)` para pausar/desconectar el stream y gastar **0 % CPU**.
- En `views/dashboard.rs::render_stage_bezel`:
  - Cuando la VM está en ejecución (`VmRunState::Running` o `Paused`):
    - Renderizar `app.display_view.clone()` ocupando todo el interior del bisel (`size_full()`).
    - Dentro de `VmDisplayView::render`:
      - Si `current_image` es `Some(img)`: pintar `gpui::img(gpui::ImageSource::Render(img.clone())).size_full().object_fit(gpui::ObjectFit::Contain)`.
      - Si todavía está `Connecting` o `Failed`: renderizar el fallback elegante actual (*"Ejecutándose en ventana externa de QEMU"*).
    - **Mantener intacta** la barra flotante (`Pausar | Apagar | Snapshots | Reiniciar`) encima del viewport (en modo Simple) y el bisel `16:10` (en modo Avanzado `Resumen` / `Hardware`).

---

## 6. Checklist de verificación antes de dar por cerrada la Fase 1

- [ ] `crates/rustq-display` compila con `#![forbid(unsafe_code)]`, cero warnings de clippy y todos sus tests unitarios RFB (Raw, CopyRect, DesktopSize) en verde.
- [ ] Al arrancar una VM en RustQ, QEMU recibe `-vnc 127.0.0.1:<port-5900>,share=force-shared` además de su `-display` normal, y la vista previa del comando en UI sigue limpia sin `-vnc`.
- [ ] El viewport de RustQ (`Simple` y `Avanzado`) muestra en vivo el escritorio del invitado con la pill flotante funcionando encima.
- [ ] Al cambiar de resolución dentro del invitado (ej. arranque UEFI → escritorio), el preview se adapta sin colgarse ni desconectarse (`DesktopSize`).
- [ ] Al dejar la VM corriendo varios minutos, la memoria RAM de `rustq-desktop` se mantiene estable (confirmando que `window.drop_image` libera cada frame anterior).
- [ ] Al cambiar a otra VM, navegar a `Ajustes`/`Motor QEMU` o apagar la VM, la sesión VNC se desconecta inmediatamente.
- [ ] `cargo check --workspace` y `cargo test --workspace` pasan limpios.
