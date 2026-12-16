# RustQ — Hoja de Ruta (Roadmap)

Este documento detalla el estado actual del proyecto tras el cierre de `v0.1.0` (Fases 1 a 3) y las fases planificadas para llevar **RustQ** hasta una versión `v1.0.0` completa, pulida y multiplataforma.

## Estado completado (`v0.1.0`)

- **Fase 1 — Base arquitectónica y sistema de diseño**: workspace modular de 6 crates (`rustq-core`, `rustq-platform`, `rustq-qemu`, `rustq-runtime`, `rustq-ui`, `rustq-desktop`) con `gpui 0.3.0` + `gpui_platform 0.3.0`, temas Claro/Oscuro/Automático, localización `es`/`en`, detección de QEMU y CI en Linux y Windows.
- **Fase 2 — Ciclo de vida de máquinas virtuales**: catálogo persistente de VMs, creación de discos `qcow2` mediante `qemu-img`, asistente interactivo de creación, arranque/parada/borrado desde el Dashboard y selectores nativos de archivos y carpetas.
- **Fase 3 — Edición inline, monitoreo y runtime portable**: edición inline de VMs con vista previa del comando QEMU, montar/expulsar ISO, monitor de procesos en segundo plano cada 2 s, barra de progreso real de descargas, importación de ZIP portable local, soporte para `runtime-manifest.toml`, script `scripts/package-qemu-runtime.ps1` y workflow automático de releases (`.github/workflows/release.yml`).

---

## Fase 3.5 — Rediseño visual y refinamiento UI/UX (`v0.1.5`) *(Recomendada antes de Fase 4)*

**Objetivo**: consolidar la identidad visual definitiva de RustQ en `rustq-ui` antes de incorporar pantallas más densas (snapshots, QMP, red, UEFI y logs), evitando rediseñar el doble de vistas más adelante.

### Alcance
- **Composición y layout general**:
  - Revisar proporciones de barra lateral, cabecera, contenedor principal y densidad de información en ventanas de escritorio reales en Windows x64.
  - Mejorar la separación entre la vista general (lista/grid de VMs) y el inspector o vista de detalle de la máquina seleccionada.
- **Sistema de diseño y temas (`theme.rs`)**:
  - Refinar las paletas **Claro** y **Oscuro** con contraste más equilibrado, superficies escalonadas (fondo base, panel elevado, tarjeta interactiva) y bordes más sutiles en la línea de Zed, Linear, Raycast y Arc.
  - Revisar escala tipográfica, pesos, alineaciones tabulares para métricas (CPU, RAM, disco) e interlineados.
- **Componentes reutilizables (`components.rs`)**:
  - Elevar el acabado de botones (primario, secundario, *ghost*, destructivo), selectores segmentados, campos de texto, badges de estado, barra de progreso y confirmaciones inline/modales.
  - Pulir el estado vacío del Dashboard y añadir microinteracciones discretas (estados *hover/active/focus*, indicadores de carga y feedback de acciones).

### Crates implicados
- `rustq-ui` (sin cambios en el dominio ni en el motor QEMU).
- `resources/icons/` (iconografía SVG coherente).

### Criterios de salida
- Validación visual directa en Windows x64 en modo Claro y Oscuro.
- Componentes documentados y reutilizables listos para las vistas de Fase 4 y Fase 5.
- `cargo fmt`, `cargo clippy --workspace --all-targets --locked -- -D warnings` y tests en verde.

---

## Fase 4 — Control avanzado de VMs, QMP y almacenamiento (`v0.2.0`)

**Objetivo**: pasar de un control básico por proceso a una gestión profesional del ciclo de vida y almacenamiento de las máquinas virtuales.

### Alcance
- **Protocolo QMP (*QEMU Machine Protocol*)**:
  - Lanzar QEMU con socket/puerto QMP local aislado por VM (`-qmp`).
  - Implementar cliente QMP en `rustq-qemu` para **apagado ACPI elegante** (`system_powerdown`), reinicio (`system_reset`), pausa/reanudación (`stop`/`cont`) y consulta de estado real (`query-status`).
  - Mantener parada forzada solo como opción explícita de respaldo si el invitado no responde.
- **Gestión de snapshots (`qemu-img snapshot`)**:
  - Listar, crear (con nombre y marca temporal), restaurar y eliminar snapshots internos en discos `qcow2`.
  - Validaciones de seguridad (bloquear restauración/borrado mientras la VM está en ejecución o advertir al usuario con confirmación clara).
- **Gestión avanzada de discos virtuales**:
  - Inspección real con `qemu-img info --output=json` (tamaño virtual vs. tamaño real en disco, formato, cadena de respaldo).
  - Redimensionado de discos (`qemu-img resize`) con advertencia sobre particiones dentro del sistema invitado.
  - Soporte para adjuntar un segundo disco de datos a una VM.
- **Clonado y portabilidad de configuración**:
  - Clonar una VM existente (copia completa de disco `qcow2` + nuevo ID y configuración independiente).

