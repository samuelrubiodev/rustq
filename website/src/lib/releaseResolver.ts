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
  available: boolean;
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

export interface GitHubReleaseAsset {
  name?: string;
  size?: number;
  digest?: string | null;
  browser_download_url?: string;
}

export interface GitHubRelease {
  tag_name?: string;
  html_url?: string;
  published_at?: string | null;
  draft?: boolean;
  prerelease?: boolean;
  assets?: GitHubReleaseAsset[];
}

export interface ParsedSemver {
  major: number;
  minor: number;
  patch: number;
}

export const PLATFORM_ORDER: readonly PlatformKey[] = ['windows', 'linux', 'macos'];
export const REPO_SLUG = 'samuelrubiodev/rustq';
export const GITHUB_REPO_URL = `https://github.com/${REPO_SLUG}`;
export const GITHUB_RELEASES_API_URL = `https://api.github.com/repos/${REPO_SLUG}/releases?per_page=30`;

const RELEASE_TAG_RE = /^v(\d+)\.(\d+)\.(\d+)$/;
const SHA256_DIGEST_RE = /^sha256:([a-f0-9]{64})$/i;
const RELEASE_CACHE_KEY = 'rustq-latest-release-v1';
const RELEASE_CACHE_TTL_MS = 5 * 60 * 1000;
const DEFAULT_TIMEOUT_MS = 8000;

const PLATFORM_ASSET_PATTERNS: Record<PlatformKey, RegExp> = {
  windows: /windows-x64-portable\.zip$/i,
  linux: /linux-x64-portable\.tar\.gz$/i,
  macos: /macos-arm64-portable\.tar\.gz$/i,
};

const buildTimeCache = new Map<string, Promise<ReleaseData>>();

export function isPlatformKey(value: string | null | undefined): value is PlatformKey {
  return value === 'windows' || value === 'linux' || value === 'macos';
}

/**
 * Parses stable app release tags strictly matching `vMAJOR.MINOR.PATCH`.
 * Rolling channels (`compat-kb`, `runtime-qemu`) and prereleases return null.
 */
export function parseReleaseSemver(tagName: string | null | undefined): ParsedSemver | null {
  if (typeof tagName !== 'string') return null;
  const match = RELEASE_TAG_RE.exec(tagName.trim());
  if (!match) return null;
  return {
    major: Number.parseInt(match[1], 10),
    minor: Number.parseInt(match[2], 10),
    patch: Number.parseInt(match[3], 10),
  };
}

export function compareSemverDesc(a: ParsedSemver, b: ParsedSemver): number {
  if (a.major !== b.major) return b.major - a.major;
  if (a.minor !== b.minor) return b.minor - a.minor;
  return b.patch - a.patch;
}

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return '';
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

export function shortSha256(hash: string): string {
  if (!hash || hash.length < 24) return hash || '';
  return `${hash.slice(0, 14)}…${hash.slice(-10)}`;
}

export function buildVerifyCommand(platform: PlatformKey, filename: string): string {
  if (!filename) return '';
  if (platform === 'windows') return `Get-FileHash .\\${filename} -Algorithm SHA256`;
  if (platform === 'linux') return `sha256sum ${filename}`;
  return `shasum -a 256 ${filename}`;
}

export function extractSha256Digest(digest: unknown): string {
  if (typeof digest !== 'string') return '';
  const match = SHA256_DIGEST_RE.exec(digest.trim());
  return match ? match[1].toLowerCase() : '';
}

function isSafeHttpsUrl(value: unknown): value is string {
  if (typeof value !== 'string') return false;
  try {
    return new URL(value).protocol === 'https:';
  } catch {
    return false;
  }
}

function hasPortableAsset(release: GitHubRelease): boolean {
  if (!Array.isArray(release.assets)) return false;
  return release.assets.some((asset) => {
    const name = typeof asset.name === 'string' ? asset.name : '';
    return PLATFORM_ORDER.some((platform) => PLATFORM_ASSET_PATTERNS[platform].test(name));
  });
}

/**
 * Selects the highest stable semver release that includes at least one portable asset.
 */
