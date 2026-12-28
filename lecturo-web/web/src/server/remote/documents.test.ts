// @vitest-environment node
import { describe, expect, it, vi } from 'vitest';
import { isUuidV7 } from '../../domain/uuidv7';
import { readFixtureFile } from '../../test/fixtures';
import { MemoryBlobStore } from '../blob';
import { ServerSettingsService } from '../servers/service';
import type { ServerCredentials } from '../servers/types';
import { PgRemoteDocumentStore, type Queryable, type RemoteDocument } from './documents';
import { RemoteCatalogService } from './service';
import {
  NotABookError,
  RemoteNotConfiguredError,
  UnknownSourceError,
  type RemotePage,
  type RemoteSource,
} from './types';

const fixedDate = new Date('2026-03-04T05:06:07.890Z');

class FakeDocumentDb implements Queryable {
  inserts: { text: string; values: unknown[] }[] = [];
  downloadedRows: Record<string, unknown>[] = [];
  downloadedQueries: { text: string; values: unknown[] }[] = [];
  failInsert: Error | null = null;

  async query(text: string, values: unknown[] = []): Promise<{ rows: Record<string, unknown>[] }> {
    if (text.includes('insert into documents')) {
      this.inserts.push({ text, values });
      if (this.failInsert) throw this.failInsert;
      const [id, userId, title, format, byteSize, blobKey, source, remoteId] = values;
      return {
        rows: [
          {
            id,
            title,
            format,
            locator: null,
            byte_size: String(byteSize),
            source,
            remote_id: remoteId,
            created_at: fixedDate,
            updated_at: fixedDate,
          },
        ],
      };
    }
    if (text.includes('select id::text, remote_id from documents')) {
      this.downloadedQueries.push({ text, values });
      return { rows: this.downloadedRows };
    }
    return { rows: [] };
  }
}

const pdfBytes = new TextEncoder().encode('%PDF-1.7\n%%EOF\n');

