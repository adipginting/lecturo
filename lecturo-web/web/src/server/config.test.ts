// @vitest-environment node
import { describe, expect, it } from 'vitest';
import {
  blobEnabled,
  ConfigError,
  DEFAULT_ADDR,
  DEFAULT_BLOB_BUCKET,
  DEFAULT_BLOB_REGION,
  loadConfig,
  parseListenAddress,
} from './config';

const KEY_HEX = '000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f';

describe('loadConfig', () => {
  it('uses the documented defaults when nothing is set', () => {
    const config = loadConfig({});
    expect(config.databaseUrl).toBeNull();
    expect(config.addr).toEqual({ host: '', port: 8787, raw: ':8787' });
    expect(config.addr.raw).toBe(DEFAULT_ADDR);
    expect(config.blob).toEqual({
      endpoint: '',
      accessKey: '',
      secretKey: '',
      bucket: DEFAULT_BLOB_BUCKET,
      region: DEFAULT_BLOB_REGION,
      useSsl: false,
      virtualHost: false,
    });
    expect(blobEnabled(config.blob)).toBe(false);
    expect(config.encryptionKey).toBeNull();
    expect(config.cookieSecure).toBe(true);
    expect(config.relayUrl).toBe('');
    expect(config.zoteroBaseUrl).toBe('https://api.zotero.org');
  });

  it('reads DATABASE_URL and LECTURO_ADDR', () => {
    const config = loadConfig({
      DATABASE_URL: 'postgres://postgres:postgres@localhost:55441/lecturo?sslmode=disable',
      LECTURO_ADDR: '127.0.0.1:9000',
    });
    expect(config.databaseUrl).toBe(
      'postgres://postgres:postgres@localhost:55441/lecturo?sslmode=disable',
    );
    expect(config.addr).toEqual({ host: '127.0.0.1', port: 9000, raw: '127.0.0.1:9000' });
  });

  it('treats an empty DATABASE_URL as absent', () => {
    expect(loadConfig({ DATABASE_URL: '' }).databaseUrl).toBeNull();
  });

  it('reads BLOB_* settings; only literal "true" enables SSL/virtual-host', () => {
    const config = loadConfig({
      BLOB_ENDPOINT: 'acct.r2.cloudflarestorage.com',
      BLOB_ACCESS_KEY: 'access',
      BLOB_SECRET_KEY: 'secret',
      BLOB_BUCKET: 'custom',
      BLOB_REGION: 'us-east-1',
      BLOB_USE_SSL: 'true',
      BLOB_VIRTUAL_HOST: 'true',
    });
    expect(config.blob).toEqual({
      endpoint: 'acct.r2.cloudflarestorage.com',
      accessKey: 'access',
      secretKey: 'secret',
      bucket: 'custom',
      region: 'us-east-1',
      useSsl: true,
      virtualHost: true,
    });
    expect(blobEnabled(config.blob)).toBe(true);

    const odd = loadConfig({
      BLOB_ENDPOINT: 'localhost:8333',
      BLOB_USE_SSL: '1',
      BLOB_VIRTUAL_HOST: 'TRUE',
    });
    expect(odd.blob.useSsl).toBe(false);
    expect(odd.blob.virtualHost).toBe(false);
    expect(odd.blob.bucket).toBe('lecturo');
    expect(odd.blob.region).toBe('auto');
  });

  it('parses LECTURO_ENCRYPTION_KEY as base64 or hex and fails fast otherwise', () => {
    const fromHex = loadConfig({ LECTURO_ENCRYPTION_KEY: KEY_HEX });
    expect(fromHex.encryptionKey?.toString('hex')).toBe(KEY_HEX);

    const fromBase64 = loadConfig({
      LECTURO_ENCRYPTION_KEY: Buffer.from(KEY_HEX, 'hex').toString('base64'),
    });
    expect(fromBase64.encryptionKey?.toString('hex')).toBe(KEY_HEX);

    expect(() => loadConfig({ LECTURO_ENCRYPTION_KEY: 'too-short' })).toThrow(ConfigError);
    expect(() => loadConfig({ LECTURO_ENCRYPTION_KEY: 'too-short' })).toThrow(
      /^encryption key: secretbox: key must be 32 bytes/,
    );
    // The raw value is checked before ParseKey, so whitespace-only is an error too.
    expect(() => loadConfig({ LECTURO_ENCRYPTION_KEY: '   ' })).toThrow(ConfigError);
    expect(loadConfig({ LECTURO_ENCRYPTION_KEY: '' }).encryptionKey).toBeNull();
  });

  it('keeps cookies Secure unless LECTURO_COOKIE_SECURE is exactly "false"', () => {
    expect(loadConfig({ LECTURO_COOKIE_SECURE: 'false' }).cookieSecure).toBe(false);
    expect(loadConfig({ LECTURO_COOKIE_SECURE: 'true' }).cookieSecure).toBe(true);
    expect(loadConfig({ LECTURO_COOKIE_SECURE: 'FALSE' }).cookieSecure).toBe(true);
    expect(loadConfig({ LECTURO_COOKIE_SECURE: '0' }).cookieSecure).toBe(true);
    expect(loadConfig({}).cookieSecure).toBe(true);
  });

  it('normalizes relay and Zotero base URLs', () => {
    const config = loadConfig({
      LECTURO_RELAY_URL: 'https://relay.example.com///',
      LECTURO_ZOTERO_BASE_URL: 'http://zotero.local:8080/',
    });
    expect(config.relayUrl).toBe('https://relay.example.com');
    expect(config.zoteroBaseUrl).toBe('http://zotero.local:8080');
  });

  it('fails fast with a clear error for an invalid LECTURO_ADDR', () => {
    expect(() => loadConfig({ LECTURO_ADDR: 'not-an-addr' })).toThrow(ConfigError);
    expect(() => loadConfig({ LECTURO_ADDR: 'not-an-addr' })).toThrow(
      /^LECTURO_ADDR: invalid listen address/,
    );
  });
});

describe('parseListenAddress', () => {
  it.each([
    [':8787', { host: '', port: 8787, raw: ':8787' }],
    ['localhost:8787', { host: 'localhost', port: 8787, raw: 'localhost:8787' }],
    ['0.0.0.0:80', { host: '0.0.0.0', port: 80, raw: '0.0.0.0:80' }],
    ['127.0.0.1:55441', { host: '127.0.0.1', port: 55441, raw: '127.0.0.1:55441' }],
    [':0', { host: '', port: 0, raw: ':0' }],
    ['[::1]:8080', { host: '::1', port: 8080, raw: '[::1]:8080' }],
    ['[::]:8787', { host: '::', port: 8787, raw: '[::]:8787' }],
  ])('parses %s', (raw, expected) => {
    expect(parseListenAddress(raw)).toEqual(expected);
  });

  it.each([
    '',
    '8787',
    'localhost',
    ':',
    ':abc',
    ':-1',
    ':65536',
    'localhost:',
    '::1:8787',
    '[::1]',
    '[::1]8787',
    '[]:8787',
    'host: 8787',
    'host:8787:extra',
  ])('rejects %j', (raw) => {
    expect(() => parseListenAddress(raw)).toThrow(ConfigError);
  });
});
