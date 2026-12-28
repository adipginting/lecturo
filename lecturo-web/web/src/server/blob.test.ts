// @vitest-environment node
import { describe, expect, it } from 'vitest';
import type { S3Client } from '@aws-sdk/client-s3';
import type { BlobConfig } from './config';
import {
  BlobError,
  BlobNotFoundError,
  blobEndpointUrl,
  createBlobStore,
  MemoryBlobStore,
  S3BlobStore,
} from './blob';

const baseConfig: BlobConfig = {
  endpoint: 'localhost:8333',
  accessKey: 'any',
  secretKey: 'any',
  bucket: 'lecturo',
  region: 'us-east-1',
  useSsl: false,
  virtualHost: false,
};

interface SentCommand {
  readonly name: string;
  readonly input: Record<string, unknown>;
}

class FakeS3Client {
  readonly sent: SentCommand[] = [];

  constructor(
    private readonly handler: (
      name: string,
      input: Record<string, unknown>,
    ) => unknown = () => ({}),
  ) {}

  async send(command: object): Promise<unknown> {
    const name = (command as { constructor: { name: string } }).constructor.name;
    const input = (command as { input: Record<string, unknown> }).input;
    this.sent.push({ name, input });
    return this.handler(name, input);
  }
}

function s3With(fake: FakeS3Client, config: BlobConfig = baseConfig): S3BlobStore {
  return new S3BlobStore(config, fake as unknown as S3Client);
}

describe('blobEndpointUrl', () => {
  it('adds the scheme selected by BLOB_USE_SSL to a bare endpoint', () => {
    expect(blobEndpointUrl('localhost:8333', false)).toBe('http://localhost:8333');
    expect(blobEndpointUrl('acct.r2.cloudflarestorage.com', true)).toBe(
      'https://acct.r2.cloudflarestorage.com',
    );
  });

  it('leaves an endpoint that already has a scheme alone', () => {
    expect(blobEndpointUrl('http://localhost:8333', true)).toBe('http://localhost:8333');
    expect(blobEndpointUrl('https://r2.example.com', false)).toBe('https://r2.example.com');
  });
});

describe('createBlobStore', () => {
  it('returns null without BLOB_ENDPOINT', () => {
    expect(createBlobStore({ ...baseConfig, endpoint: '' })).toBeNull();
  });

  it('returns an S3 adapter when an endpoint is configured', () => {
    expect(createBlobStore(baseConfig)).toBeInstanceOf(S3BlobStore);
  });
});

