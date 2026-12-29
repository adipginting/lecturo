/** Safe `localStorage` access: private mode and server rendering never throw. */
export function readStorage(key: string): string | null {
  try {
    if (typeof localStorage === 'undefined') return null;
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

export function writeStorage(key: string, value: string): void {
  try {
    if (typeof localStorage === 'undefined') return;
    localStorage.setItem(key, value);
  } catch {
    /* private mode */
  }
}

export function isMathEnabled(): boolean {
  return readStorage('lecturo.math') !== 'false';
}

export function setMathEnabled(enabled: boolean): void {
  writeStorage('lecturo.math', String(enabled));
}

export function readMarketplaceUrl(): string {
  return readStorage('lecturo.marketplace') ?? '';
}

export function writeMarketplaceUrl(url: string): void {
  writeStorage('lecturo.marketplace', url);
}

/** `null` means the user has not chosen yet, so the OS preference applies. */
export type GlassPreference = 'full' | 'reduced';

export function readGlassPreference(): GlassPreference | null {
  const stored = readStorage('lecturo.glass');
  return stored === 'full' || stored === 'reduced' ? stored : null;
}

export function writeGlassPreference(preference: GlassPreference): void {
  writeStorage('lecturo.glass', preference);
}
