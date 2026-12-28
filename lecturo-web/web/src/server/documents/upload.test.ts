// @vitest-environment node
import { describe, expect, it } from 'vitest';
import { HttpError } from '../api/http';
import { readFormFile } from './upload';

const MESSAGES = {
  maxBytes: 1024,
  tooLargeMessage: 'too large',
  missingFileMessage: 'missing file',
  readFileMessage: 'could not read',
};

function multipartRequest(form: FormData): Request {
  return new Request('http://localhost/api/v1/documents', { method: 'POST', body: form });
}

async function errorOf(promise: Promise<unknown>): Promise<HttpError> {
  try {
    await promise;
  } catch (error) {
    if (error instanceof HttpError) return error;
    throw error;
  }
  throw new Error('expected an HttpError');
}

describe('readFormFile', () => {
  it('reads the multipart file field', async () => {
    const form = new FormData();
    const bytes = new Uint8Array([1, 2, 3]);
    form.set('file', new File([bytes], 'Inference Engineering.pdf', { type: 'application/pdf' }));
    const request = multipartRequest(form);
    const upload = await readFormFile(request, MESSAGES);
    expect(upload.filename).toBe('Inference Engineering.pdf');
    expect([...upload.data]).toEqual([1, 2, 3]);
  });

  it('rejects a missing file field with 400 invalid_payload', async () => {
    const form = new FormData();
    form.set('other', 'value');
    const error = await errorOf(readFormFile(multipartRequest(form), MESSAGES));
    expect(error.status).toBe(400);
    expect(error.code).toBe('invalid_payload');
    expect(error.message).toBe('missing file');
  });

  it('rejects a text field named file', async () => {
    const form = new FormData();
    form.set('file', 'just text');
    const error = await errorOf(readFormFile(multipartRequest(form), MESSAGES));
    expect(error.status).toBe(400);
    expect(error.code).toBe('invalid_payload');
  });

  it('rejects a file part with an empty filename', async () => {
    const form = new FormData();
    form.set('file', new File([new Uint8Array([1])], ''));
    const error = await errorOf(readFormFile(multipartRequest(form), MESSAGES));
    expect(error.status).toBe(400);
    expect(error.code).toBe('invalid_payload');
  });

  it('maps malformed multipart bodies to 413', async () => {
    const request = new Request('http://localhost/api/v1/documents', {
      method: 'POST',
      headers: { 'content-type': 'multipart/form-data; boundary=missing' },
      body: 'not multipart at all',
    });
    const error = await errorOf(readFormFile(request, MESSAGES));
    expect(error.status).toBe(413);
    expect(error.code).toBe('payload_too_large');
    expect(error.message).toBe('too large');
  });

  it('maps a body over the cap to 413', async () => {
    const form = new FormData();
    form.set('file', new File([new Uint8Array(2048)], 'big.pdf'));
    const error = await errorOf(readFormFile(multipartRequest(form), MESSAGES));
    expect(error.status).toBe(413);
    expect(error.code).toBe('payload_too_large');
  });
});
