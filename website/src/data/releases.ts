export type PlatformKey = 'windows' | 'linux' | 'macos';

export interface ReleaseAsset {
  key: PlatformKey;
  label: string;
  shortLabel: string;
  archiveExt: string;
  filename: string;
  sizeLabel: string;
  bytes: number;
  sha256: string;
  url: string;
  shaUrl: string;
  accelNote: {
    simple: { es: string; en: string };
    advanced: { es: string; en: string };
  };
  verifyCmd: string;
  extractHint: {
    es: string;
    en: string;
  };
}

export interface ReleaseData {
  tag: string;
  publishedAt: string;
  releaseUrl: string;
  repoUrl: string;
  issuesUrl: string;
  releasesApiUrl: string;
  compatKbUrl: string;
  runtimeChannelUrl: string;
  assets: Record<PlatformKey, ReleaseAsset>;
}

export const FALLBACK_RELEASE: ReleaseData = {
  tag: 'v0.4.0',
  publishedAt: '2026-12-17',
  releaseUrl: 'https://github.com/samuelrubiodev/rustq/releases/tag/v0.4.0',
  repoUrl: 'https://github.com/samuelrubiodev/rustq',
  issuesUrl: 'https://github.com/samuelrubiodev/rustq/issues',
  releasesApiUrl: 'https://api.github.com/repos/samuelrubiodev/rustq/releases?per_page=10',
  compatKbUrl: 'https://github.com/samuelrubiodev/rustq/releases/tag/compat-kb',
  runtimeChannelUrl: 'https://github.com/samuelrubiodev/rustq/releases/tag/runtime-qemu',
  assets: {
    windows: {
      key: 'windows',
      label: 'Windows x64 (.zip)',
      shortLabel: 'Windows x64',
      archiveExt: '.zip',
      filename: 'RustQ-v0.4.0-windows-x64-portable.zip',
      sizeLabel: '7.1 MB',
      bytes: 7400811,
      sha256: 'dda6e0c5685104805accacbce451a5fd83b9d08a8047991402d8dcd3f7ae960b',
      url: 'https://github.com/samuelrubiodev/rustq/releases/download/v0.4.0/RustQ-v0.4.0-windows-x64-portable.zip',
      shaUrl: 'https://github.com/samuelrubiodev/rustq/releases/download/v0.4.0/RustQ-v0.4.0-windows-x64-portable.zip.sha256',
      accelNote: {
        simple: {
          es: 'Portable: descomprime y abre RustQ.exe.',
          en: 'Portable: unzip and open RustQ.exe.',
        },
        advanced: {
          es: 'WHPX / TCG · Win11 Assist ISO para KB-001/KB-002.',
          en: 'WHPX / TCG · Win11 Assist ISO for KB-001/KB-002.',
        },
      },
      verifyCmd: 'Get-FileHash .\\RustQ-v0.4.0-windows-x64-portable.zip -Algorithm SHA256',
      extractHint: {
        es: 'Incluye portable.flag junto a RustQ.exe para guardar todo dentro de ./data/.',
        en: 'Ships portable.flag next to RustQ.exe to keep settings and machines inside ./data/.',
      },
    },
    linux: {
      key: 'linux',
      label: 'Linux x64 (.tar.gz)',
      shortLabel: 'Linux x64',
      archiveExt: '.tar.gz',
      filename: 'RustQ-v0.4.0-linux-x64-portable.tar.gz',
      sizeLabel: '7.1 MB',
      bytes: 7446532,
      sha256: '8b25aebf5c769861757da5df1960f9315fe19426e369ab5d117dd199af4f8a17',
      url: 'https://github.com/samuelrubiodev/rustq/releases/download/v0.4.0/RustQ-v0.4.0-linux-x64-portable.tar.gz',
      shaUrl: 'https://github.com/samuelrubiodev/rustq/releases/download/v0.4.0/RustQ-v0.4.0-linux-x64-portable.tar.gz.sha256',
      accelNote: {
        simple: {
          es: 'Portable: extrae el archivo y ejecuta RustQ.',
          en: 'Portable: extract the archive and run RustQ.',
        },
        advanced: {
          es: 'KVM (/dev/kvm) / TCG · swtpm y OVMF Secure Boot.',
          en: 'KVM (/dev/kvm) / TCG · swtpm and OVMF Secure Boot.',
        },
      },
      verifyCmd: 'sha256sum RustQ-v0.4.0-linux-x64-portable.tar.gz',
      extractHint: {
        es: 'Asegúrate de tener acceso a /dev/kvm para aceleración por hardware.',
        en: 'Ensure your user has /dev/kvm read/write access for hardware acceleration.',
      },
    },
    macos: {
      key: 'macos',
      label: 'macOS ARM64 (.tar.gz)',
      shortLabel: 'macOS ARM64',
      archiveExt: '.tar.gz',
      filename: 'RustQ-v0.4.0-macos-arm64-portable.tar.gz',
      sizeLabel: '5.6 MB',
      bytes: 5876791,
      sha256: 'db4e7553032dccef2ea834dc9cca07fdf063cea496ddc1d15ffbb8d9fe7697ff',
      url: 'https://github.com/samuelrubiodev/rustq/releases/download/v0.4.0/RustQ-v0.4.0-macos-arm64-portable.tar.gz',
      shaUrl: 'https://github.com/samuelrubiodev/rustq/releases/download/v0.4.0/RustQ-v0.4.0-macos-arm64-portable.tar.gz.sha256',
      accelNote: {
        simple: {
          es: 'Apple Silicon: extrae el archivo y abre RustQ.',
          en: 'Apple Silicon: extract the archive and launch RustQ.',
        },
        advanced: {
          es: 'HVF (Hypervisor.framework) / TCG · swtpm POSIX.',
          en: 'HVF (Hypervisor.framework) / TCG · POSIX swtpm.',
        },
      },
      verifyCmd: 'shasum -a 256 RustQ-v0.4.0-macos-arm64-portable.tar.gz',
      extractHint: {
        es: 'Pensado para Mac con Apple Silicon (M1–M4). Compatible con QEMU vía Homebrew o paquete portable.',
        en: 'Built for Apple Silicon Macs (M1–M4). Works with Homebrew QEMU or portable runtime bundles.',
      },
    },
  },
};