export function selectLatestAppRelease(releases: unknown): GitHubRelease | null {
  if (!Array.isArray(releases)) return null;

  const candidates: Array<{ release: GitHubRelease; semver: ParsedSemver }> = [];
  for (const item of releases) {
    if (!item || typeof item !== 'object') continue;
    const release = item as GitHubRelease;
    if (release.draft || release.prerelease) continue;
    const semver = parseReleaseSemver(release.tag_name);
    if (!semver || !hasPortableAsset(release)) continue;
    candidates.push({ release, semver });
  }

  candidates.sort((a, b) => compareSemverDesc(a.semver, b.semver));
  return candidates[0]?.release ?? null;
}

/**
 * Builds a fresh `ReleaseData` snapshot from a GitHub release without mutating `base`
 * and without mixing assets from different releases.
 */
export function resolveReleaseFromGitHub(
  base: ReleaseData,
  release: GitHubRelease
): ReleaseData | null {
  const tag = typeof release.tag_name === 'string' ? release.tag_name.trim() : '';
  if (!parseReleaseSemver(tag) || !Array.isArray(release.assets)) return null;

  const releaseUrl = isSafeHttpsUrl(release.html_url)
    ? release.html_url
    : `${base.repoUrl}/releases/tag/${encodeURIComponent(tag)}`;

  const publishedAt =
    typeof release.published_at === 'string' && /^\d{4}-\d{2}-\d{2}/.test(release.published_at)
      ? release.published_at.slice(0, 10)
      : base.publishedAt;

  const assets = {} as Record<PlatformKey, ReleaseAsset>;
  let matchedCount = 0;

  for (const platform of PLATFORM_ORDER) {
    const baseAsset = base.assets[platform];
    const match = release.assets.find(
      (a) =>
        typeof a.name === 'string' &&
        PLATFORM_ASSET_PATTERNS[platform].test(a.name) &&
        isSafeHttpsUrl(a.browser_download_url)
    );

    if (match && typeof match.name === 'string' && isSafeHttpsUrl(match.browser_download_url)) {
      const shaMatch = release.assets.find(
        (a) =>
          typeof a.name === 'string' &&
          a.name === `${match.name}.sha256` &&
          isSafeHttpsUrl(a.browser_download_url)
      );
      const bytes = typeof match.size === 'number' && match.size > 0 ? match.size : 0;
      assets[platform] = {
        ...baseAsset,
        filename: match.name,
        bytes,
        sizeLabel: formatBytes(bytes),
        sha256: extractSha256Digest(match.digest),
        url: match.browser_download_url,
        shaUrl:
          shaMatch && isSafeHttpsUrl(shaMatch.browser_download_url)
            ? shaMatch.browser_download_url
            : `${match.browser_download_url}.sha256`,
        verifyCmd: buildVerifyCommand(platform, match.name),
        available: true,
      };
      matchedCount += 1;
    } else {
      assets[platform] = {
        ...baseAsset,
        filename: '',
        bytes: 0,
        sizeLabel: '',
        sha256: '',
        url: releaseUrl,
        shaUrl: releaseUrl,
        verifyCmd: '',
        available: false,
      };
    }
  }

  if (matchedCount === 0) return null;

  return {
    ...base,
    tag,
    publishedAt,
    releaseUrl,
    assets,
  };
}

export function isValidReleaseData(value: unknown): value is ReleaseData {
  if (!value || typeof value !== 'object') return false;
  const candidate = value as Partial<ReleaseData>;
  if (
    !parseReleaseSemver(candidate.tag) ||
    !isSafeHttpsUrl(candidate.releaseUrl) ||
    !isSafeHttpsUrl(candidate.releasesApiUrl) ||
    !candidate.assets ||
    typeof candidate.assets !== 'object'
  ) {
    return false;
  }
  return PLATFORM_ORDER.every((platform) => {
    const asset = candidate.assets?.[platform];
    return Boolean(
      asset &&
        typeof asset === 'object' &&
        typeof asset.filename === 'string' &&
        typeof asset.url === 'string' &&
        typeof asset.shaUrl === 'string' &&
        typeof asset.sha256 === 'string' &&
        typeof asset.verifyCmd === 'string' &&
        typeof asset.available === 'boolean'
    );
  });
}

