import { existsSync, readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';

/**
 * Loads the shared canonical fixtures from `spec/fixtures` at the repository
 * root. The directory is found by walking up from the working directory, as
 * the other clients' fixture runners do.
 */
function findFixturesDirectory(): string {
  let directory = resolve(process.cwd());
  for (;;) {
    const candidate = resolve(directory, 'spec/fixtures');
    if (existsSync(candidate)) return candidate;
    const parent = dirname(directory);
    if (parent === directory) {
      throw new Error(`Could not locate spec/fixtures above ${process.cwd()}`);
    }
    directory = parent;
  }
}

const FIXTURES_DIR = findFixturesDirectory();

export function loadFixture<T>(name: string): T {
  return JSON.parse(readFileSync(resolve(FIXTURES_DIR, name), 'utf8')) as T;
}

export function readFixtureFile(relativePath: string): Uint8Array {
  return new Uint8Array(readFileSync(resolve(FIXTURES_DIR, relativePath)));
}

export function hexToBytes(hex: string): Uint8Array {
  if (hex.length % 2 !== 0) throw new Error(`Odd-length hex string: ${hex}`);
  const bytes = new Uint8Array(hex.length / 2);
  for (let i = 0; i < bytes.length; i += 1) {
    bytes[i] = Number.parseInt(hex.slice(i * 2, i * 2 + 2), 16);
  }
  return bytes;
}