describe('PgRemoteDocumentStore', () => {
  it('sniffs a PDF, stores the bytes under the document key convention and inserts provenance', async () => {
    const db = new FakeDocumentDb();
    const blob = new MemoryBlobStore();
    const store = new PgRemoteDocumentStore(db, blob);

    const doc = await store.create({
      userId: 'u1',
      title: 'Inference Engineering',
      data: pdfBytes,
      source: 'calibre',
      remoteId: 'book:1#pdf',
    });

    expect(isUuidV7(doc.id)).toBe(true);
    expect(doc).toEqual({
      id: doc.id,
      title: 'Inference Engineering',
      format: 'pdf',
      locator: null,
      byteSize: pdfBytes.byteLength,
      source: 'calibre',
      remoteId: 'book:1#pdf',
      createdAt: fixedDate.toISOString(),
      updatedAt: fixedDate.toISOString(),
    });

    const key = `documents/u1/${doc.id}.pdf`;
    expect(blob.keys()).toEqual([key]);
    const stored = await blob.get(key);
    expect(Array.from(stored.body as Uint8Array)).toEqual(Array.from(pdfBytes));
    expect(stored.contentType).toBe('application/pdf');

    expect(db.inserts).toHaveLength(1);
    expect(db.inserts[0]?.values).toEqual([
      doc.id,
      'u1',
      'Inference Engineering',
      'pdf',
      pdfBytes.byteLength,
      key,
      'calibre',
      'book:1#pdf',
    ]);
    expect(db.inserts[0]?.text).toContain(
      'insert into documents (id, user_id, title, format, byte_size, blob_key, source, remote_id)',
    );
  });

  it('stores an EPUB with the epub extension and content type', async () => {
    const db = new FakeDocumentDb();
    const blob = new MemoryBlobStore();
    const store = new PgRemoteDocumentStore(db, blob);
    const epubBytes = readFixtureFile('files/minimal.epub');

    const doc = await store.create({
      userId: 'u1',
      title: 'Minimal',
      data: epubBytes,
      source: 'zotero',
      remoteId: 'EPUBKEY1',
    });
    expect(doc.format).toBe('epub');
    const key = `documents/u1/${doc.id}.epub`;
    expect(blob.keys()).toEqual([key]);
    expect(blob.has(key)).toBe(true);
    const stored = await blob.get(key);
    expect(stored.contentType).toBe('application/epub+zip');
    expect(db.inserts[0]?.values[3]).toBe('epub');
    expect(db.inserts[0]?.values[6]).toBe('zotero');
  });

  it('refuses a non-book payload without touching the blob store or database', async () => {
    const db = new FakeDocumentDb();
    const blob = new MemoryBlobStore();
    const store = new PgRemoteDocumentStore(db, blob);
    await expect(
      store.create({
        userId: 'u1',
        title: 'A web page',
        data: new TextEncoder().encode('<!doctype html><html></html>'),
        source: 'calibre',
        remoteId: 'x',
      }),
    ).rejects.toBeInstanceOf(NotABookError);
    expect(blob.keys()).toEqual([]);
    expect(db.inserts).toEqual([]);
  });

  it('removes the blob when the provenance insert fails', async () => {
    const db = new FakeDocumentDb();
    db.failInsert = new Error('duplicate key');
    const blob = new MemoryBlobStore();
    const store = new PgRemoteDocumentStore(db, blob);
    await expect(
      store.create({
        userId: 'u1',
        title: 'Book',
        data: pdfBytes,
        source: 'calibre',
        remoteId: 'x',
      }),
    ).rejects.toThrow('library: insert: duplicate key');
    expect(blob.keys()).toEqual([]);
  });

  it('fails when blob storage is not configured', async () => {
    const store = new PgRemoteDocumentStore(new FakeDocumentDb(), null);
    await expect(
      store.create({
        userId: 'u1',
        title: 'Book',
        data: pdfBytes,
        source: 'calibre',
        remoteId: 'x',
      }),
    ).rejects.toThrow(/blob storage/);
  });

  it('looks up downloaded remote ids scoped to the user and source', async () => {
    const db = new FakeDocumentDb();
    db.downloadedRows = [
      { id: 'doc-1', remote_id: 'book:1#pdf' },
      { id: 'doc-2', remote_id: 'book:1#epub' },
    ];
    const store = new PgRemoteDocumentStore(db, new MemoryBlobStore());
    const found = await store.downloadedIds('u1', 'calibre', ['book:1#pdf', 'book:1#epub']);
    expect(found).toEqual(
      new Map([
        ['book:1#pdf', 'doc-1'],
        ['book:1#epub', 'doc-2'],
      ]),
    );
    expect(db.downloadedQueries[0]?.values).toEqual([
      'u1',
      'calibre',
      ['book:1#pdf', 'book:1#epub'],
    ]);
    expect(db.downloadedQueries[0]?.text).toContain(
      'where user_id = $1 and source = $2 and remote_id = any($3)',
    );

    db.downloadedQueries = [];
    await expect(store.downloadedIds('u1', 'calibre', [])).resolves.toEqual(new Map());
    expect(db.downloadedQueries).toEqual([]);
  });
});

function page(overrides: Partial<RemotePage> = {}): RemotePage {
  return {
    title: 'Calibre Library',
    path: '',
    searchable: true,
    items: [
      {
        remoteId: 'book:1#pdf',
        title: 'Book',
        format: 'pdf',
        author: 'Ada',
        url: 'http://calibre/get/pdf/1',
        isCatalog: false,
      },
    ],
    ...overrides,
  };
}

function fakeSource(load: RemotePage = page()): RemoteSource {
  return {
    browse: vi.fn(async () => load),
    search: vi.fn(async () => load),
    fetch: vi.fn(async () => ({ data: pdfBytes, contentType: 'application/pdf' })),
  };
}

function fakeDocuments(result: RemoteDocument = documentFixture()) {
  return {
    create: vi.fn(async () => result),
    downloadedIds: vi.fn(async () => new Map<string, string>()),
  };
}

function documentFixture(overrides: Partial<RemoteDocument> = {}): RemoteDocument {
  return {
    id: 'doc-1',
    title: 'Book',
    format: 'pdf',
    locator: null,
    byteSize: pdfBytes.byteLength,
    source: 'calibre',
    remoteId: 'book:1#pdf',
    createdAt: fixedDate.toISOString(),
    updatedAt: fixedDate.toISOString(),
    ...overrides,
  };
}

function credentialsFixture(): ServerCredentials {
  return {
    calibreUrl: 'http://calibre',
    calibreUser: 'reader',
    calibrePassword: 'secret',
    zoteroUserId: '',
    zoteroApiKey: '',
  };
}

type FakeServersService = ServerSettingsService & {
  credentials: ReturnType<typeof vi.fn>;
};

