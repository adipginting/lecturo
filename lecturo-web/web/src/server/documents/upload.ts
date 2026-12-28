import { errorCodes, HttpError } from '../api/http';
import { concatBytes } from './bytes';

export interface UploadMessages {
  /** Total body cap in bytes. */
  readonly maxBytes: number;
  readonly tooLargeMessage: string;
  readonly missingFileMessage: string;
  readonly readFileMessage: string;
}

export interface UploadedFormFile {
  readonly filename: string;
  readonly data: Uint8Array;
}

/**
 * Reads the multipart `file` field: any body-read or multipart-parse failure
 * is 413 payload_too_large, a missing (or non-file) field is 400
 * invalid_payload, and so is a failed file read.
 */
export async function readFormFile(
  request: Request,
  messages: UploadMessages,
): Promise<UploadedFormFile> {
  const tooLarge = (): HttpError =>
    new HttpError(413, errorCodes.payloadTooLarge, messages.tooLargeMessage);

  const declared = request.headers.get('content-length');
  if (declared !== null) {
    const length = Number(declared);
    if (Number.isFinite(length) && length > messages.maxBytes) throw tooLarge();
  }

  let bodyBytes: Uint8Array;
  if (request.body === null) {
    bodyBytes = new Uint8Array(0);
  } else {
    const reader = request.body.getReader();
    const chunks: Uint8Array[] = [];
    let total = 0;
    try {
      for (;;) {
        const { done, value } = await reader.read();
        if (done) break;
        if (value !== undefined) {
          total += value.byteLength;
          if (total > messages.maxBytes) {
            await reader.cancel().catch(() => undefined);
            throw tooLarge();
          }
          chunks.push(value);
        }
      }
    } catch (error) {
      if (error instanceof HttpError) throw error;
      throw tooLarge();
    }
    bodyBytes = concatBytes(chunks, total);
  }

  const contentType = request.headers.get('content-type');
  let form: FormData;
  try {
    const init: ResponseInit =
      contentType === null ? {} : { headers: { 'content-type': contentType } };
    form = await new Response(bodyBytes as BodyInit, init).formData();
  } catch {
    throw tooLarge();
  }

  const entry = form.get('file');
  // A multipart part with an empty filename is treated as a plain value, so
  // FormData returns a string and the missing-file error is returned.
  if (entry === null || typeof entry === 'string' || entry.name === '') {
    throw new HttpError(400, errorCodes.invalidPayload, messages.missingFileMessage);
  }

  let data: Uint8Array;
  try {
    data = new Uint8Array(await entry.arrayBuffer());
  } catch {
    throw new HttpError(400, errorCodes.invalidPayload, messages.readFileMessage);
  }
  return { filename: entry.name, data };
}
