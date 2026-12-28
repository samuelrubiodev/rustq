import {
  GITHUB_RELEASES_API_URL,
  GITHUB_REPO_URL,
  buildVerifyCommand,
  fetchLatestRelease,
  formatBytes,
  type PlatformKey,
  type ReleaseAsset,
  type ReleaseData,
} from '../lib/releaseResolver';

export type { PlatformKey, ReleaseAsset, ReleaseData };

const FALLBACK_TAG = 'v1.0.0';
const FALLBACK_DOWNLOAD_BASE = `${GITHUB_REPO_URL}/releases/download/${FALLBACK_TAG}`;

function createFallbackAsset(
  input: Omit<ReleaseAsset, 'sizeLabel' | 'url' | 'shaUrl' | 'verifyCmd' | 'available'>
): ReleaseAsset {
  const url = `${FALLBACK_DOWNLOAD_BASE}/${input.filename}`;
  return {
    ...input,
    sizeLabel: formatBytes(input.bytes),
    url,
    shaUrl: `${url}.sha256`,
    verifyCmd: buildVerifyCommand(input.key, input.filename),
    available: true,
  };
}

/**
 * Offline/rate-limit fallback snapshot used only when the GitHub Releases API
 * is unreachable both at build time and in the browser.
 */
export const FALLBACK_RELEASE: ReleaseData = {
  tag: FALLBACK_TAG,
  publishedAt: '2026-12-28',
  releaseUrl: `${GITHUB_REPO_URL}/releases/tag/${FALLBACK_TAG}`,
  repoUrl: GITHUB_REPO_URL,
  issuesUrl: `${GITHUB_REPO_URL}/issues`,
  releasesApiUrl: GITHUB_RELEASES_API_URL,
  compatKbUrl: `${GITHUB_REPO_URL}/releases/tag/compat-kb`,
  runtimeChannelUrl: `${GITHUB_REPO_URL}/releases/tag/runtime-qemu`,
  assets: {
    windows: createFallbackAsset({
      key: 'windows',
      label: 'Windows x64 (.zip)',
      shortLabel: 'Windows x64',
      archiveExt: '.zip',
      filename: `RustQ-${FALLBACK_TAG}-windows-x64-portable.zip`,
      bytes: 9376720,
      sha256: 'a4b4f3f74099a9ca11b96e08ed1f430307f2a337d836574f32e42e7ca720d183',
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
      extractHint: {
        es: 'Incluye portable.flag junto a RustQ.exe para guardar todo dentro de ./data/.',
        en: 'Ships portable.flag next to RustQ.exe to keep settings and machines inside ./data/.',
      },
    }),
    linux: createFallbackAsset({
      key: 'linux',
      label: 'Linux x64 (.tar.gz)',
      shortLabel: 'Linux x64',
      archiveExt: '.tar.gz',
      filename: `RustQ-${FALLBACK_TAG}-linux-x64-portable.tar.gz`,
      bytes: 15012489,
      sha256: '883bb4f35928c10773fa573ec762d4adb9bc9ba1508ea2d73ea3aeaf604bbf08',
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
      extractHint: {
        es: 'Asegúrate de tener acceso a /dev/kvm para aceleración por hardware.',
        en: 'Ensure your user has /dev/kvm read/write access for hardware acceleration.',
      },
    }),
    macos: createFallbackAsset({
      key: 'macos',
      label: 'macOS ARM64 (.tar.gz)',
      shortLabel: 'macOS ARM64',
      archiveExt: '.tar.gz',
      filename: `RustQ-${FALLBACK_TAG}-macos-arm64-portable.tar.gz`,
      bytes: 7824780,
      sha256: '0a9379487875e0aa703950543eef5df58f3be85f64bb1faa0aea3029ccbaf3e3',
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
      extractHint: {
        es: 'Pensado para Mac con Apple Silicon (M1–M4). Compatible con QEMU vía Homebrew o paquete portable.',
        en: 'Built for Apple Silicon Macs (M1–M4). Works with Homebrew QEMU or portable runtime bundles.',
      },
    }),
  },
};

/**
 * Resolves the latest stable release once per build (memoized in Node).
 */
export function getLatestRelease(): Promise<ReleaseData> {
  return fetchLatestRelease(FALLBACK_RELEASE);
}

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
    advTitle: { es: 'Roadmap y hitos', en: 'Roadmap & Milestones' },
    simpleDesc: {
      es: 'Lo que ya funciona hoy y lo que estamos preparando.',
      en: 'What works today and what is planned next.',
    },
    advDesc: {
      es: 'Hitos de lanzamiento, fases de rustq-compat y hoja de ruta.',
      en: 'Release milestones, rustq-compat phases, and roadmap.',
    },
  },
];
