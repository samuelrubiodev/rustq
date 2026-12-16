# RustQ — Visión Futura de Experiencia de Usuario (UX)

Este documento recoge la dirección prevista para futuras versiones de **RustQ** con el objetivo de hacerlo accesible para cualquier usuario sin sacrificar la potencia que necesitan los perfiles técnicos.

## 1. Experiencia «User-Friendly» por defecto (Modo Sencillo)

El flujo principal de RustQ debe permitir crear y usar máquinas virtuales sin exigir conocimientos internos de QEMU ni jerga de virtualización (`-cpu`, `pflash`, `kernel-irqchip`, `virtio-vga`, `q35`, etc.):

- **Lenguaje claro y guiado**: preguntas directas como *«¿Qué sistema vas a instalar?»* y *«¿Cuántos recursos quieres asignar?»*, con explicaciones breves y comprensibles.
- **Valores óptimos sin fricción**: configuración lista para arrancar en un clic según el sistema elegido (Windows, Linux Desktop, Linux Server, laboratorio ligero) y las capacidades reales del equipo.
- **Acciones cotidianas en primer plano**: iniciar, pausar, apagar, guardar punto de restauración (snapshot), clonar o cambiar ISO sin exponer parámetros internos.

## 2. Detección automática integral y prevención proactiva de errores

En lugar de esperar a que QEMU falle con mensajes crípticos en consola, RustQ evolucionará hacia un motor de **diagnóstico preventivo y autocorrección**:

- **Detección completa del entorno anfitrión**:
  - Sistema operativo y compilación exacta (Windows 10 vs. Windows 11, Linux KVM, macOS HVF).
  - Versión exacta de QEMU instalada (para aplicar o evitar workarounds según versión, por ejemplo diferencias entre QEMU 9.x, 10.x y 11.x).
  - Arquitectura y modelo de procesador (Intel híbrido P+E, Intel estándar, AMD Ryzen/EPYC, Apple Silicon / ARM64).
  - Estado de hipervisores y permisos (WHPX/Hyper-V habilitado en Windows, acceso a `/dev/kvm` en Linux).
  - Detección automática del tipo de ISO (Windows 11, distribuciones Linux, etc.) para ajustar firmware UEFI/BIOS, orden de arranque y requisitos de CPU/RAM.
- **Comprobaciones previas al arranque (*Pre-flight Checks*)**:
  - Validar antes de lanzar QEMU que el firmware OVMF existe, que el disco y la ISO son accesibles, que la RAM asignada es razonable y que la combinación de acelerador + versión de QEMU + CPU es segura.
  - Avisar en lenguaje sencillo si falta algún requisito del sistema (por ejemplo, activar *Windows Hypervisor Platform*) con pasos directos para solucionarlo.
- **Análisis automático de errores (*Auto-Healing*)**:
  - Interpretar automáticamente patrones conocidos de error en `stderr` o bloqueos de arranque (como `VP exit code 4`, fallos de `pflash`, incompatibilidades de modelo de CPU o falta de aceleración).
  - Mostrar un diagnóstico claro y un botón de **«Aplicar solución recomendada y reintentar»** en lugar de obligar al usuario a investigar flags de QEMU.

## 3. Separación clara: Modo Sencillo vs. Modo Avanzado

RustQ ofrecerá un selector limpio (global en **Configuración** y/o por máquina) entre dos niveles de control:

- **Modo Sencillo (por defecto)**:
  - Oculta los detalles técnicos de bajo nivel (`-cpu`, `kernel-irqchip`, argumentos crudos de QEMU, vista del comando completo).
  - Mantiene todo gestionado automáticamente por el motor de compatibilidad de RustQ.
- **Modo Avanzado (Power User)**:
  - Desbloquea el estudio visual de parámetros de QEMU, selección manual de modelos de CPU, control de `kernel-irqchip`, extensiones Hyper-V, chips de flags personalizados, ajustes rápidos de diagnóstico, vista previa del comando exacto y consola de logs detallada.
  - Permite experimentar, depurar y ajustar máquinas complejas con total transparencia.
