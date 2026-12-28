import type { BlobStore } from '../blob';
import type { Secretbox } from '../secretbox';
import { createServerSettingsService, type ServerSettingsService } from '../servers/service';
import { CalibreSource } from './calibre';
import {
  PgRemoteDocumentStore,
  type Queryable,
  type RemoteDocument,
  type RemoteDocumentStore,
} from './documents';
import {
  RemoteNotConfiguredError,
  UnknownSourceError,
  type RemotePage,
  type RemoteSource,
} from './types';
import { ZoteroSource } from './zotero';

export interface RemotePageResult {
  readonly page: RemotePage;
  readonly downloaded: ReadonlyMap<string, string>;
}

export interface RemoteCatalogSources {
  readonly calibre?: RemoteSource | null;
  readonly zotero?: RemoteSource | null;
}

/**
 * Remote-library use cases: resolve a source, load decrypted credentials,
 * delegate, and annotate a page with which items are already downloaded for
 * this user.
 */
export class RemoteCatalogService {
  constructor(
    private readonly sources: RemoteCatalogSources,
    private readonly servers: ServerSettingsService,
    private readonly documents: RemoteDocumentStore,
  ) {}

  /** Returns the source for a name (`calibre` / `zotero`, case-insensitive). */
  forSource(name: string): RemoteSource | null {
    switch (name.toLowerCase()) {
      case 'calibre':
        return this.sources.calibre ?? null;
      case 'zotero':
        return this.sources.zotero ?? null;
      default:
        return null;
    }
  }

  /** Lists a source's catalog at the given path. */
  browse(userId: string, source: string, path: string): Promise<RemotePageResult> {
    return this.page(userId, source, (src, credentials) => src.browse(credentials, path));
  }

  /** Asks a source's own search. */
  search(userId: string, source: string, query: string): Promise<RemotePageResult> {
    return this.page(userId, source, (src, credentials) => src.search(credentials, query));
  }

  /** Fetches an item and stores it in the local library, with provenance. */
  async download(
    userId: string,
    source: string,
    remoteId: string,
    url: string,
    title: string,
  ): Promise<RemoteDocument> {
    const src = this.forSource(source);
    if (!src) throw new UnknownSourceError();
    const credentials = await this.servers.credentials(userId);
    const { data } = await src.fetch(credentials, url);
    const titleValue = title.trim() === '' ? 'Untitled' : title;
    return this.documents.create({
      userId,
      title: titleValue,
      data,
      source: source.toLowerCase(),
      remoteId,
    });
  }

  private async page(
    userId: string,
    source: string,
    load: (
      src: RemoteSource,
      credentials: Awaited<ReturnType<ServerSettingsService['credentials']>>,
    ) => Promise<RemotePage>,
  ): Promise<RemotePageResult> {
    const src = this.forSource(source);
    if (!src) throw new UnknownSourceError();
    const credentials = await this.servers.credentials(userId);
    const page = await load(src, credentials);

    let downloaded: Map<string, string> = new Map();
    if (page.items.length > 0) {
      try {
        downloaded = await this.documents.downloadedIds(
          userId,
          source.toLowerCase(),
          page.items.map((item) => item.remoteId),
        );
      } catch {
        // Provenance is an annotation; a lookup failure leaves every item unmarked.
      }
    }
    return { page, downloaded };
  }
}

export { RemoteNotConfiguredError };

export interface RemoteCatalogOptions {
  readonly pool: Queryable;
  readonly blob: BlobStore | null;
  readonly zoteroBaseUrl: string;
  readonly secretbox: Secretbox | null;
  readonly calibre?: RemoteSource;
  readonly zotero?: RemoteSource;
  readonly documents?: RemoteDocumentStore;
  readonly servers?: ServerSettingsService;
}

/** Builds the wired remote-catalog service for a request. */
export function createRemoteCatalogService(options: RemoteCatalogOptions): RemoteCatalogService {
  const servers = options.servers ?? createServerSettingsService(options.pool, options.secretbox);
  const sources: RemoteCatalogSources = {
    calibre: options.calibre ?? new CalibreSource(),
    zotero: options.zotero ?? new ZoteroSource(options.zoteroBaseUrl),
  };
  const documents = options.documents ?? new PgRemoteDocumentStore(options.pool, options.blob);
  return new RemoteCatalogService(sources, servers, documents);
}

export * from './types';