export function isSameReleaseSnapshot(a: ReleaseData, b: ReleaseData): boolean {
  if (a.tag !== b.tag || a.releaseUrl !== b.releaseUrl || a.publishedAt !== b.publishedAt) {
    return false;
  }
  return PLATFORM_ORDER.every((platform) => {
    const x = a.assets[platform];
    const y = b.assets[platform];
    return (
      x.available === y.available &&
      x.filename === y.filename &&
      x.bytes === y.bytes &&
      x.sha256 === y.sha256 &&
      x.url === y.url &&
      x.shaUrl === y.shaUrl
    );
  });
}

interface CachedReleaseEntry {
  cachedAt: number;
  apiUrl: string;
  release: ReleaseData;
}

function readCachedRelease(apiUrl: string): ReleaseData | null {
  if (typeof window === 'undefined') return null;
  try {
    const raw = window.sessionStorage.getItem(RELEASE_CACHE_KEY);
    if (!raw) return null;
    const parsed = JSON.parse(raw) as Partial<CachedReleaseEntry>;
    if (
      parsed.apiUrl !== apiUrl ||
      typeof parsed.cachedAt !== 'number' ||
      Date.now() - parsed.cachedAt > RELEASE_CACHE_TTL_MS ||
      !isValidReleaseData(parsed.release)
    ) {
      return null;
    }
    return parsed.release;
  } catch {
    return null;
  }
}

function writeCachedRelease(apiUrl: string, release: ReleaseData): void {
  if (typeof window === 'undefined') return;
  try {
    const entry: CachedReleaseEntry = {
      cachedAt: Date.now(),
      apiUrl,
      release,
    };
    window.sessionStorage.setItem(RELEASE_CACHE_KEY, JSON.stringify(entry));
  } catch {
    /* ignore storage quota or privacy-mode failures */
  }
}

async function fetchReleaseUncached(base: ReleaseData, timeoutMs: number): Promise<ReleaseData> {
  if (typeof fetch !== 'function') return base;

  const controller = typeof AbortController === 'function' ? new AbortController() : null;
  const timer = controller ? setTimeout(() => controller.abort(), timeoutMs) : null;

  try {
    const response = await fetch(base.releasesApiUrl, {
      headers: { Accept: 'application/vnd.github+json' },
      signal: controller?.signal,
    });
    if (!response.ok) return base;

    const payload: unknown = await response.json();
    const latest = selectLatestAppRelease(payload);
    if (!latest) return base;

    const resolved = resolveReleaseFromGitHub(base, latest);
    if (!resolved) return base;

    writeCachedRelease(base.releasesApiUrl, resolved);
    return resolved;
  } catch {
    return base;
  } finally {
    if (timer !== null) clearTimeout(timer);
  }
}

/**
 * Fetches the latest stable RustQ release from GitHub.
 * - At build time (Node): memoized per API URL so one build performs at most one request.
 * - In the browser: cached in sessionStorage for 5 minutes to respect API rate limits.
 * Falls back cleanly to `base` if offline, rate-limited, or timed out.
 */
export function fetchLatestRelease(
  base: ReleaseData,
  options: { timeoutMs?: number; useCache?: boolean } = {}
): Promise<ReleaseData> {
  const timeoutMs = options.timeoutMs ?? DEFAULT_TIMEOUT_MS;
  const useCache = options.useCache ?? true;

  if (typeof window !== 'undefined') {
    if (useCache) {
      const cached = readCachedRelease(base.releasesApiUrl);
      if (cached) return Promise.resolve(cached);
    }
    return fetchReleaseUncached(base, timeoutMs);
  }

  const key = base.releasesApiUrl;
  const existing = buildTimeCache.get(key);
  if (existing) return existing;

  const pending = fetchReleaseUncached(base, timeoutMs);
  buildTimeCache.set(key, pending);
  return pending;
}
