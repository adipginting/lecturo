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
