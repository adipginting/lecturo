import { XMLParser, XMLValidator } from 'fast-xml-parser';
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
import { pathEscape, queryEscape, resolveUrl } from './url';

const OPDS_ACQUISITION = 'http://opds-spec.org/acquisition';
const EPUB_MIME = 'application/epub+zip';
const PDF_MIME = 'application/pdf';
const REMOTE_TIMEOUT_MS = 60_000;

export interface OpdsLink {
  readonly rel: string;
  readonly type: string;
  readonly href: string;
}

export interface OpdsEntry {
  readonly id: string;
  readonly title: string;
  readonly authors: readonly { readonly name: string }[];
  readonly links: readonly OpdsLink[];
}

export interface OpdsFeed {
  readonly title: string;
  readonly links: readonly OpdsLink[];
  readonly entries: readonly OpdsEntry[];
}

function isObject(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function asArray(value: unknown): unknown[] {
  if (value === undefined || value === null) return [];
  return Array.isArray(value) ? value : [value];
}

/** Element text; duplicate elements resolve to the last one. */
function textOf(value: unknown): string {
  if (typeof value === 'string') return value;
  if (typeof value === 'number' || typeof value === 'boolean') return String(value);
  if (Array.isArray(value)) {
    return value.length === 0 ? '' : textOf(value[value.length - 1]);
  }
  if (isObject(value)) return textOf(value['#text']);
  return '';
}

function attributeOf(record: Record<string, unknown>, name: string): string {
  const value = record[`@_${name}`];
  if (value === undefined || value === null) return '';
  return typeof value === 'string' ? value : String(value);
}

function parseLink(value: unknown): OpdsLink {
  const record = isObject(value) ? value : {};
  return {
    rel: attributeOf(record, 'rel'),
    type: attributeOf(record, 'type'),
    href: attributeOf(record, 'href'),
  };
}

function parseEntry(value: unknown): OpdsEntry {
  const record = isObject(value) ? value : {};
  return {
    id: textOf(record['id']),
    title: textOf(record['title']),
    authors: asArray(record['author']).map((author) => ({
      name: isObject(author) ? textOf(author['name']) : '',
    })),
    links: asArray(record['link']).map(parseLink),
  };
}

const opdsParser = new XMLParser({
  ignoreAttributes: false,
  attributeNamePrefix: '@_',
  removeNSPrefix: true,
  parseTagValue: false,
  parseAttributeValue: false,
  trimValues: false,
  ignoreDeclaration: true,
  ignorePiTags: true,
  isArray: (name) => name === 'link' || name === 'entry' || name === 'author',
});

/** Parses an OPDS (Atom) XML document into the fields the source uses. */
export function parseOpdsFeed(xml: string): OpdsFeed {
  const validation = XMLValidator.validate(xml);
  if (validation !== true) {
    throw new Error(
      `could not parse the catalog: ${validation.err.msg} (line ${validation.err.line}, col ${validation.err.col})`,
    );
  }
  let parsed: unknown;
  try {
    parsed = opdsParser.parse(xml) as unknown;
  } catch (error) {
    throw new Error(`could not parse the catalog: ${errorMessage(error)}`, { cause: error });
  }
  const root = isObject(parsed) ? parsed : {};
  let feedNode: unknown = root['feed'];
  if (feedNode === undefined) {
    const keys = Object.keys(root).filter((key) => !key.startsWith('?') && key !== '#text');
    feedNode = keys.length > 0 ? root[keys[0] as string] : {};
  }
  if (Array.isArray(feedNode)) {
    feedNode = feedNode.length > 0 ? feedNode[feedNode.length - 1] : {};
  }
  const feed = isObject(feedNode) ? feedNode : {};
  return {
    title: textOf(feed['title']),
    links: asArray(feed['link']).map(parseLink),
    entries: asArray(feed['entry']).map(parseEntry),
  };
}

/** The book format for an acquisition MIME type, or `""`. */
export function formatFromMime(mime: string): string {
  if (mime.startsWith(EPUB_MIME)) return 'epub';
  if (mime.startsWith(PDF_MIME)) return 'pdf';
  return '';
}

/**
 * Turns one OPDS feed into a page: each acquisition link is a book row; an
 * entry with no supported acquisition link contributes its first subsection
 * link as a catalog row.
 */
export function pageFromOpdsFeed(feed: OpdsFeed, path: string, selfUrl: string): RemotePage {
  const items: RemoteItem[] = [];
  const page: RemotePage = {
    title: feed.title,
    path,
    searchable: feed.links.some((link) => link.rel === 'search'),
    items,
  };

  for (const entry of feed.entries) {
    const author = entry.authors.length > 0 ? (entry.authors[0]?.name ?? '') : '';

    let acquisitions = 0;
    for (const link of entry.links) {
      const format = formatFromMime(link.type);
      if (format === '' || !link.rel.startsWith(OPDS_ACQUISITION)) continue;
      acquisitions += 1;
      items.push({
        remoteId: `${entry.id}#${format}`,
        title: entry.title,
        format,
        author,
        url: resolveUrl(selfUrl, link.href),
        isCatalog: false,
      });
    }
    if (acquisitions > 0) continue;

    for (const link of entry.links) {
      if (link.rel !== 'subsection') continue;
      items.push({
        remoteId: entry.id,
        title: entry.title,
        format: '',
        author,
        url: resolveUrl(selfUrl, link.href),
        isCatalog: true,
      });
      break;
    }
  }
  return page;
}

function calibreBase(credentials: ServerCredentials): string {
  return credentials.calibreUrl.replace(/\/+$/, '');
}

function requestHeaders(credentials: ServerCredentials): Record<string, string> {
  const headers: Record<string, string> = {};
  if (credentials.calibreUser !== '') {
    const token = Buffer.from(
      `${credentials.calibreUser}:${credentials.calibrePassword}`,
      'utf8',
    ).toString('base64');
    headers['Authorization'] = `Basic ${token}`;
  }
  return headers;
}

export interface CalibreSourceOptions {
  readonly fetchImpl?: typeof fetch;
  readonly timeoutMs?: number;
}

/** Calibre's OPDS catalog and OpenSearch, with optional Basic auth. */
export class CalibreSource implements RemoteSource {
  private readonly fetchImpl: typeof fetch;
  private readonly timeoutMs: number;

  constructor(options: CalibreSourceOptions = {}) {
    this.fetchImpl = options.fetchImpl ?? globalThis.fetch.bind(globalThis);
    this.timeoutMs = options.timeoutMs ?? REMOTE_TIMEOUT_MS;
  }

  async browse(credentials: ServerCredentials, path: string): Promise<RemotePage> {
    if (credentials.calibreUrl === '') throw new RemoteNotConfiguredError();

    let target = path;
    if (target === '') {
      target = `${calibreBase(credentials)}/opds`;
    } else if (!target.startsWith('http')) {
      target = `${calibreBase(credentials)}/${target.replace(/^\/+/, '')}`;
    }

    const feed = await this.fetchOpds(credentials, target);
    return pageFromOpdsFeed(feed, path, target);
  }

  async search(credentials: ServerCredentials, query: string): Promise<RemotePage> {
    if (credentials.calibreUrl === '') throw new RemoteNotConfiguredError();

    const base = calibreBase(credentials);
    const root = await this.fetchOpds(credentials, `${base}/opds`);
    const searchLink = root.links.find((link) => link.rel === 'search');
    const template = searchLink?.href ?? '';

    let target: string;
    if (template !== '') {
      target = template.split('{searchTerms}').join(queryEscape(query));
      if (!target.startsWith('http')) target = resolveUrl(`${base}/opds`, target);
    } else {
      target = `${base}/opds/search/${pathEscape(query)}`;
    }

    const feed = await this.fetchOpds(credentials, target);
    const page = pageFromOpdsFeed(feed, '', target);
    return { ...page, searchable: template !== '' };
  }

  async fetch(credentials: ServerCredentials, target: string): Promise<RemoteFetchResult> {
    let response: Response;
    try {
      response = await this.fetchImpl(target, {
        method: 'GET',
        headers: requestHeaders(credentials),
        signal: AbortSignal.timeout(this.timeoutMs),
      });
    } catch (error) {
      throw new RemoteUpstreamError(`remotelib: upstream failed: ${errorMessage(error)}`, {
        cause: error,
      });
    }
    if (response.status !== 200) {
      await response.body?.cancel().catch(() => undefined);
      throw new RemoteUpstreamError(
        `remotelib: upstream failed: calibre answered ${response.status} ${response.statusText}`,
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

  private async fetchOpds(credentials: ServerCredentials, target: string): Promise<OpdsFeed> {
    const headers = requestHeaders(credentials);
    headers['Accept'] = 'application/atom+xml, application/xml';

    let response: Response;
    try {
      response = await this.fetchImpl(target, {
        method: 'GET',
        headers,
        signal: AbortSignal.timeout(this.timeoutMs),
      });
    } catch (error) {
      throw new RemoteUpstreamError(`remotelib: upstream failed: ${errorMessage(error)}`, {
        cause: error,
      });
    }
    if (response.status !== 200) {
      await response.body?.cancel().catch(() => undefined);
      throw new RemoteUpstreamError(
        `remotelib: upstream failed: calibre answered ${response.status} ${response.statusText}`,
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
    try {
      return parseOpdsFeed(text);
    } catch (error) {
      throw new RemoteUpstreamError(`remotelib: upstream failed: ${errorMessage(error)}`, {
        cause: error,
      });
    }
  }
}
