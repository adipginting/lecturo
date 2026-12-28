import type { Pool } from 'pg';
import type { Queryable } from '../remote/documents';
import {
  NotABookError,
  RemoteNotConfiguredError,
  UnknownSourceError,
  createRemoteCatalogService,
  type RemotePageResult,
} from '../remote/service';
import type { RemoteDocument } from '../remote/documents';
import {
  decodeJson,
  errorCodes,
  HttpError,
  jsonResponse,
  queryParam,
  requireBlob,
  requirePool,
} from './http';
import type { ApiRoute, RequestContext } from './types';

function invalidPayload(): HttpError {
  return new HttpError(400, errorCodes.invalidPayload, 'The request body is not valid JSON.');
}

function isObject(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function parseBody(value: unknown): Record<string, unknown> {
  if (value === null) return {};
  if (!isObject(value)) throw invalidPayload();
  return value;
}

/** String field: missing/null is `""`, any non-string is invalid JSON. */
function stringField(record: Record<string, unknown>, name: string): string {
  const raw = record[name];
  if (raw === undefined || raw === null) return '';
  if (typeof raw !== 'string') throw invalidPayload();
  return raw;
}

function emptyToNil(value: string): string | null {
  return value === '' ? null : value;
}

function serviceFor(rc: RequestContext, pool: Pool) {
  return createRemoteCatalogService({
    pool: pool as unknown as Queryable,
    blob: rc.ctx.blob,
    zoteroBaseUrl: rc.ctx.config.zoteroBaseUrl,
    secretbox: rc.ctx.secretbox,
  });
}

function pageResponse(result: RemotePageResult): Response {
  return jsonResponse(
    {
      title: emptyToNil(result.page.title),
      path: emptyToNil(result.page.path),
      searchable: result.page.searchable,
      items: result.page.items.map((item) => {
        const documentId = result.downloaded.get(item.remoteId);
        const downloaded = documentId !== undefined;
        return {
          remoteId: item.remoteId,
          title: item.title,
          format: item.format,
          author: emptyToNil(item.author),
          url: emptyToNil(item.url),
          isCatalog: item.isCatalog,
          downloaded,
          documentId: downloaded ? documentId : null,
        };
      }),
    },
    200,
  );
}

function pageError(error: unknown, source: string): never {
  if (error instanceof UnknownSourceError) {
    throw new HttpError(404, errorCodes.notFound, 'Unknown source.');
  }
  if (error instanceof RemoteNotConfiguredError) {
    throw new HttpError(422, errorCodes.providerUnconfigured, 'That source is not configured yet.');
  }
  console.error(`remote: ${source}:`, error);
  throw new HttpError(502, errorCodes.upstreamFailed, 'The source could not be reached.');
}

function documentResponse(doc: RemoteDocument) {
  return {
    id: doc.id,
    title: doc.title,
    format: doc.format,
    locator: doc.locator,
    byteSize: doc.byteSize,
    source: doc.source,
    remoteId: doc.remoteId,
    createdAt: doc.createdAt,
    updatedAt: doc.updatedAt,
  };
}

async function browseRemote(rc: RequestContext): Promise<Response> {
  const pool = requirePool(rc.ctx);
  const user = rc.user;
  if (!user) throw new HttpError(401, errorCodes.unauthorized, 'You are not signed in.');
  const source = rc.params['source'] ?? '';
  const path = queryParam(rc, 'path') ?? '';

  try {
    const result = await serviceFor(rc, pool).browse(user.id, source, path);
    return pageResponse(result);
  } catch (error) {
    return pageError(error, source);
  }
}

async function searchRemote(rc: RequestContext): Promise<Response> {
  const pool = requirePool(rc.ctx);
  const query = (queryParam(rc, 'q') ?? '').trim();
  if (query === '') {
    throw new HttpError(422, errorCodes.invalidPayload, 'Enter something to search for.');
  }
  const user = rc.user;
  if (!user) throw new HttpError(401, errorCodes.unauthorized, 'You are not signed in.');
  const source = rc.params['source'] ?? '';

  try {
    const result = await serviceFor(rc, pool).search(user.id, source, query);
    return pageResponse(result);
  } catch (error) {
    return pageError(error, source);
  }
}

async function downloadRemote(rc: RequestContext): Promise<Response> {
  const pool = requirePool(rc.ctx);
  const user = rc.user;
  if (!user) throw new HttpError(401, errorCodes.unauthorized, 'You are not signed in.');
  const source = rc.params['source'] ?? '';
  const body = parseBody(await decodeJson(rc.request));
  const remoteId = stringField(body, 'remoteId');
  const url = stringField(body, 'url');
  const title = stringField(body, 'title');
  if (url === '') {
    throw new HttpError(422, errorCodes.invalidPayload, 'A download needs a URL.');
  }
  const blob = requireBlob(rc.ctx);

  let doc: RemoteDocument;
  try {
    doc = await createRemoteCatalogService({
      pool: pool as unknown as Queryable,
      blob,
      zoteroBaseUrl: rc.ctx.config.zoteroBaseUrl,
      secretbox: rc.ctx.secretbox,
    }).download(user.id, source, remoteId, url, title);
  } catch (error) {
    if (error instanceof UnknownSourceError) {
      throw new HttpError(404, errorCodes.notFound, 'Unknown source.');
    }
    if (error instanceof RemoteNotConfiguredError) {
      throw new HttpError(
        422,
        errorCodes.providerUnconfigured,
        'That source is not configured yet.',
      );
    }
    if (error instanceof NotABookError) {
      throw new HttpError(
        415,
        errorCodes.notABook,
        `${title} is not a book — only PDF and EPUB are supported.`,
      );
    }
    console.error('downloadRemote:', error);
    throw new HttpError(502, errorCodes.upstreamFailed, 'The download failed.');
  }
  return jsonResponse(documentResponse(doc), 201);
}

/**
 * Remote-library routes:
 * - GET /api/v1/remote/:source/browse?path= -> one catalog page;
 * - GET /api/v1/remote/:source/search?q= -> source search (502 on failure);
 * - POST /api/v1/remote/:source/download -> fetch, sniff, store, link provenance.
 */
export const routes: ApiRoute[] = [
  {
    method: 'GET',
    pattern: '/api/v1/remote/:source/browse',
    auth: 'user',
    handler: browseRemote,
  },
  {
    method: 'GET',
    pattern: '/api/v1/remote/:source/search',
    auth: 'user',
    handler: searchRemote,
  },
  {
    method: 'POST',
    pattern: '/api/v1/remote/:source/download',
    auth: 'csrf',
    handler: downloadRemote,
  },
];
