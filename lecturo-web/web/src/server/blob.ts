import { Readable } from 'node:stream';
import {
  CreateBucketCommand,
  DeleteObjectCommand,
  GetObjectCommand,
  HeadBucketCommand,
  PutObjectCommand,
  S3Client,
} from '@aws-sdk/client-s3';
import type { BlobConfig } from './config';

/**
 * Blob storage seam: S3-compatible in production (Cloudflare R2) and locally
 * (SeaweedFS), with an in-memory adapter for tests.
 */

export type BlobBody = Uint8Array | ReadableStream<Uint8Array>;

export interface BlobObject {
  readonly body: Uint8Array | ReadableStream<Uint8Array>;
  readonly contentType?: string;
  readonly contentLength?: number;
}

export interface BlobStore {
  put(key: string, body: BlobBody, contentType?: string): Promise<void>;
  get(key: string): Promise<BlobObject>;
  delete(key: string): Promise<void>;
  /** Creates the bucket when it does not exist. */
  ensureBucket(): Promise<void>;
}

export class BlobError extends Error {
  constructor(message: string) {
    super(message);
    this.name = 'BlobError';
  }
}

export class BlobNotFoundError extends BlobError {
  constructor(key: string) {
    super(`blob: get ${key}: not found`);
    this.name = 'BlobNotFoundError';
  }
}

function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

function errorName(error: unknown): string | undefined {
  if (typeof error !== 'object' || error === null) return undefined;
  const record = error as { name?: unknown; Code?: unknown; code?: unknown };
  for (const value of [record.name, record.Code, record.code]) {
    if (typeof value === 'string') return value;
  }
  return undefined;
}

function httpStatus(error: unknown): number | undefined {
  if (typeof error !== 'object' || error === null) return undefined;
  const metadata = (error as { $metadata?: { httpStatusCode?: unknown } }).$metadata;
  return typeof metadata?.httpStatusCode === 'number' ? metadata.httpStatusCode : undefined;
}

function isNotFound(error: unknown): boolean {
  const name = errorName(error);
  return (
    name === 'NotFound' ||
    name === 'NoSuchBucket' ||
    name === 'NoSuchKey' ||
    httpStatus(error) === 404
  );
}

function isAlreadyExists(error: unknown): boolean {
  const name = errorName(error);
  return (
    name === 'BucketAlreadyOwnedByYou' ||
    name === 'BucketAlreadyExists' ||
    httpStatus(error) === 409
  );
}

/**
 * Converts BLOB_ENDPOINT to an SDK endpoint URL. A bare host is expected;
 * BLOB_USE_SSL picks the scheme. An endpoint that already carries a scheme is
 * accepted unchanged.
 */
export function blobEndpointUrl(endpoint: string, useSsl: boolean): string {
  if (/^https?:\/\//i.test(endpoint)) return endpoint;
  return `${useSsl ? 'https' : 'http'}://${endpoint}`;
}

/** S3-compatible adapter. */
export class S3BlobStore implements BlobStore {
  private readonly client: S3Client;
  private readonly bucket: string;

  constructor(config: BlobConfig, client?: S3Client) {
    if (config.endpoint === '') throw new BlobError('blob: endpoint is required');
    if (config.bucket === '') throw new BlobError('blob: bucket is required');
    this.bucket = config.bucket;
    this.client =
      client ??
      new S3Client({
        endpoint: blobEndpointUrl(config.endpoint, config.useSsl),
        region: config.region,
        forcePathStyle: !config.virtualHost,
        ...(config.accessKey === '' && config.secretKey === ''
          ? {}
          : {
              credentials: {
                accessKeyId: config.accessKey,
                secretAccessKey: config.secretKey,
              },
            }),
      });
  }

  async ensureBucket(): Promise<void> {
    try {
      await this.client.send(new HeadBucketCommand({ Bucket: this.bucket }));
      return;
    } catch (error) {
      if (!isNotFound(error)) {
        throw new BlobError(`blob: check bucket: ${errorMessage(error)}`);
      }
    }

    try {
      await this.client.send(new CreateBucketCommand({ Bucket: this.bucket }));
    } catch (error) {
      if (isAlreadyExists(error)) return;
      throw new BlobError(`blob: create bucket: ${errorMessage(error)}`);
    }
  }

  async put(key: string, body: BlobBody, contentType?: string): Promise<void> {
    try {
      const payload = body instanceof Uint8Array ? body : Readable.fromWeb(body as never);
      await this.client.send(
        new PutObjectCommand({
          Bucket: this.bucket,
          Key: key,
          Body: payload,
          ...(contentType === undefined ? {} : { ContentType: contentType }),
        }),
      );
    } catch (error) {
      throw new BlobError(`blob: put ${key}: ${errorMessage(error)}`);
    }
  }

  async get(key: string): Promise<BlobObject> {
    try {
      const response = await this.client.send(
        new GetObjectCommand({ Bucket: this.bucket, Key: key }),
      );
      if (!response.Body) throw new BlobNotFoundError(key);
      const body = response.Body.transformToWebStream() as ReadableStream<Uint8Array>;
      return {
        body,
        ...(response.ContentType === undefined ? {} : { contentType: response.ContentType }),
        ...(response.ContentLength === undefined ? {} : { contentLength: response.ContentLength }),
      };
    } catch (error) {
      if (error instanceof BlobNotFoundError) throw error;
      if (isNotFound(error)) throw new BlobNotFoundError(key);
      throw new BlobError(`blob: get ${key}: ${errorMessage(error)}`);
    }
  }

  async delete(key: string): Promise<void> {
    try {
      await this.client.send(new DeleteObjectCommand({ Bucket: this.bucket, Key: key }));
    } catch (error) {
      throw new BlobError(`blob: delete ${key}: ${errorMessage(error)}`);
    }
  }
}

/** In-memory adapter for tests and local development. */
export class MemoryBlobStore implements BlobStore {
  private readonly objects = new Map<string, { body: Buffer; contentType?: string }>();
  private bucketReady = false;

  constructor(
    private readonly initial: Record<string, { body: Uint8Array; contentType?: string }> = {},
  ) {
    for (const [key, value] of Object.entries(initial)) {
      this.objects.set(key, {
        body: Buffer.from(value.body),
        ...(value.contentType === undefined ? {} : { contentType: value.contentType }),
      });
    }
  }

  async ensureBucket(): Promise<void> {
    this.bucketReady = true;
  }

  get bucketCreated(): boolean {
    return this.bucketReady;
  }

  async put(key: string, body: BlobBody, contentType?: string): Promise<void> {
    const bytes =
      body instanceof Uint8Array
        ? Buffer.from(body)
        : Buffer.from(await new Response(body).arrayBuffer());
    this.objects.set(key, {
      body: bytes,
      ...(contentType === undefined ? {} : { contentType }),
    });
  }

  async get(key: string): Promise<BlobObject> {
    const entry = this.objects.get(key);
    if (!entry) throw new BlobNotFoundError(key);
    return {
      body: Buffer.from(entry.body),
      ...(entry.contentType === undefined ? {} : { contentType: entry.contentType }),
      contentLength: entry.body.byteLength,
    };
  }

  async delete(key: string): Promise<void> {
    this.objects.delete(key);
  }

  has(key: string): boolean {
    return this.objects.has(key);
  }

  keys(): string[] {
    return [...this.objects.keys()];
  }
}

/** Creates the S3 adapter for a config, or null when BLOB_ENDPOINT is unset. */
export function createBlobStore(config: BlobConfig): BlobStore | null {
  return config.endpoint === '' ? null : new S3BlobStore(config);
}
