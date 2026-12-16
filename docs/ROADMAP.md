# RustQ — Hoja de Ruta (Roadmap)

Este documento resume los hitos ya completados de **RustQ** y las líneas de trabajo planificadas hacia `v1.0.0`.

## Versiones completadas

### `v0.1.0` — Base arquitectónica, ciclo de vida y runtime portable
- Workspace modular de 6 crates (`rustq-core`, `rustq-platform`, `rustq-qemu`, `rustq-runtime`, `rustq-ui`, `rustq-desktop`) con `gpui 0.3.0` + `gpui_platform 0.3.0` y `#![forbid(unsafe_code)]`.
- Detección de QEMU en 4 niveles, creación de discos con `qemu-img`, catálogo persistente en `vm.toml`, edición inline, importación de ZIP portable con verificación SHA-256, temas Claro/Oscuro/Automático, localización `es`/`en` y CI/Releases en GitHub Actions.

### `v0.2.0` — Rediseño visual, QMP, snapshots y gestión de discos
- Rediseño completo de interfaz con identidad visual industrial (carbono + naranja Rust) y presets adaptativos de CPU/RAM.
- Cliente TCP **QMP** puro en Rust (apagado ACPI elegante, reinicio, pausa/reanudación y consulta de estado).
- Inspección real con `qemu-img info`, redimensionado de disco, discos de datos secundarios, gestión completa de snapshots internos `qcow2` y clonado de máquinas virtuales.
- Mejora de entrada y vídeo en QEMU (`qemu-xhci`, `usb-tablet`, `usb-kbd`, `virtio-vga` con EDID y `zoom-to-fit=on`).

### `v0.3.0` — Firmware UEFI, red NAT, diagnóstico y compatibilidad de CPU
- Selector de firmware **BIOS / UEFI (OVMF/EDK2)** con detección automática, NVRAM por VM y firmware unificado (`ovmf-whpx.fd`) bajo WHPX.
- Orden de arranque configurable (`Disco -> ISO`, `ISO -> Disco`, `Menú de arranque`) y 4 perfiles rápidos de creación (**Linux Desktop**, **Linux Server**, **Windows**, **Laboratorio ligero**).
- Configuración de red NAT con tabla visual de redirección de puertos (`hostfwd`), selección de adaptador (`virtio-net-pci`, `e1000`, `rtl8139`) y modo aislado (`-nic none`).
- Consola de **Logs** en vivo (buffer circular de 500 líneas con copiar, exportar `.log` y limpiar), filtros de estado en el Dashboard y atajos de teclado globales.
- Detección automática del procesador del equipo (incluyendo Intel 12ª–14ª gen / Core Ultra híbridos P+E y AMD Ryzen) con perfiles seguros para WHPX (`Westmere`, `kernel-irqchip` optimizado para Windows 11 / QEMU 11+) y estudio visual de **Parámetros avanzados de QEMU**.

## Próximos hitos

### Experiencia guiada, Modo Sencillo / Avanzado y prevención proactiva de errores
Consulta el diseño detallado en [docs/FUTURE_VISION.md](FUTURE_VISION.md):
- **Modo Sencillo por defecto** sin jerga técnica y **Modo Avanzado** opcional para usuarios que quieran ajustar parámetros internos de QEMU.
- **Detección integral del entorno** (versión de QEMU, OS del host, hipervisor, CPU y tipo de ISO) con comprobaciones previas al arranque (*pre-flight checks*).
- **Autocorrección guiada (*auto-healing*)** que interpreta fallos comunes de QEMU/WHPX/KVM y propone soluciones en un clic.

### Multiplataforma, runtime oficial y cierre `v1.0.0`
- **Soporte completo para Linux**: detección de `/dev/kvm` y permisos, rutas XDG estándar y empaquetado automatizado (`.tar.gz` / AppImage + `.sha256`).
- **Soporte completo para macOS**: detección de Hypervisor.framework (`hvf`), soporte nativo Apple Silicon (`aarch64`) / Intel (`x86_64`) y empaquetado `.dmg` / `.tar.gz`.
- **Runtime portable oficial de QEMU**: publicación de artefactos portables verificados con SHA-256 para descarga e instalación automática en un clic.
- **Estabilización `v1.0.0`**: pruebas end-to-end, auditoría de accesibilidad y rendimiento, y documentación completa de usuario.