describe('S3BlobStore', () => {
  it('requires an endpoint and a bucket', () => {
    expect(() => new S3BlobStore({ ...baseConfig, endpoint: '' })).toThrow(
      'blob: endpoint is required',
    );
    expect(() => new S3BlobStore({ ...baseConfig, bucket: '' })).toThrow(
      'blob: bucket is required',
    );
  });

  it('creates the bucket only when HeadBucket reports it missing', async () => {
    const fake = new FakeS3Client((name) => {
      if (name === 'HeadBucketCommand') {
        throw Object.assign(new Error('not found'), { name: 'NotFound' });
      }
      return {};
    });
    const store = s3With(fake);
    await store.ensureBucket();
    expect(fake.sent.map((command) => command.name)).toEqual([
      'HeadBucketCommand',
      'CreateBucketCommand',
    ]);
    expect(fake.sent[0]!.input['Bucket']).toBe('lecturo');
    expect(fake.sent[1]!.input['Bucket']).toBe('lecturo');
  });

  it('does nothing when the bucket already exists', async () => {
    const fake = new FakeS3Client();
    await s3With(fake).ensureBucket();
    expect(fake.sent.map((command) => command.name)).toEqual(['HeadBucketCommand']);
  });

  it('treats a concurrent "already exists" create as success', async () => {
    const fake = new FakeS3Client((name) => {
      if (name === 'HeadBucketCommand') {
        throw Object.assign(new Error('missing'), { $metadata: { httpStatusCode: 404 } });
      }
      if (name === 'CreateBucketCommand') {
        throw Object.assign(new Error('exists'), { name: 'BucketAlreadyOwnedByYou' });
      }
      return {};
    });
    await expect(s3With(fake).ensureBucket()).resolves.toBeUndefined();
  });

  it('wraps bucket check and creation failures with scoped messages', async () => {
    const checkFailure = new FakeS3Client(() => {
      throw Object.assign(new Error('denied'), { name: 'AccessDenied' });
    });
    await expect(s3With(checkFailure).ensureBucket()).rejects.toThrow('blob: check bucket: denied');

    const createFailure = new FakeS3Client((name) => {
      if (name === 'HeadBucketCommand') {
        throw Object.assign(new Error('missing'), { name: 'NotFound' });
      }
      throw new Error('nope');
    });
    await expect(s3With(createFailure).ensureBucket()).rejects.toThrow('blob: create bucket: nope');
  });

  it('puts objects with bucket, key, body and optional contentType', async () => {
    const fake = new FakeS3Client();
    const store = s3With(fake);
    await store.put('u/doc.pdf', new Uint8Array([1, 2, 3]), 'application/pdf');
    expect(fake.sent[0]!.name).toBe('PutObjectCommand');
    expect(fake.sent[0]!.input).toMatchObject({
      Bucket: 'lecturo',
      Key: 'u/doc.pdf',
      ContentType: 'application/pdf',
    });
    expect((fake.sent[0]!.input['Body'] as Uint8Array).byteLength).toBe(3);

    await store.put('u/doc.epub', new Uint8Array([4]));
    expect(fake.sent[1]!.input).not.toHaveProperty('ContentType');
  });

  it('wraps put failures', async () => {
    const fake = new FakeS3Client(() => {
      throw new Error('upload failed');
    });
    await expect(s3With(fake).put('k', new Uint8Array([1]))).rejects.toThrow(
      'blob: put k: upload failed',
    );
  });

  it('gets an object as a web stream with contentType and contentLength', async () => {
    const fake = new FakeS3Client(() => ({
      Body: { transformToWebStream: () => new Blob(['hello']).stream() },
      ContentType: 'application/pdf',
      ContentLength: 5,
    }));
    const object = await s3With(fake).get('u/doc.pdf');
    expect(fake.sent[0]!.name).toBe('GetObjectCommand');
    expect(fake.sent[0]!.input).toMatchObject({ Bucket: 'lecturo', Key: 'u/doc.pdf' });
    expect(object.contentType).toBe('application/pdf');
    expect(object.contentLength).toBe(5);
    expect(object.body).toBeInstanceOf(ReadableStream);
    await expect(new Response(object.body as ReadableStream).text()).resolves.toBe('hello');
  });

  it('maps missing objects to BlobNotFoundError and other failures to BlobError', async () => {
    const missing = new FakeS3Client(() => {
      throw Object.assign(new Error('no such key'), { name: 'NoSuchKey' });
    });
    await expect(s3With(missing).get('missing')).rejects.toBeInstanceOf(BlobNotFoundError);

    const missingBody = new FakeS3Client(() => ({ ContentType: 'text/plain' }));
    await expect(s3With(missingBody).get('missing')).rejects.toBeInstanceOf(BlobNotFoundError);

    const broken = new FakeS3Client(() => {
      throw new Error('network down');
    });
    await expect(s3With(broken).get('k')).rejects.toThrow('blob: get k: network down');
  });

  it('deletes objects and wraps failures', async () => {
    const fake = new FakeS3Client();
    await s3With(fake).delete('u/doc.pdf');
    expect(fake.sent[0]!.name).toBe('DeleteObjectCommand');
    expect(fake.sent[0]!.input).toMatchObject({ Bucket: 'lecturo', Key: 'u/doc.pdf' });

    const broken = new FakeS3Client(() => {
      throw new Error('nope');
    });
    await expect(s3With(broken).delete('k')).rejects.toThrow('blob: delete k: nope');
  });
});

describe('MemoryBlobStore', () => {
  it('round-trips bytes with contentType and contentLength', async () => {
    const store = new MemoryBlobStore();
    await store.ensureBucket();
    expect(store.bucketCreated).toBe(true);
    await store.put('a/key.bin', new Uint8Array([1, 2, 3]), 'application/octet-stream');
    expect(store.has('a/key.bin')).toBe(true);
    const object = await store.get('a/key.bin');
    expect(object.contentType).toBe('application/octet-stream');
    expect(object.contentLength).toBe(3);
    expect(Buffer.from(object.body as Uint8Array)).toEqual(Buffer.from([1, 2, 3]));
  });

  it('consumes ReadableStream bodies', async () => {
    const store = new MemoryBlobStore();
    const stream = new Blob(['streamed']).stream() as ReadableStream<Uint8Array>;
    await store.put('stream', stream, 'text/plain');
    const object = await store.get('stream');
    expect(Buffer.from(object.body as Uint8Array).toString('utf8')).toBe('streamed');
  });

  it('returns copies so callers cannot mutate stored bytes', async () => {
    const store = new MemoryBlobStore();
    await store.put('k', new Uint8Array([1, 2]));
    const first = await store.get('k');
    (first.body as Buffer)[0] = 99;
    const second = await store.get('k');
    expect(Array.from(second.body as Uint8Array)).toEqual([1, 2]);
  });

  it('throws BlobNotFoundError for unknown keys and deletes idempotently', async () => {
    const store = new MemoryBlobStore();
    await expect(store.get('missing')).rejects.toBeInstanceOf(BlobNotFoundError);
    await expect(store.get('missing')).rejects.toBeInstanceOf(BlobError);
    await expect(store.delete('missing')).resolves.toBeUndefined();
    await store.put('k', new Uint8Array([1]));
    await store.delete('k');
    expect(store.has('k')).toBe(false);
    expect(store.keys()).toEqual([]);
  });

  it('can be seeded and lists its keys', async () => {
    const store = new MemoryBlobStore({
      seeded: { body: new Uint8Array([7]), contentType: 'image/png' },
    });
    expect(store.keys()).toEqual(['seeded']);
    const object = await store.get('seeded');
    expect(object.contentType).toBe('image/png');
    expect(Array.from(object.body as Uint8Array)).toEqual([7]);
  });
});