### Crates implicados
- `rustq-core`: modelos `VmSnapshot`, `DiskInfo`, nuevos traits/métodos en `VmProcessRunner` y `DiskManager`.
- `rustq-qemu`: cliente QMP ligero, parser JSON de `qemu-img info`, operaciones de `qemu-img snapshot` y `resize`.
- `rustq-ui`: pestañas/panel de **Snapshots** y **Almacenamiento** en el detalle de cada VM, botón de apagado ACPI vs. forzado.
- `resources/locales/`: claves en `es.toml` y `en.toml`.

### Criterios de salida
- Tests unitarios para serialización/comandos QMP, parsing de `qemu-img info` y ciclo de snapshots.
- Todas las operaciones de disco y QMP ejecutadas fuera del hilo de UI con estados de progreso y manejo explícito de errores.

---

## Fase 5 — Red, firmware moderno y consola integrada (`v0.3.0`)

**Objetivo**: cubrir los requisitos reales de sistemas operativos modernos (Windows 11, distribuciones Linux actuales, servidores de laboratorio) y facilitar el diagnóstico dentro de la propia aplicación.

### Alcance
- **Firmware y arranque moderno**:
  - Selector de firmware **BIOS / UEFI (OVMF)** con detección automática de `OVMF_CODE`/`OVMF_VARS` (incluyendo copia por VM de variables NVRAM).
  - Configuración explícita de orden de arranque (ISO primero, disco primero, menú de arranque).
  - Perfiles rápidos en el asistente de creación (Linux Desktop, Linux Server, Windows, Laboratorio ligero) que preconfiguran CPU, RAM, red `virtio-net` y gráficos recomendados.
- **Configuración de red**:
  - Red NAT (*user-mode*) con tabla visual de **redirección de puertos** (`hostfwd`, por ejemplo SSH `2222 -> 22`, HTTP `8080 -> 80`).
  - Selección de modelo de adaptador de red (`virtio-net-pci`, `e1000`, `rtl8139`) y opción de aislar la VM sin red.
- **Visor de logs y diagnóstico**:
  - Captura de `stdout`/`stderr` de QEMU en buffer circular y panel de logs en vivo dentro de la UI con botón de copiar y exportar.
  - Buscador instantáneo y filtros por estado (todas, en ejecución, detenidas) en el Dashboard.
  - Atajos de teclado principales (nueva VM, buscar, preferencias).

### Crates implicados
- `rustq-core`: modelos `FirmwareMode`, `PortForwardRule`, `NetworkConfig`, `VmPreset`.
- `rustq-qemu`: generación de argumentos `-drive if=pflash` (OVMF), `-netdev user,hostfwd=...`, captura estructurada de logs.
- `rustq-ui`: UI de redirección de puertos, selector de presets en el asistente, visor de logs y buscador en Dashboard.
- `resources/locales/`: claves en `es.toml` y `en.toml`.

### Criterios de salida
- Tests de construcción de comandos QEMU para UEFI/OVMF y reglas `hostfwd` (incluyendo validación de puertos duplicados o inválidos).
- Arranque verificado de una ISO UEFI moderna y captura limpia de logs en caso de error de QEMU.

---

## Fase 6 — Multiplataforma, runtime oficial y cierre `v1.0.0`

**Objetivo**: completar el soporte nativo para Linux y macOS sin duplicar lógica de dominio, habilitar la descarga oficial en un clic del runtime portable de QEMU y estabilizar el producto para `v1.0.0`.

### Alcance
- **Soporte completo para Linux**:
  - Detección automática de `/dev/kvm` y permisos de usuario en `rustq-platform`.
  - Rutas XDG estándar (`config`, `data`, `cache`) y detección de QEMU y OVMF del sistema.
  - Empaquetado automatizado en `.github/workflows/release.yml` (tarball `.tar.gz` y/o AppImage + `.sha256`).
- **Soporte completo para macOS**:
  - Detección de Hypervisor.framework (`hvf`), arquitectura Apple Silicon (`aarch64`) / Intel (`x86_64`) y rutas de Homebrew/MacPorts en `rustq-platform`.
  - Soporte de emulación/virtualización coherente (`qemu-system-aarch64` / `qemu-system-x86_64`) y empaquetado `.dmg` / `.tar.gz` en releases.
- **Runtime portable oficial de QEMU**:
  - Publicación de un artefacto portable de QEMU para Windows x64 en GitHub Releases usando `scripts/package-qemu-runtime.ps1`.
  - Actualización del manifiesto embebido con la URL oficial y su hash **SHA-256 real y verificado**, habilitando la descarga e instalación automática en un clic.
- **Estabilización `v1.0.0`**:
  - Pruebas de integración end-to-end (creación de disco, validación de comando, verificación de runtime, migración segura de configuración).
  - Revisión de rendimiento, accesibilidad por teclado, documentación de usuario y guía de contribución (`CONTRIBUTING.md`).

### Criterios de salida
- CI y workflow de Release en verde para Windows x64, Linux x64 y macOS.
- Descarga e instalación automática de QEMU verificada con SHA-256 real.
- Lanzamiento estable `v1.0.0` en `main`.
