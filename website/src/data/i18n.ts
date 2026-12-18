export type Lang = 'es' | 'en';
export type ViewMode = 'simple' | 'advanced';

/**
 * Bilingual ES/EN helper for declarative Astro templates.
 * Switching `data-lang` and `data-mode` on `<html>` updates the entire page
 * instantaneously with zero layout shift and full static HTML fallback.
 */
export interface DualCopy {
  es: string;
  en: string;
}

export interface BayRow {
  label: DualCopy;
  value: DualCopy;
  note: DualCopy;
}

export const SITE_COPY = {
  meta: {
    title: 'RustQ — Virtual machines, without the hassle',
    description:
      'RustQ is a modern, portable desktop manager for QEMU virtual machines built with Rust and GPUI for Windows, Linux, and macOS. Switch between Simple and Advanced modes anytime.',
  },
  simpleBayRows: [
    {
      label: { es: 'Perfiles rápidos', en: 'Quick profiles' },
      value: { es: 'Windows, Linux y Laboratorio', en: 'Windows, Linux & Light Lab' },
      note: { es: '4 plantillas', en: '4 templates' },
    },
    {
      label: { es: 'Ajuste automático', en: 'Automatic tuning' },
      value: { es: 'Usa la aceleración de tu PC', en: 'Uses your PC hardware speed' },
      note: { es: 'Sin comandos', en: 'Zero setup' },
    },
    {
      label: { es: 'Avisos previos', en: 'Pre-launch checks' },
      value: { es: 'Detecta fallos antes de arrancar', en: 'Catches issues before boot' },
      note: { es: 'En lenguaje claro', en: 'Plain language' },
    },
    {
      label: { es: 'Ayuda Windows 11', en: 'Windows 11 assist' },
      value: { es: 'Asistente integrado si falta TPM', en: 'Built-in helper when TPM is missing' },
      note: { es: 'Automático', en: 'Automatic' },
    },
    {
      label: { es: 'Modo portable', en: 'Portable mode' },
      value: { es: 'Guarda todo en una sola carpeta', en: 'Keep everything in one folder' },
      note: { es: 'Sin instalador', en: 'No installer' },
    },
    {
      label: { es: 'Soporte sencillo', en: 'Easy troubleshooting' },
      value: { es: 'Copia o exporta el registro al instante', en: 'Copy or export logs in one click' },
      note: { es: 'Archivo .log', en: '.log export' },
    },
  ] satisfies BayRow[],
  advancedBayRows: [
    {
      label: { es: 'Acelerador', en: 'Accelerator' },
      value: { es: 'whpx / kvm / hvf / tcg', en: 'whpx / kvm / hvf / tcg' },
      note: { es: 'Solver de 6 ejes', en: '6-axis solver' },
    },
    {
      label: { es: 'Máquina', en: 'Machine' },
      value: { es: 'q35 / pc / virt', en: 'q35 / pc / virt' },
      note: { es: 'Política SMM + S3', en: 'SMM + S3 policy' },
    },
    {
      label: { es: 'Firmware', en: 'Firmware' },
      value: { es: 'OVMF / EDK2 · CombinedBios WHPX', en: 'OVMF / EDK2 · CombinedBios WHPX' },
      note: { es: 'Alternativa KB-001', en: 'KB-001 fallback' },
    },
    {
      label: { es: 'TPM / ISO ayuda', en: 'TPM / Assist ISO' },
      value: { es: 'swtpm (POSIX) · autounattend.xml', en: 'swtpm (POSIX) · autounattend.xml' },
      note: { es: 'KB-002 Rust puro', en: 'KB-002 pure Rust' },
    },
    {
      label: { es: 'CPU e ISA', en: 'CPU & ISA' },
      value: { es: 'cpu_catalog + cpu_algebra', en: 'cpu_catalog + cpu_algebra' },
      note: { es: 'Sondeo x86-64-v2', en: 'x86-64-v2 probe' },
    },
    {
      label: { es: 'Dispositivos y QMP', en: 'Devices & QMP' },
      value: { es: 'virtio-vga · virtio-net-pci · QMP', en: 'virtio-vga · virtio-net-pci · QMP' },
      note: { es: 'IR LaunchPlan único', en: 'Single LaunchPlan IR' },
    },
  ] satisfies BayRow[],
  simpleFeatures: [
    {
      title: { es: 'Discos, copias y clonado', en: 'Disks, snapshots & cloning' },
      desc: {
        es: 'Crea discos virtuales, amplíalos cuando crezcan tus datos, guarda puntos de restauración y clona máquinas en segundos.',
        en: 'Create virtual disks, expand them as your files grow, save restore points, and clone machines in seconds.',
      },
      tag: { es: 'Todo visual', en: 'Visual controls' },
    },
    {
      title: { es: 'Red segura y sencilla', en: 'Simple, safe networking' },
      desc: {
        es: 'Navega desde la máquina virtual sin configurar nada, abre puertos concretos con una tabla o déjala totalmente aislada.',
        en: 'Browse inside your VM out of the box, forward specific ports with a table, or run it completely isolated.',
      },
      tag: { es: 'NAT / Aislada', en: 'NAT / Isolated' },
    },
    {
      title: { es: 'Sin tocar tu sistema', en: 'Leaves your PC clean' },
      desc: {
        es: 'No instala controladores ocultos ni cambia variables del sistema. Con modo portable puedes llevar tus máquinas en un USB.',
        en: 'No hidden system installers or PATH edits. Portable mode lets you keep your machines inside one folder or USB drive.',
      },
      tag: { es: 'Portable', en: 'Portable' },
    },
    {
      title: { es: 'Tema oscuro, claro e idioma vivo', en: 'Dark, light & live language' },
      desc: {
        es: 'Interfaz rápida con aceleración GPU, cambio instantáneo entre tema oscuro/claro/auto y traducción completa ES/EN.',
        en: 'Fast GPU-accelerated interface with instant Dark/Light/Auto themes and full Spanish & English localization.',
      },
      tag: { es: 'ES / EN', en: 'ES / EN' },
    },
  ],
  advancedFeatures: [
    {
      title: { es: 'Almacenamiento y snapshots qcow2', en: 'Storage & qcow2 snapshots' },
      desc: {
        es: 'Inspección real vía qemu-img info, discos de datos secundarios, redimensionado, snapshots internos qcow2 y clonado.',
        en: 'Real inspection via qemu-img info, secondary data disks, resizing, internal qcow2 snapshots, and VM cloning.',
      },
      tag: { es: 'qemu-img', en: 'qemu-img' },
    },
    {
      title: { es: 'NAT hostfwd y QMP en Rust puro', en: 'NAT hostfwd & pure-Rust QMP' },
      desc: {
        es: 'Reenvío de puertos interactivo (virtio-net-pci, e1000, rtl8139), modo -nic none y control ACPI/reset/pause por TCP QMP.',
        en: 'Interactive port forwarding (virtio-net-pci, e1000, rtl8139), -nic none mode, and ACPI/reset/pause over local TCP QMP.',
      },
      tag: { es: 'TCP QMP', en: 'TCP QMP' },
    },
    {
      title: { es: 'Detección de QEMU en 4 niveles', en: '4-tier QEMU discovery' },
      desc: {
        es: 'Ruta manual → data/runtime/qemu portable → ubicaciones estándar del SO → PATH, más importación ZIP verificada con SHA-256.',
        en: 'Manual path → portable data/runtime/qemu → OS defaults → PATH, plus SHA-256 verified portable ZIP import.',
      },
      tag: { es: 'SHA-256', en: 'SHA-256' },
    },
    {
      title: { es: 'GPUI 0.3.0 y logs anonimizados', en: 'GPUI 0.3.0 & sanitized logs' },
      desc: {
        es: 'Buffer circular de 500 líneas ([qemu:stderr], [qemu:stdout], [rustq]) y sanitize_logs_for_issue() antes de abrir issues.',
        en: '500-line circular buffer ([qemu:stderr], [qemu:stdout], [rustq]) and sanitize_logs_for_issue() before reporting bugs.',
      },
      tag: { es: '500 líneas', en: '500 lines' },
    },
  ],
  kbIncidents: [
    {
      id: 'KB-001',
      confidence: { es: 'confirmado', en: 'confirmed' },
      target: 'WHPX · UEFI Secure Boot',
      title: {
        es: 'Pantalla negra con edk2-x86_64-secure-code.fd bajo WHPX',
        en: 'Black screen with edk2-x86_64-secure-code.fd under WHPX',
      },
      cause: {
        es: 'El firmware upstream exige SMM_REQUIRE=TRUE (-machine q35,smm=on + split pflash), no soportado por WHPX.',
        en: 'Upstream firmware requires SMM_REQUIRE=TRUE (-machine q35,smm=on + split pflash), unsupported under WHPX.',
      },
      resolution: {
        es: 'Fallback automático a UEFI estándar combinado (-bios ovmf-whpx.fd) con aviso explícito; Secure Boot estricto sigue activo en KVM y TCG.',
        en: 'Automatic fallback to combined non-SMM UEFI (-bios ovmf-whpx.fd) with clear notice; strict Secure Boot stays active on KVM and TCG.',
      },
    },
    {
      id: 'KB-002',
      confidence: { es: 'confirmado', en: 'confirmed' },
      target: 'Windows host · QEMU CONFIG_TPM=n',
      title: {
        es: 'QEMU upstream desactiva la emulación TPM 2.0 en Windows',
        en: 'Upstream QEMU disables TPM 2.0 emulation on Windows',
      },
      cause: {
        es: 'meson.build restringe CONFIG_TPM a sistemas POSIX; qemu-system-x86_64.exe no compila tpm-crb ni tpm-tis.',
        en: 'meson.build restricts CONFIG_TPM to POSIX hosts; qemu-system-x86_64.exe excludes tpm-crb and tpm-tis.',
      },
      resolution: {
        es: 'Linux y macOS incluyen swtpm en el runtime portable. En Windows, rustq-qemu genera una ISO autounattend.xml determinista en Rust puro.',
        en: 'Linux and macOS bundle swtpm in the portable runtime. On Windows, rustq-qemu generates a deterministic pure-Rust autounattend.xml assist ISO.',
      },
    },
  ],
};
