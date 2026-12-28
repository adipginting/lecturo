import type { ServerCredentials } from '../servers/types';

/** One entry from a remote catalog or search. */
export interface RemoteItem {
  readonly remoteId: string;
  readonly title: string;
  /** `pdf`, `epub`, or `""` for a catalog folder. */
  readonly format: string;
  readonly author: string;
  readonly url: string;
  readonly isCatalog: boolean;
}

/** One catalog listing. */
export interface RemotePage {
  readonly title: string;
  readonly path: string;
  readonly searchable: boolean;
  readonly items: readonly RemoteItem[];
}

export interface RemoteFetchResult {
  readonly data: Uint8Array;
  readonly contentType: string;
}

/** One remote library: browse, search and fetch item bytes. */
export interface RemoteSource {
  browse(credentials: ServerCredentials, path: string): Promise<RemotePage>;
  search(credentials: ServerCredentials, query: string): Promise<RemotePage>;
  fetch(credentials: ServerCredentials, url: string): Promise<RemoteFetchResult>;
}

/** The source has no address/credentials yet. */
export class RemoteNotConfiguredError extends Error {
  constructor(message = 'catalog: source is not configured') {
    super(message);
    this.name = 'RemoteNotConfiguredError';
  }
}

/** The remote source failed (network, non-200, malformed payload, too large). */
export class RemoteUpstreamError extends Error {
  constructor(message: string, options?: ErrorOptions) {
    super(message, options);
    this.name = 'RemoteUpstreamError';
  }
}

/** The source name is not `calibre` or `zotero`. */
export class UnknownSourceError extends Error {
  constructor(message = 'catalog: unknown source') {
    super(message);
    this.name = 'UnknownSourceError';
  }
}

/** The payload is neither a PDF nor an EPUB. */
export class NotABookError extends Error {
  constructor(message = 'library: not a PDF or EPUB') {
    super(message);
    this.name = 'NotABookError';
  }
}
