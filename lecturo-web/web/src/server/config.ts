import { parseKey } from './secretbox';

/** S3-compatible blob storage settings from the BLOB_* environment. */
export interface BlobConfig {
  readonly endpoint: string;
  readonly accessKey: string;
  readonly secretKey: string;
  readonly bucket: string;
  readonly region: string;
  readonly useSsl: boolean;
  readonly virtualHost: boolean;
}

/** A parsed LECTURO_ADDR value. An empty host means every interface (`:8787`). */
export interface ListenAddress {
  readonly host: string;
  readonly port: number;
  readonly raw: string;
}

export interface Config {
  readonly databaseUrl: string | null;
  readonly addr: ListenAddress;
  readonly blob: BlobConfig;
  readonly encryptionKey: Buffer | null;
  readonly cookieSecure: boolean;
  readonly relayUrl: string;
  readonly zoteroBaseUrl: string;
}

export class ConfigError extends Error {
  constructor(message: string) {
    super(message);
    this.name = 'ConfigError';
  }
}

export const DEFAULT_ADDR = ':8787';
export const DEFAULT_BLOB_BUCKET = 'lecturo';
export const DEFAULT_BLOB_REGION = 'auto';
export const DEFAULT_ZOTERO_BASE_URL = 'https://api.zotero.org';

function envOr(value: string | undefined, fallback: string): string {
  return value === undefined || value === '' ? fallback : value;
}

function trimTrailingSlashes(value: string): string {
  return value.replace(/\/+$/, '');
}

/**
 * Parses `:port` or `host:port` (IPv6 hosts must be bracketed, e.g. `[::1]:8787`)
 * into the shape Node's `server.listen(port, host)` expects. The supported
 * forms are `:port`, `host:port` and bracketed IPv6 `[host]:port`.
 */
export function parseListenAddress(raw: string): ListenAddress {
  const invalid = (): never => {
    throw new ConfigError(`LECTURO_ADDR: invalid listen address ${JSON.stringify(raw)}`);
  };
  if (raw === '') invalid();

  let host: string;
  let portText: string;
  if (raw.startsWith('[')) {
    const close = raw.indexOf(']');
    if (close < 0 || raw[close + 1] !== ':') invalid();
    host = raw.slice(1, close);
    portText = raw.slice(close + 2);
    if (host === '') invalid();
  } else {
    const colon = raw.lastIndexOf(':');
    if (colon < 0) invalid();
    host = raw.slice(0, colon);
    portText = raw.slice(colon + 1);
    // An unbracketed host with a colon is ambiguous (an IPv6 literal).
    if (host.includes(':')) invalid();
  }

  if (!/^\d+$/.test(portText)) invalid();
  const port = Number(portText);
  if (!Number.isInteger(port) || port < 0 || port > 65535) invalid();
  return { host, port, raw };
}

/** Reads the server environment contract. Throws ConfigError on a bad value. */
export function loadConfig(env: Record<string, string | undefined> = process.env): Config {
  const databaseUrl = envOr(env.DATABASE_URL, '');

  let addr: ListenAddress;
  try {
    addr = parseListenAddress(envOr(env.LECTURO_ADDR, DEFAULT_ADDR));
  } catch (error) {
    if (error instanceof ConfigError) throw error;
    throw new ConfigError(`LECTURO_ADDR: ${(error as Error).message}`);
  }

  const blob: BlobConfig = {
    endpoint: envOr(env.BLOB_ENDPOINT, ''),
    accessKey: envOr(env.BLOB_ACCESS_KEY, ''),
    secretKey: envOr(env.BLOB_SECRET_KEY, ''),
    bucket: envOr(env.BLOB_BUCKET, DEFAULT_BLOB_BUCKET),
    region: envOr(env.BLOB_REGION, DEFAULT_BLOB_REGION),
    useSsl: env.BLOB_USE_SSL === 'true',
    virtualHost: env.BLOB_VIRTUAL_HOST === 'true',
  };

  let encryptionKey: Buffer | null = null;
  const rawKey = env.LECTURO_ENCRYPTION_KEY;
  if (rawKey !== undefined && rawKey !== '') {
    try {
      encryptionKey = parseKey(rawKey);
    } catch (error) {
      throw new ConfigError(`encryption key: ${(error as Error).message}`);
    }
  }

  return {
    databaseUrl: databaseUrl === '' ? null : databaseUrl,
    addr,
    blob,
    encryptionKey,
    // Only the literal "false" disables Secure cookies.
    cookieSecure: env.LECTURO_COOKIE_SECURE !== 'false',
    relayUrl: trimTrailingSlashes(envOr(env.LECTURO_RELAY_URL, '')),
    zoteroBaseUrl: trimTrailingSlashes(envOr(env.LECTURO_ZOTERO_BASE_URL, DEFAULT_ZOTERO_BASE_URL)),
  };
}

/** Reports whether blob storage is configured (BLOB_ENDPOINT is set). */
export function blobEnabled(blob: BlobConfig): boolean {
  return blob.endpoint !== '';
}
