import type { ServerCredentials } from '../servers/types';
import {
  MAX_FEED_BYTES,
  MAX_REMOTE_BYTES,
  BodyTooLargeError,
  errorMessage,
  readResponseBytes,
} from './http';
import {
  RemoteNotConfiguredError,
  RemoteUpstreamError,
  type RemoteFetchResult,
  type RemoteItem,
  type RemotePage,
  type RemoteSource,
} from './types';
import { pathEscape, queryEscape } from './url';

export const ZOTERO_DEFAULT_BASE_URL = 'https://api.zotero.org';

const EPUB_MIME = 'application/epub+zip';
const PDF_MIME = 'application/pdf';
const LIST_TIMEOUT_MS = 60_000;
const FETCH_TIMEOUT_MS = 90_000;
const MAX_REDIRECTS = 10;
const REDIRECT_STATUSES = new Set([301, 302, 303, 307, 308]);

export interface ZoteroCreator {
  readonly name: string;
  readonly firstName: string;
  readonly lastName: string;
}

export interface ZoteroItem {
  readonly key: string;
  readonly data: {
    readonly itemType: string;
    readonly title: string;
    readonly filename: string;
    readonly contentType: string;
    readonly creators: readonly ZoteroCreator[];
  };
}

class ZoteroParseError extends Error {
  constructor(message: string) {
    super(message);
    this.name = 'ZoteroParseError';
  }
}