export interface CrateEntry {
  name: string;
  deps: string;
  summary: { es: string; en: string };
}

export const WORKSPACE_CRATES: CrateEntry[] = [
  {
    name: 'rustq-desktop',
    deps: 'all crates',
    summary: {
      es: 'Punto de composición, carga de KB en 3 capas, logging e inyección de dependencias.',
      en: 'Composition root, 3-layer KB loader, logging, and dependency injection.',
    },
  },
  {
    name: 'rustq-core',
    deps: 'none',
    summary: {
      es: 'Modelos de dominio puros, configuración, validación y traits de servicio.',
      en: 'Pure domain models, settings, validation, and service traits.',
    },
  },
  {
    name: 'rustq-compat',
    deps: 'rustq-core',
    summary: {
      es: 'Solver puro de 6 ejes, diagnósticos, recuperación y reglas default-kb.toml.',
      en: '100% pure 6-axis solver, diagnostics, recovery, and default-kb.toml.',
    },
  },
  {
    name: 'rustq-platform',
    deps: 'rustq-core, rustq-compat',
    summary: {
      es: 'Rutas del SO, portable.flag, detección HostFacts y persistencia TOML.',
      en: 'OS paths, portable.flag, HostFacts probing, and TOML persistence.',
    },
  },
  {
    name: 'rustq-qemu',
    deps: 'rustq-core, rustq-compat',
    summary: {
      es: 'Sondeo QEMU, inspector ISO, Win11 assist ISO, cliente QMP y ejecución.',
      en: 'QEMU prober, ISO inspector, Win11 assist ISO, QMP client, and runner.',
    },
  },
  {
    name: 'rustq-runtime',
    deps: 'rustq-core',
    summary: {
      es: 'Manifiesto fijado, verificación SHA-256 y sincronización remota compat-kb.',
      en: 'Pinned runtime manifest, SHA-256 verifier, and remote compat-kb sync.',
    },
  },
  {
    name: 'rustq-ui',
    deps: 'rustq-core, rustq-compat',
    summary: {
      es: 'Vistas GPUI 0.3.0, temas oscuro/claro, iconos SVG y localización ES/EN.',
      en: 'GPUI 0.3.0 views, dark/light themes, SVG icons, and ES/EN i18n.',
    },
  },
];

