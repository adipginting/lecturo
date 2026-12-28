// @vitest-environment node
import { createServer, type IncomingMessage, type Server, type ServerResponse } from 'node:http';
import type { AddressInfo } from 'node:net';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import type { ServerCredentials } from '../servers/types';
import { ZoteroSource, formatFromName, pageFromZoteroItems, parseZoteroItems } from './zotero';
import { RemoteNotConfiguredError, RemoteUpstreamError } from './types';

const zoteroItems = `[
  {
    "key": "PDFKEY1",
    "data": {
      "itemType": "attachment",
      "title": "Inference Engineering (PDF)",
      "filename": "inference.pdf",
      "contentType": "application/pdf",
      "creators": [{"firstName": "Ada", "lastName": "Lovelace"}]
    }
  },
  {
    "key": "EPUBKEY1",
    "data": {
      "itemType": "attachment",
      "title": "",
      "filename": "meditations.epub",
      "contentType": "application/epub+zip",
      "creators": []
    }
  },
  {
    "key": "NOTE1",
    "data": {"itemType": "note", "title": "A note", "filename": "", "creators": []}
  }
]`;

let api: Server;
let apiUrl = '';
let storage: Server;
let storageUrl = '';
const requests: {
  path: string;
  query: Record<string, string>;
  key: string | undefined;
  accept: string | undefined;
}[] = [];
const storageRequests: { path: string; key: string | undefined }[] = [];

function send(
  response: ServerResponse,
  status: number,
  body: string,
  headers: Record<string, string> = {},
) {
  response.writeHead(status, { 'content-type': 'text/plain', ...headers });
  response.end(body);
}

beforeAll(async () => {
  storage = createServer((request, response) => {
    storageRequests.push({
      path: request.url ?? '',
      key: request.headers['zotero-api-key'] as string | undefined,
    });
    if ((request.url ?? '').startsWith('/storage/PDFKEY1')) {
      send(response, 200, '%PDF-1.7\n%%EOF\n', { 'content-type': 'application/pdf' });
      return;
    }
    send(response, 404, 'not found');
  });
  await new Promise<void>((resolve) => storage.listen(0, '127.0.0.1', resolve));
  storageUrl = `http://127.0.0.1:${(storage.address() as AddressInfo).port}`;

  api = createServer((request: IncomingMessage, response: ServerResponse) => {
    const url = new URL(request.url ?? '/', 'http://localhost');
    requests.push({
      path: url.pathname,
      query: Object.fromEntries(url.searchParams.entries()),
      key: request.headers['zotero-api-key'] as string | undefined,
      accept: request.headers.accept,
    });
    if (url.pathname === '/users/123/items') {
      send(response, 200, zoteroItems, { 'content-type': 'application/json' });
      return;
    }
    if (url.pathname === '/users/123/items/PDFKEY1/file') {
      response.writeHead(302, { location: `${storageUrl}/storage/PDFKEY1?sig=abc` });
      response.end();
      return;
    }
    if (url.pathname === '/users/123/items/DIRECT/file') {
      send(response, 200, '%PDF-1.7 direct', { 'content-type': 'application/pdf' });
      return;
    }
    if (url.pathname === '/users/123/items/BROKEN/file') {
      send(response, 200, 'not a pdf');
      return;
    }
    if (url.pathname === '/users/123/items/FAIL/file') {
      send(response, 500, 'nope');
      return;
    }
    if (url.pathname === '/broken-library') {
      send(response, 200, 'not json', { 'content-type': 'application/json' });
      return;
    }
    send(response, 404, 'not found');
  });
  await new Promise<void>((resolve) => api.listen(0, '127.0.0.1', resolve));
  apiUrl = `http://127.0.0.1:${(api.address() as AddressInfo).port}`;
});

afterAll(async () => {
  await new Promise<void>((resolve) => api.close(() => resolve()));
  await new Promise<void>((resolve) => storage.close(() => resolve()));
});

function credentials(overrides: Partial<ServerCredentials> = {}): ServerCredentials {
  return {
    calibreUrl: '',
    calibreUser: '',
    calibrePassword: '',
    zoteroUserId: '123',
    zoteroApiKey: 'secret-key',
    ...overrides,
  };
}