function isObject(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

/** String decoding: missing/null is `""`, any other non-string fails the payload. */
function stringField(record: Record<string, unknown>, name: string, context: string): string {
  const value = record[name];
  if (value === undefined || value === null) return '';
  if (typeof value === 'string') return value;
  throw new ZoteroParseError(`${context}: ${name} is not a string`);
}

function parseCreators(value: unknown): ZoteroCreator[] {
  if (value === undefined || value === null) return [];
  if (!Array.isArray(value)) throw new ZoteroParseError('creators is not an array');
  return value.map((entry) => {
    if (entry === null) return { name: '', firstName: '', lastName: '' };
    if (!isObject(entry)) throw new ZoteroParseError('creator is not an object');
    return {
      name: stringField(entry, 'name', 'creator'),
      firstName: stringField(entry, 'firstName', 'creator'),
      lastName: stringField(entry, 'lastName', 'creator'),
    };
  });
}

/** Parses the Zotero `/items?format=json` array, failing on wrong JSON types. */
export function parseZoteroItems(root: unknown): ZoteroItem[] {
  if (root === null) return [];
  if (!Array.isArray(root)) throw new ZoteroParseError('library is not an array');
  return root.map((raw) => {
    if (raw === null) {
      return {
        key: '',
        data: { itemType: '', title: '', filename: '', contentType: '', creators: [] },
      };
    }
    if (!isObject(raw)) throw new ZoteroParseError('item is not an object');
    const rawData = raw['data'];
    if (rawData !== undefined && rawData !== null && !isObject(rawData)) {
      throw new ZoteroParseError('item data is not an object');
    }
    const data = isObject(rawData) ? rawData : {};
    return {
      key: stringField(raw, 'key', 'item'),
      data: {
        itemType: stringField(data, 'itemType', 'item.data'),
        title: stringField(data, 'title', 'item.data'),
        filename: stringField(data, 'filename', 'item.data'),
        contentType: stringField(data, 'contentType', 'item.data'),
        creators: parseCreators(data['creators']),
      },
    };
  });
}

function goPathExt(path: string): string {
  for (let index = path.length - 1; index >= 0 && path[index] !== '/'; index -= 1) {
    if (path[index] === '.') return path.slice(index);
  }
  return '';
}

function goPathBase(path: string): string {
  if (path === '') return '.';
  let end = path.length;
  while (end > 0 && path[end - 1] === '/') end -= 1;
  if (end === 0) return '/';
  const slash = path.lastIndexOf('/', end - 1);
  return path.slice(slash + 1, end);
}

/** The book format for a Zotero attachment's filename/content type, or `""`. */
export function formatFromName(filename: string, contentType: string): string {
  const extension = goPathExt(filename).toLowerCase();
  if (contentType.startsWith(EPUB_MIME) || extension === '.epub') return 'epub';
  if (contentType.startsWith(PDF_MIME) || extension === '.pdf') return 'pdf';
  return '';
}

function titleOrFilename(title: string, filename: string): string {
  if (title.trim() !== '') return title;
  const base = goPathBase(filename);
  return base.slice(0, base.length - goPathExt(base).length);
}

function creatorName(creators: readonly ZoteroCreator[]): string {
  if (creators.length === 0) return '';
  const creator = creators[0] as ZoteroCreator;
  if (creator.name.trim() !== '') return creator.name;
  return `${creator.firstName} ${creator.lastName}`.trim();
}

/** Turns parsed Zotero items into the attachment page (notes and other types are ignored). */
export function pageFromZoteroItems(
  items: readonly ZoteroItem[],
  userId: string,
  baseUrl: string,
): RemotePage {
  const out: RemoteItem[] = [];
  for (const item of items) {
    if (item.data.itemType !== 'attachment') continue;
    const format = formatFromName(item.data.filename, item.data.contentType);
    if (format === '') continue;
    out.push({
      remoteId: item.key,
      title: titleOrFilename(item.data.title, item.data.filename),
      format,
      author: creatorName(item.data.creators),
      url: `${baseUrl}/users/${pathEscape(userId)}/items/${pathEscape(item.key)}/file`,
      isCatalog: false,
    });
  }
  return { title: 'Zotero', path: '', searchable: true, items: out };
}

export interface ZoteroSourceOptions {
  readonly fetchImpl?: typeof fetch;
}

/** Zotero's Web API: the user's PDF/EPUB attachments and their file download. */
export class ZoteroSource implements RemoteSource {
  private readonly baseUrl: string;
  private readonly fetchImpl: typeof fetch;

  constructor(baseUrl: string = ZOTERO_DEFAULT_BASE_URL, options: ZoteroSourceOptions = {}) {
    const trimmed = baseUrl.replace(/\/+$/, '');
    this.baseUrl = trimmed === '' ? ZOTERO_DEFAULT_BASE_URL : trimmed;
    this.fetchImpl = options.fetchImpl ?? globalThis.fetch.bind(globalThis);
  }

  browse(credentials: ServerCredentials, _path: string): Promise<RemotePage> {
    return this.list(credentials, '');
  }

  search(credentials: ServerCredentials, query: string): Promise<RemotePage> {
    return this.list(credentials, query);
  }

  private async list(credentials: ServerCredentials, query: string): Promise<RemotePage> {
    if (credentials.zoteroUserId === '' || credentials.zoteroApiKey === '') {
      throw new RemoteNotConfiguredError();
    }

    let target = `${this.baseUrl}/users/${pathEscape(credentials.zoteroUserId)}/items?format=json&limit=100`;
    if (query !== '') target += `&q=${queryEscape(query)}`;
    const headers: Record<string, string> = {
      'Zotero-API-Key': credentials.zoteroApiKey,
      Accept: 'application/json',
    };

    let response: Response;
    try {
      response = await this.fetchImpl(target, {
        method: 'GET',
        headers,
        signal: AbortSignal.timeout(LIST_TIMEOUT_MS),
      });
    } catch (error) {
      throw new RemoteUpstreamError(`remotelib: upstream failed: ${errorMessage(error)}`, {
        cause: error,
      });
    }
    if (response.status !== 200) {
      await response.body?.cancel().catch(() => undefined);
      throw new RemoteUpstreamError(
        `remotelib: upstream failed: zotero answered ${response.status} ${response.statusText}`,
      );
    }

    let text: string;
    try {
      const bytes = await readResponseBytes(response, MAX_FEED_BYTES, 'truncate');
      text = new TextDecoder('utf-8').decode(bytes);
    } catch (error) {
      throw new RemoteUpstreamError(`remotelib: upstream failed: ${errorMessage(error)}`, {
        cause: error,
      });
    }

    let items: ZoteroItem[];
    try {
      items = parseZoteroItems(JSON.parse(text) as unknown);
    } catch (error) {
      throw new RemoteUpstreamError(
        `remotelib: upstream failed: could not parse the library: ${errorMessage(error)}`,
        { cause: error },
      );
    }
    return pageFromZoteroItems(items, credentials.zoteroUserId, this.baseUrl);
  }

  async fetch(credentials: ServerCredentials, target: string): Promise<RemoteFetchResult> {
    let originalHost: string;
    try {
      originalHost = new URL(target).host;
    } catch (error) {
      throw new RemoteUpstreamError(`remotelib: bad url: ${errorMessage(error)}`, {
        cause: error,
      });
    }

    const signal = AbortSignal.timeout(FETCH_TIMEOUT_MS);
    let current = target;
    for (let redirects = 0; ; redirects += 1) {
      let host: string;
      try {
        host = new URL(current).host;
      } catch (error) {
        throw new RemoteUpstreamError(`remotelib: bad url: ${errorMessage(error)}`, {
          cause: error,
        });
      }
      // Only send the API key to the API host: Zotero redirects /file to
      // signed storage URLs on another host, which must never see the key.
      const headers: Record<string, string> = {};
      if (credentials.zoteroApiKey !== '' && host === originalHost) {
        headers['Zotero-API-Key'] = credentials.zoteroApiKey;
      }

      let response: Response;
      try {
        response = await this.fetchImpl(current, {
          method: 'GET',
          headers,
          redirect: 'manual',
          signal,
        });
      } catch (error) {
        throw new RemoteUpstreamError(`remotelib: upstream failed: ${errorMessage(error)}`, {
          cause: error,
        });
      }

      if (REDIRECT_STATUSES.has(response.status)) {
        const location = response.headers.get('location');
        if (location === null) {
          await response.body?.cancel().catch(() => undefined);
          throw new RemoteUpstreamError(
            `remotelib: upstream failed: zotero answered ${response.status} ${response.statusText}`,
          );
        }
        if (redirects >= MAX_REDIRECTS) {
          await response.body?.cancel().catch(() => undefined);
          throw new RemoteUpstreamError('remotelib: upstream failed: stopped after 10 redirects');
        }
        await response.body?.cancel().catch(() => undefined);
        try {
          current = new URL(location, current).toString();
        } catch (error) {
          throw new RemoteUpstreamError(`remotelib: bad url: ${errorMessage(error)}`, {
            cause: error,
          });
        }
        continue;
      }

      if (response.status !== 200) {
        await response.body?.cancel().catch(() => undefined);
        throw new RemoteUpstreamError(
          `remotelib: upstream failed: zotero answered ${response.status} ${response.statusText}`,
        );
      }

      try {
        const data = await readResponseBytes(response, MAX_REMOTE_BYTES, 'error');
        return { data, contentType: response.headers.get('content-type') ?? '' };
      } catch (error) {
        if (error instanceof BodyTooLargeError) {
          throw new RemoteUpstreamError('remotelib: upstream failed: file is too large', {
            cause: error,
          });
        }
        throw new RemoteUpstreamError(`remotelib: upstream failed: ${errorMessage(error)}`, {
          cause: error,
        });
      }
    }
  }
}