function serversFixture(credentials: ServerCredentials = credentialsFixture()): FakeServersService {
  return {
    get: vi.fn(),
    save: vi.fn(),
    credentials: vi.fn(async () => credentials),
  } as unknown as FakeServersService;
}

describe('RemoteCatalogService', () => {
  it('browses with decrypted credentials and annotates downloaded items', async () => {
    const source = fakeSource();
    const documents = fakeDocuments();
    documents.downloadedIds.mockResolvedValue(new Map([['book:1#pdf', 'doc-1']]));
    const servers = serversFixture();
    const service = new RemoteCatalogService({ calibre: source }, servers, documents);

    const result = await service.browse('u1', 'CALIBRE', '/opds');
    expect(source.browse).toHaveBeenCalledWith(credentialsFixture(), '/opds');
    expect(servers.credentials).toHaveBeenCalledWith('u1');
    expect(documents.downloadedIds).toHaveBeenCalledWith('u1', 'calibre', ['book:1#pdf']);
    expect(result.page).toEqual(page());
    expect(result.downloaded.get('book:1#pdf')).toBe('doc-1');
  });

  it('searches through the source', async () => {
    const source = fakeSource();
    const service = new RemoteCatalogService(
      { calibre: source },
      serversFixture(),
      fakeDocuments(),
    );
    await service.search('u1', 'calibre', 'meditations');
    expect(source.search).toHaveBeenCalledWith(credentialsFixture(), 'meditations');
  });

  it('rejects unknown sources before loading credentials', async () => {
    const servers = serversFixture();
    const service = new RemoteCatalogService({}, servers, fakeDocuments());
    await expect(service.browse('u1', 'dropbox', '')).rejects.toBeInstanceOf(UnknownSourceError);
    await expect(service.search('u1', 'calibre', 'x')).rejects.toBeInstanceOf(UnknownSourceError);
    expect(servers.credentials).not.toHaveBeenCalled();
  });

  it('propagates not-configured and source failures', async () => {
    const source = fakeSource();
    source.browse = vi.fn(async () => {
      throw new RemoteNotConfiguredError();
    });
    const service = new RemoteCatalogService(
      { calibre: source },
      serversFixture(),
      fakeDocuments(),
    );
    await expect(service.browse('u1', 'calibre', '')).rejects.toBeInstanceOf(
      RemoteNotConfiguredError,
    );
  });

  it('ignores provenance lookup failures', async () => {
    const documents = fakeDocuments();
    documents.downloadedIds.mockRejectedValue(new Error('db down'));
    const service = new RemoteCatalogService(
      { calibre: fakeSource() },
      serversFixture(),
      documents,
    );
    const result = await service.browse('u1', 'calibre', '');
    expect(result.page.items).toHaveLength(1);
    expect(result.downloaded.size).toBe(0);
  });

  it('downloads through the source and stores with provenance', async () => {
    const source = fakeSource();
    const documents = fakeDocuments();
    const service = new RemoteCatalogService({ calibre: source }, serversFixture(), documents);
    const doc = await service.download(
      'u1',
      'Calibre',
      'book:1#pdf',
      'http://calibre/get/pdf/1',
      '  A Title  ',
    );
    expect(source.fetch).toHaveBeenCalledWith(credentialsFixture(), 'http://calibre/get/pdf/1');
    expect(documents.create).toHaveBeenCalledWith({
      userId: 'u1',
      title: '  A Title  ',
      data: pdfBytes,
      source: 'calibre',
      remoteId: 'book:1#pdf',
    });
    expect(doc.id).toBe('doc-1');

    await service.download('u1', 'calibre', 'x', 'http://calibre/x', '   ');
    expect(documents.create).toHaveBeenLastCalledWith(
      expect.objectContaining({ title: 'Untitled', source: 'calibre' }),
    );
  });

  it('refuses downloading from an unknown source before fetching', async () => {
    const source = fakeSource();
    const servers = serversFixture();
    const service = new RemoteCatalogService({ calibre: source }, servers, fakeDocuments());
    await expect(
      service.download('u1', 'dropbox', 'id', 'http://x', 'Title'),
    ).rejects.toBeInstanceOf(UnknownSourceError);
    expect(servers.credentials).not.toHaveBeenCalled();
    expect(source.fetch).not.toHaveBeenCalled();
  });
});