describe('ZoteroSource', () => {
  it('browses attachments, filters other item types and combines creators', async () => {
    const source = new ZoteroSource(`${apiUrl}/`);
    const page = await source.browse(credentials(), 'ignored-path');
    expect(page.title).toBe('Zotero');
    expect(page.path).toBe('');
    expect(page.searchable).toBe(true);
    expect(page.items).toHaveLength(2);

    const pdf = page.items.find((item) => item.format === 'pdf');
    expect(pdf).toEqual({
      remoteId: 'PDFKEY1',
      title: 'Inference Engineering (PDF)',
      format: 'pdf',
      author: 'Ada Lovelace',
      url: `${apiUrl}/users/123/items/PDFKEY1/file`,
      isCatalog: false,
    });
    const epub = page.items.find((item) => item.format === 'epub');
    expect(epub).toEqual({
      remoteId: 'EPUBKEY1',
      title: 'meditations',
      format: 'epub',
      author: '',
      url: `${apiUrl}/users/123/items/EPUBKEY1/file`,
      isCatalog: false,
    });
    const last = requests.at(-1);
    expect(last?.path).toBe('/users/123/items');
    expect(last?.query).toEqual({ format: 'json', limit: '100' });
    expect(last?.key).toBe('secret-key');
    expect(last?.accept).toBe('application/json');
  });

  it('searches with the Zotero q parameter', async () => {
    const source = new ZoteroSource(apiUrl);
    await source.search(credentials(), 'a b&c');
    const last = requests.at(-1);
    expect(last?.path).toBe('/users/123/items');
    expect(last?.query).toEqual({ format: 'json', limit: '100', q: 'a b&c' });
  });

  it('follows a /file redirect to signed storage without the API key', async () => {
    const source = new ZoteroSource(apiUrl);
    const result = await source.fetch(credentials(), `${apiUrl}/users/123/items/PDFKEY1/file`);
    expect(new TextDecoder().decode(result.data)).toBe('%PDF-1.7\n%%EOF\n');
    expect(result.contentType).toBe('application/pdf');

    const apiRequest = requests.at(-1);
    expect(apiRequest?.key).toBe('secret-key');
    const storageRequest = storageRequests.at(-1);
    expect(storageRequest?.path).toBe('/storage/PDFKEY1?sig=abc');
    expect(storageRequest?.key).toBeUndefined();
  });

  it('sends the API key to the API host for a direct file response', async () => {
    const source = new ZoteroSource(apiUrl);
    const result = await source.fetch(credentials(), `${apiUrl}/users/123/items/DIRECT/file`);
    expect(new TextDecoder().decode(result.data)).toBe('%PDF-1.7 direct');
    expect(requests.at(-1)?.key).toBe('secret-key');
    expect(storageRequests.length).toBe(1);
  });

  it('reports unconfigured, upstream and parse failures', async () => {
    const source = new ZoteroSource(apiUrl);
    await expect(source.browse(credentials({ zoteroUserId: '' }), '')).rejects.toBeInstanceOf(
      RemoteNotConfiguredError,
    );
    await expect(source.search(credentials({ zoteroApiKey: '' }), 'x')).rejects.toBeInstanceOf(
      RemoteNotConfiguredError,
    );
    await expect(
      source.fetch(credentials(), `${apiUrl}/users/123/items/FAIL/file`),
    ).rejects.toBeInstanceOf(RemoteUpstreamError);
    await expect(
      source.fetch(credentials(), `${apiUrl}/users/123/items/BROKEN/file`),
    ).resolves.toMatchObject({ contentType: 'text/plain' });

    const broken = new ZoteroSource(apiUrl, {
      fetchImpl: async () =>
        new Response('not json', {
          status: 200,
          headers: { 'content-type': 'application/json' },
        }),
    });
    await expect(broken.browse(credentials(), '')).rejects.toBeInstanceOf(RemoteUpstreamError);
  });
});

describe('Zotero payload parsing', () => {
  it('parses items strictly and rejects wrong JSON types', () => {
    expect(parseZoteroItems(null)).toEqual([]);
    expect(parseZoteroItems([])).toEqual([]);
    expect(() => parseZoteroItems({})).toThrow();
    expect(() => parseZoteroItems(['string'])).toThrow();
    expect(() =>
      parseZoteroItems([{ key: 'K', data: { itemType: 'attachment', title: 5 } }]),
    ).toThrow();
    expect(() =>
      parseZoteroItems([{ key: 'K', data: { itemType: 'attachment', creators: 'Ada' } }]),
    ).toThrow();
  });

  it('recognises PDF/EPUB from filename extensions and content types', () => {
    expect(formatFromName('book.pdf', '')).toBe('pdf');
    expect(formatFromName('BOOK.PDF', '')).toBe('pdf');
    expect(formatFromName('book.epub', '')).toBe('epub');
    expect(formatFromName('book.txt', 'application/pdf')).toBe('pdf');
    expect(formatFromName('book', 'application/epub+zip')).toBe('epub');
    expect(formatFromName('book.txt', 'text/plain')).toBe('');
  });

  it('builds attachment rows with title fallback and creator names', () => {
    const items = parseZoteroItems([
      {
        key: 'K1',
        data: {
          itemType: 'attachment',
          title: '  ',
          filename: 'dir/My Book.pdf',
          contentType: '',
          creators: [{ name: '  ', firstName: 'Ada', lastName: 'Lovelace' }],
        },
      },
      {
        key: 'K2',
        data: {
          itemType: 'attachment',
          title: '',
          filename: 'notes.txt',
          contentType: 'application/pdf',
          creators: [{ name: 'Lecturo', firstName: '', lastName: '' }],
        },
      },
    ]);
    const page = pageFromZoteroItems(items, '123', 'https://api.zotero.org');
    expect(page.items).toEqual([
      {
        remoteId: 'K1',
        title: 'My Book',
        format: 'pdf',
        author: 'Ada Lovelace',
        url: 'https://api.zotero.org/users/123/items/K1/file',
        isCatalog: false,
      },
      {
        remoteId: 'K2',
        title: 'notes',
        format: 'pdf',
        author: 'Lecturo',
        url: 'https://api.zotero.org/users/123/items/K2/file',
        isCatalog: false,
      },
    ]);
  });
});
