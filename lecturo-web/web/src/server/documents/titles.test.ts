// @vitest-environment node
import { describe, expect, it } from 'vitest';
import {
  baseName,
  extensionOf,
  mediaTypeFilename,
  titleFromFilename,
  titleFromUrl,
} from './titles';

describe('titleFromFilename', () => {
  const cases: Array<[string, string]> = [
    ['Inference Engineering.pdf', 'Inference Engineering'],
    ['meditations.epub', 'meditations'],
    ['/books/dir/foo.tar.gz', 'foo.tar'],
    ['  spaced name.pdf ', 'spaced name'],
    ['noext', 'noext'],
    ['.hidden', ''],
    ['.', ''],
    ['', ''],
    ['dir/', 'dir'],
    ['/', '/'],
  ];
  for (const [name, expected] of cases) {
    it(`${JSON.stringify(name)} -> ${JSON.stringify(expected)}`, () => {
      expect(titleFromFilename(name)).toBe(expected);
    });
  }

  it('matches POSIX basename / extension', () => {
    expect(baseName('/a/b/c.txt')).toBe('c.txt');
    expect(baseName('//')).toBe('/');
    expect(baseName('dir//')).toBe('dir');
    expect(extensionOf('archive.tar.gz')).toBe('.gz');
    expect(extensionOf('/a.b/c')).toBe('');
    expect(extensionOf('.hidden')).toBe('.hidden');
  });
});

describe('mediaTypeFilename', () => {
  it('reads quoted and unquoted filename parameters', () => {
    expect(mediaTypeFilename('attachment; filename="Inference Engineering.pdf"')).toBe(
      'Inference Engineering.pdf',
    );
    expect(mediaTypeFilename('inline; filename=meditations.epub')).toBe('meditations.epub');
    expect(mediaTypeFilename('attachment; FILENAME="a\\"b.pdf"')).toBe('a"b.pdf');
  });

  it('decodes RFC 2231 filename*', () => {
    expect(mediaTypeFilename("attachment; filename*=UTF-8''%E2%9C%93.pdf")).toBe('✓.pdf');
  });

  it('returns null for headers it cannot parse', () => {
    expect(mediaTypeFilename('')).toBeNull();
    expect(mediaTypeFilename('attachment')).toBeNull();
    expect(mediaTypeFilename('attachment; filename')).toBeNull();
    expect(mediaTypeFilename('attachment; filename="unterminated')).toBeNull();
    expect(mediaTypeFilename('attachment; filename=a; filename=b')).toBeNull();
    expect(mediaTypeFilename('bad media type; filename=a.pdf')).toBeNull();
  });
});

describe('titleFromUrl', () => {
  it('prefers the Content-Disposition filename', () => {
    expect(
      titleFromUrl(
        new URL('https://example.test/download?id=1'),
        'attachment; filename="Inference Engineering.pdf"',
      ),
    ).toBe('Inference Engineering');
  });

  it('falls back to the URL path', () => {
    expect(titleFromUrl(new URL('https://example.test/books/meditations.epub'), '')).toBe(
      'meditations',
    );
    expect(
      titleFromUrl(
        new URL('https://example.test/books/meditations.epub'),
        'attachment; filename=""',
      ),
    ).toBe('meditations');
  });

  it('decodes percent-escaped path segments', () => {
    expect(titleFromUrl(new URL('https://example.test/books/My%20Book.pdf'), '')).toBe('My Book');
  });

  it('falls back to Untitled when there is no filename', () => {
    expect(titleFromUrl(new URL('https://example.test/'), '')).toBe('Untitled');
    expect(titleFromUrl(new URL('https://example.test'), '')).toBe('Untitled');
  });
});
