import { DocumentNotFoundError, DownloadTooLargeError, NotABookError } from '../documents/errors';
import { fetchDocument } from '../documents/fetch-download';
import { MAX_DOCUMENT_BYTES } from '../documents/format';
import { createDocumentRepository, type DocumentRecord } from '../documents/repository';
import { DocumentService } from '../documents/service';
import { titleFromFilename } from '../documents/titles';
import { readFormFile } from '../documents/upload';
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

const DEFAULT_LIMIT = 50;
const NOT_A_BOOK_SUFFIX = ' is not a book — only PDF and EPUB are supported.';

interface DocumentResponse {
  readonly id: string;
  readonly title: string;
  readonly format: string;
  readonly locator: string | null;
  readonly byteSize: number | null;
  readonly source: string | null;
  readonly remoteId: string | null;
  readonly createdAt: string;
  readonly updatedAt: string;
}

function toDocumentResponse(doc: DocumentRecord): DocumentResponse {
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

function requireUserId(rc: RequestContext): string {
  if (!rc.user) throw new HttpError(401, errorCodes.unauthorized, 'You are not signed in.');
  return rc.user.id;
}

/** The pool and the blob store must both be configured. */
function documentService(rc: RequestContext): DocumentService {
  const pool = requirePool(rc.ctx);
  const blob = requireBlob(rc.ctx);
  return new DocumentService(createDocumentRepository(pool, blob));
}

function invalidJson(): HttpError {
  return new HttpError(400, errorCodes.invalidPayload, 'The request body is not valid JSON.');
}

type JsonObject = Readonly<Record<string, unknown>>;

/** Decodes an object body: JSON null is empty, arrays/scalars fail. */
function asJsonObject(value: unknown): JsonObject {
  if (value === null) return {};
  if (typeof value !== 'object' || Array.isArray(value)) throw invalidJson();
  return value as JsonObject;
}

function stringField(record: JsonObject, name: string): string {
  const value = record[name];
  if (value === undefined || value === null) return '';
  if (typeof value !== 'string') throw invalidJson();
  return value;
}

/** Parses `limit`; an unparsable value falls back to 50. */
function parseLimit(raw: string | null): number {
  if (raw === null || raw === '') return DEFAULT_LIMIT;
  if (!/^[+-]?\d+$/.test(raw)) return DEFAULT_LIMIT;
  const value = Number(raw);
  return Number.isFinite(value) ? value : DEFAULT_LIMIT;
}

async function listDocuments(rc: RequestContext): Promise<Response> {
  const userId = requireUserId(rc);
  const service = documentService(rc);
  const limit = parseLimit(queryParam(rc, 'limit'));
  const cursor = queryParam(rc, 'cursor') ?? '';

  try {
    const page = await service.list(userId, limit, cursor);
    return jsonResponse(
      { items: page.items.map(toDocumentResponse), nextCursor: page.nextCursor },
      200,
    );
  } catch (error) {
    console.error('listDocuments:', error);
    throw new HttpError(500, errorCodes.internalError, 'Could not list documents.');
  }
}

async function uploadDocument(rc: RequestContext): Promise<Response> {
  const userId = requireUserId(rc);
  const service = documentService(rc);

  const upload = await readFormFile(rc.request, {
    maxBytes: MAX_DOCUMENT_BYTES,
    tooLargeMessage: 'That file is too large (the limit is 256 MiB).',
    missingFileMessage: 'Attach a file under the `file` field.',
    readFileMessage: 'Could not read the uploaded file.',
  });
  const title = titleFromFilename(upload.filename);

  try {
    const doc = await service.create({ userId, title, data: upload.data });
    return jsonResponse(toDocumentResponse(doc), 201);
  } catch (error) {
    if (error instanceof NotABookError) {
      throw new HttpError(415, errorCodes.notABook, `${title}${NOT_A_BOOK_SUFFIX}`);
    }
    console.error('uploadDocument:', error);
    throw new HttpError(500, errorCodes.internalError, 'Could not store the document.');
  }
}

async function importDocumentFromUrl(rc: RequestContext): Promise<Response> {
  const userId = requireUserId(rc);
  const service = documentService(rc);

  const body = asJsonObject(await decodeJson(rc.request));
  const rawUrl = stringField(body, 'url').trim();
  let target: URL;
  try {
    target = new URL(rawUrl);
  } catch {
    throw new HttpError(422, errorCodes.invalidPayload, 'Enter a valid http(s) URL.');
  }
  if (target.protocol !== 'http:' && target.protocol !== 'https:') {
    throw new HttpError(422, errorCodes.invalidPayload, 'Enter a valid http(s) URL.');
  }

  let data: Uint8Array;
  let title: string;
  try {
    const fetched = await fetchDocument(target);
    data = fetched.data;
    title = fetched.title;
  } catch (error) {
    if (error instanceof DownloadTooLargeError) {
      throw new HttpError(
        413,
        errorCodes.payloadTooLarge,
        'That download is too large (the limit is 256 MiB).',
      );
    }
    if (error instanceof NotABookError) {
      throw new HttpError(415, errorCodes.notABook, `${error.title ?? ''}${NOT_A_BOOK_SUFFIX}`);
    }
    console.error('importDocumentFromURL:', error);
    throw new HttpError(502, errorCodes.upstreamFailed, 'Could not download that URL.');
  }

  try {
    const doc = await service.create({ userId, title, data });
    return jsonResponse(toDocumentResponse(doc), 201);
  } catch (error) {
    if (error instanceof NotABookError) {
      throw new HttpError(415, errorCodes.notABook, `${title}${NOT_A_BOOK_SUFFIX}`);
    }
    console.error('importDocumentFromURL:', error);
    throw new HttpError(500, errorCodes.internalError, 'Could not store the document.');
  }
}

async function getDocument(rc: RequestContext): Promise<Response> {
  const userId = requireUserId(rc);
  const service = documentService(rc);
  try {
    const doc = await service.get(userId, rc.params['id'] ?? '');
    return jsonResponse(toDocumentResponse(doc), 200);
  } catch (error) {
    if (error instanceof DocumentNotFoundError) {
      throw new HttpError(404, errorCodes.notFound, 'That document does not exist.');
    }
    console.error('getDocument:', error);
    throw new HttpError(500, errorCodes.internalError, 'Could not load the document.');
  }
}

async function getDocumentFile(rc: RequestContext): Promise<Response> {
  const userId = requireUserId(rc);
  const service = documentService(rc);
  try {
    const file = await service.open(userId, rc.params['id'] ?? '');
    return new Response(file.body as BodyInit, {
      status: 200,
      headers: {
        'Content-Type': file.contentType,
        'Cache-Control': 'private, max-age=0, must-revalidate',
      },
    });
  } catch (error) {
    if (error instanceof DocumentNotFoundError) {
      throw new HttpError(404, errorCodes.notFound, 'That document does not exist.');
    }
    console.error('getDocumentFile:', error);
    throw new HttpError(502, errorCodes.upstreamFailed, "Could not read the document's file.");
  }
}

async function deleteDocument(rc: RequestContext): Promise<Response> {
  const userId = requireUserId(rc);
  const service = documentService(rc);
  try {
    await service.delete(userId, rc.params['id'] ?? '');
    return new Response(null, { status: 204 });
  } catch (error) {
    if (error instanceof DocumentNotFoundError) {
      throw new HttpError(404, errorCodes.notFound, 'That document does not exist.');
    }
    console.error('deleteDocument:', error);
    throw new HttpError(500, errorCodes.internalError, 'Could not delete the document.');
  }
}

async function updateDocumentPosition(rc: RequestContext): Promise<Response> {
  const userId = requireUserId(rc);
  const service = documentService(rc);
  const body = asJsonObject(await decodeJson(rc.request));
  const locator = stringField(body, 'locator');

  try {
    await service.updatePosition(userId, rc.params['id'] ?? '', locator);
    return new Response(null, { status: 204 });
  } catch (error) {
    if (error instanceof DocumentNotFoundError) {
      throw new HttpError(404, errorCodes.notFound, 'That document does not exist.');
    }
    console.error('updateDocumentPosition:', error);
    throw new HttpError(500, errorCodes.internalError, 'Could not save the position.');
  }
}

/**
 * Document library routes with statuses, codes,
 * messages and blob keys:
 * - GET    /api/v1/documents              (limit + cursor, newest first)
 * - POST   /api/v1/documents              (multipart `file`)
 * - POST   /api/v1/documents/import-url   (server-side fetch with download pages)
 * - GET    /api/v1/documents/:id
 * - DELETE /api/v1/documents/:id
 * - GET    /api/v1/documents/:id/file
 * - PUT    /api/v1/documents/:id/position
 */
export const routes: ApiRoute[] = [
  { method: 'GET', pattern: '/api/v1/documents', auth: 'user', handler: listDocuments },
  { method: 'POST', pattern: '/api/v1/documents', auth: 'csrf', handler: uploadDocument },
  {
    method: 'POST',
    pattern: '/api/v1/documents/import-url',
    auth: 'csrf',
    handler: importDocumentFromUrl,
  },
  { method: 'GET', pattern: '/api/v1/documents/:id', auth: 'user', handler: getDocument },
  { method: 'DELETE', pattern: '/api/v1/documents/:id', auth: 'csrf', handler: deleteDocument },
  {
    method: 'GET',
    pattern: '/api/v1/documents/:id/file',
    auth: 'user',
    handler: getDocumentFile,
  },
  {
    method: 'PUT',
    pattern: '/api/v1/documents/:id/position',
    auth: 'csrf',
    handler: updateDocumentPosition,
  },
];