export const DOC_LINKS = [
  {
    id: 'compat',
    path: 'https://github.com/samuelrubiodev/rustq/blob/main/docs/COMPATIBILITY_ENGINE.md',
    file: 'docs/COMPATIBILITY_ENGINE.md',
    simpleTitle: { es: 'Cómo evita errores de arranque', en: 'How boot checks work' },
    advTitle: { es: 'Motor rustq-compat y reglas KB', en: 'rustq-compat Engine & KB Rules' },
    simpleDesc: {
      es: 'Explicación de cómo RustQ revisa tu equipo y propone soluciones seguras.',
      en: 'How RustQ inspects your PC and suggests safe fixes.',
    },
    advDesc: {
      es: 'Solver de 6 ejes, IR LaunchPlan, KB de 3 capas y guía para añadir reglas.',
      en: '6-axis solver, LaunchPlan IR, 3-layer KB, and rule authoring guide.',
    },
  },
  {
    id: 'runtime',
    path: 'https://github.com/samuelrubiodev/rustq/blob/main/docs/RUNTIME_PACKAGING.md',
    file: 'docs/RUNTIME_PACKAGING.md',
    simpleTitle: { es: 'Instalar o traer tu QEMU portable', en: 'Install or import portable QEMU' },
    advTitle: { es: 'Empaquetado del canal runtime-qemu', en: 'Portable QEMU Runtime Packaging' },
    simpleDesc: {
      es: 'Opciones con winget, Homebrew, apt o importando un archivo ZIP.',
      en: 'Options using winget, Homebrew, apt, or importing a ZIP archive.',
    },
    advDesc: {
      es: 'Manifiesto v1, verificación SHA-256, zip-slip y scripts de empaquetado.',
      en: 'Schema v1 manifest, SHA-256 checks, zip-slip guard, and build scripts.',
    },
  },
  {
    id: 'arch',
    path: 'https://github.com/samuelrubiodev/rustq/blob/main/docs/architecture.md',
    file: 'docs/architecture.md',
    simpleTitle: { es: 'Cómo está hecho por dentro', en: 'How RustQ is built' },
    advTitle: { es: 'Arquitectura y decisiones (ADRs)', en: 'Architecture & ADRs' },
    simpleDesc: {
      es: 'Resumen claro de la app de escritorio escrita en Rust.',
      en: 'Overview of the desktop application written in Rust.',
    },
    advDesc: {
      es: 'Grafo acíclico de 7 crates, ADR-001 a ADR-007 y reglas de pureza.',
      en: 'Acyclic 7-crate graph, ADR-001..ADR-007, and purity invariants.',
    },
  },
  {
    id: 'dev',
    path: 'https://github.com/samuelrubiodev/rustq/blob/main/docs/development.md',
    file: 'docs/development.md',
    simpleTitle: { es: 'Compilar desde el código fuente', en: 'Build from source' },
    advTitle: { es: 'Guía de desarrollo y compat_probe', en: 'Development & compat_probe Guide' },
    simpleDesc: {
      es: 'Pasos si quieres probar RustQ directamente desde GitHub.',
      en: 'Steps if you want to build RustQ directly from GitHub.',
    },
    advDesc: {
      es: 'Requisitos Windows/Linux, cargo test, clippy y CLI compat_probe.',
      en: 'Windows/Linux deps, cargo test, clippy, and compat_probe CLI.',
    },
  },
  {
    id: 'contributing',
    path: 'https://github.com/samuelrubiodev/rustq/blob/main/CONTRIBUTING.md',
    file: 'CONTRIBUTING.md',
    simpleTitle: { es: 'Cómo ayudar al proyecto', en: 'How to help the project' },
    advTitle: { es: 'Guía de contribución', en: 'Contributing Guide' },
    simpleDesc: {
      es: 'Cómo enviar ideas, reportes de fallos o traducciones.',
      en: 'How to share ideas, bug reports, or translations.',
    },
    advDesc: {
      es: 'Flujo de ramas (dev/main), reglas del workspace y checklist de PR.',
      en: 'Branching (dev/main), workspace invariants, and PR verification.',
    },
  },
  {
    id: 'roadmap',
    path: 'https://github.com/samuelrubiodev/rustq/blob/main/docs/ROADMAP.md',
    file: 'docs/ROADMAP.md',
    simpleTitle: { es: 'Qué viene en próximas versiones', en: 'What is coming next' },
    advTitle: { es: 'Roadmap y hitos hasta v1.0.0', en: 'Roadmap & Milestones to v1.0.0' },
    simpleDesc: {
      es: 'Lo que ya funciona hoy y lo que estamos preparando.',
      en: 'What works today and what is planned next.',
    },
    advDesc: {
      es: 'Hitos v0.1.0–v0.4.0, fases 0–4 de rustq-compat y camino a v1.0.0.',
      en: 'v0.1.0–v0.4.0 releases, rustq-compat phases 0–4, and v1.0.0 plan.',
    },
  },
];
