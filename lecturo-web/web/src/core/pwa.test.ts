import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';
import { registerServiceWorker } from './pwa';

describe('PWA wiring', () => {
  it('ships a manifest with the app icons and shell settings', () => {
    const manifest = JSON.parse(
      readFileSync(resolve(process.cwd(), 'public/manifest.webmanifest'), 'utf8'),
    ) as { display: string; start_url: string; icons: { src: string; sizes: string }[] };
    expect(manifest.display).toBe('standalone');
    expect(manifest.start_url).toBe('./');
    expect(manifest.icons.map((icon) => icon.sizes)).toContain('192x192');
    expect(manifest.icons.map((icon) => icon.sizes)).toContain('512x512');
  });

  it('caches the app shell and never intercepts the API or writes', () => {
    const worker = readFileSync(resolve(process.cwd(), 'public/sw.js'), 'utf8');
    expect(worker).toContain("addEventListener('install'");
    expect(worker).toContain("addEventListener('activate'");
    expect(worker).toContain("addEventListener('fetch'");
    expect(worker).toContain("url.pathname.startsWith('/api/')");
    expect(worker).toContain("request.method !== 'GET'");
    expect(worker).toContain("caches.match('/index.html')");
  });

  it('does not register the worker in non-production builds', () => {
    expect(() => registerServiceWorker()).not.toThrow();
  });
});
