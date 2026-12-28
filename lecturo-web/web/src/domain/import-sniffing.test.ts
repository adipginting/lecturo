import { describe, expect, it } from 'vitest';
import { hexToBytes, loadFixture, readFixtureFile } from '../test/fixtures';
import {
  detectImportFormat,
  isEpub,
  isPdf,
  isWebPage,
  isZip,
  sniffHeader,
} from './import-sniffing';

interface HeaderCase {
  name: string;
  bytesHex: string;
  sniff: 'pdf' | 'zip' | null;
  webPage: boolean;
}

interface FileCase {
  name?: string;
  path: string;
  format: 'pdf' | 'epub' | null;
}

interface SniffingFixture {
  schemaVersion: number;
  rules: Record<string, string>;
  headerCases: HeaderCase[];
  fileCases: FileCase[];
}

const fixture = loadFixture<SniffingFixture>('import-sniffing.json');

describe('import sniffing', () => {
  it('implements schema version 1 of the fixture', () => {
    expect(fixture.schemaVersion).toBe(1);
  });

  for (const testCase of fixture.headerCases) {
    it(`header probe: ${testCase.name}`, () => {
      const bytes = hexToBytes(testCase.bytesHex);
      const header = sniffHeader(bytes);
      expect(header.format).toBe(testCase.sniff);
      expect(header.webPage).toBe(testCase.webPage);
      expect(isPdf(bytes)).toBe(testCase.sniff === 'pdf');
      expect(isZip(bytes)).toBe(testCase.sniff === 'zip');
      expect(isWebPage(bytes)).toBe(testCase.webPage);
    });
  }

  for (const testCase of fixture.fileCases) {
    it(`complete file: ${testCase.path} → ${testCase.format ?? 'not a book'}`, async () => {
      const bytes = readFixtureFile(testCase.path);
      expect(await detectImportFormat(bytes)).toBe(testCase.format);
    });
  }

  it('cannot confirm EPUB from a header alone', async () => {
    const epub = readFixtureFile('files/minimal.epub');
    expect(sniffHeader(epub).format).toBe('zip');
    expect(await isEpub(epub)).toBe(true);
    expect(await isEpub(readFixtureFile('files/container-only.epub'))).toBe(true);
    expect(await isEpub(readFixtureFile('files/not-epub.zip'))).toBe(false);
  });

  it('trims a UTF-8 BOM and whitespace before detecting a web page', () => {
    const encoder = new TextEncoder();
    const withBom = new Uint8Array([
      0xef,
      0xbb,
      0xbf,
      ...encoder.encode(' \n <!DOCTYPE html><html></html>'),
    ]);
    expect(isWebPage(withBom)).toBe(true);
    expect(isWebPage(encoder.encode('<?xml version="1.0"?><feed></feed>'))).toBe(false);
  });
});
