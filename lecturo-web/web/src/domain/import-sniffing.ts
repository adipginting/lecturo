/**
 * PDF/EPUB byte sniffing and web-page detection.
 *
 * Pinned by `spec/fixtures/import-sniffing.json` and the sample files in
 * `spec/fixtures/files/`.
 */

const PDF_MAGIC = [0x25, 0x50, 0x44, 0x46, 0x2d] as const;
const EPUB_MIMETYPE = new TextEncoder().encode('application/epub+zip');
const EPUB_CONTAINER = 'META-INF/container.xml';

/** What a byte header alone can prove: a PDF, or that the bytes are a ZIP container. */
export type HeaderFormat = 'pdf' | 'zip';

export interface HeaderSniff {
  readonly format: HeaderFormat | null;
  readonly webPage: boolean;
}

/** The book format a complete file is. */
export type ImportFormat = 'pdf' | 'epub';

function startsWithBytes(bytes: Uint8Array, prefix: Uint8Array | readonly number[]): boolean {
  if (bytes.length < prefix.length) return false;
  for (let i = 0; i < prefix.length; i += 1) {
    if (bytes[i] !== prefix[i]) return false;
  }
  return true;
}

export function isPdf(bytes: Uint8Array): boolean {
  return startsWithBytes(bytes, PDF_MAGIC);
}

/** A ZIP local-file, empty-archive, or spanned header. */
export function isZip(bytes: Uint8Array): boolean {
  return (
    startsWithBytes(bytes, [0x50, 0x4b, 0x03, 0x04]) ||
    startsWithBytes(bytes, [0x50, 0x4b, 0x05, 0x06]) ||
    startsWithBytes(bytes, [0x50, 0x4b, 0x07, 0x08])
  );
}

/**
 * Whether the bytes look like an HTML/XML web page.
 *
 * An optional UTF-8 BOM and leading whitespace are trimmed, then the lowercase
 * header must start with `<!doctype html`, `<html`, or `<?xml` and contain
 * `<html`.
 */
export function isWebPage(bytes: Uint8Array): boolean {
  const text = new TextDecoder('utf-8', { ignoreBOM: true }).decode(bytes);
  let trimmed = text.trimStart();
  if (trimmed.startsWith('\uFEFF')) trimmed = trimmed.slice(1).trimStart();
  const lowercase = trimmed.toLowerCase();
  return (
    lowercase.startsWith('<!doctype html') ||
    lowercase.startsWith('<html') ||
    (lowercase.startsWith('<?xml') && lowercase.includes('<html'))
  );
}

/** Header probe: prove PDF, identify a ZIP container, and detect a web page. */
export function sniffHeader(bytes: Uint8Array): HeaderSniff {
  const format: HeaderFormat | null = isPdf(bytes) ? 'pdf' : isZip(bytes) ? 'zip' : null;
  return { format, webPage: isWebPage(bytes) };
}

interface ZipEntry {
  readonly name: string;
  readonly compressionMethod: number;
  readonly compressedSize: number;
  readonly localHeaderOffset: number;
}

function u16(bytes: Uint8Array, offset: number): number {
  return bytes[offset] | (bytes[offset + 1] << 8);
}

function u32(bytes: Uint8Array, offset: number): number {
  return (
    (bytes[offset] |
      (bytes[offset + 1] << 8) |
      (bytes[offset + 2] << 16) |
      (bytes[offset + 3] << 24)) >>>
    0
  );
}

function readZipEntries(bytes: Uint8Array): ZipEntry[] | null {
  const minimumEocd = 22;
  if (bytes.length < minimumEocd) return null;

  let eocd = -1;
  const stop = Math.max(0, bytes.length - (0xffff + minimumEocd));
  for (let i = bytes.length - minimumEocd; i >= stop; i -= 1) {
    if (u32(bytes, i) === 0x06054b50) {
      eocd = i;
      break;
    }
  }
  if (eocd < 0) return null;

  const count = u16(bytes, eocd + 10);
  const directoryOffset = u32(bytes, eocd + 16);
  const entries: ZipEntry[] = [];
  let cursor = directoryOffset;

  for (let index = 0; index < count; index += 1) {
    if (cursor + 46 > bytes.length || u32(bytes, cursor) !== 0x02014b50) return null;
    const compressionMethod = u16(bytes, cursor + 10);
    const compressedSize = u32(bytes, cursor + 20);
    const nameLength = u16(bytes, cursor + 28);
    const extraLength = u16(bytes, cursor + 30);
    const commentLength = u16(bytes, cursor + 32);
    const localHeaderOffset = u32(bytes, cursor + 42);
    if (cursor + 46 + nameLength > bytes.length) return null;
    const name = new TextDecoder('utf-8').decode(
      bytes.subarray(cursor + 46, cursor + 46 + nameLength),
    );
    entries.push({ name, compressionMethod, compressedSize, localHeaderOffset });
    cursor += 46 + nameLength + extraLength + commentLength;
  }
  return entries;
}

async function readZipEntry(bytes: Uint8Array, entry: ZipEntry): Promise<Uint8Array | null> {
  const header = entry.localHeaderOffset;
  if (header + 30 > bytes.length || u32(bytes, header) !== 0x04034b50) return null;
  const nameLength = u16(bytes, header + 26);
  const extraLength = u16(bytes, header + 28);
  const start = header + 30 + nameLength + extraLength;
  const end = start + entry.compressedSize;
  if (end > bytes.length) return null;
  const compressed = bytes.subarray(start, end);

  if (entry.compressionMethod === 0) return compressed;
  if (entry.compressionMethod !== 8) return null;

  try {
    const stream = new Blob([compressed as BlobPart])
      .stream()
      .pipeThrough(new DecompressionStream('deflate-raw'));
    return new Uint8Array(await new Response(stream).arrayBuffer());
  } catch {
    return null;
  }
}

/** Whether `bytes` is a ZIP archive with a valid EPUB `mimetype` or container entry. */
export async function isEpub(bytes: Uint8Array): Promise<boolean> {
  if (!isZip(bytes)) return false;
  const entries = readZipEntries(bytes);
  if (!entries) return false;
  if (entries.some((entry) => entry.name === EPUB_CONTAINER)) return true;

  const mimetype = entries.find((entry) => entry.name === 'mimetype');
  if (!mimetype) return false;
  const contents = await readZipEntry(bytes, mimetype);
  return contents !== null && startsWithBytes(contents, EPUB_MIMETYPE);
}

/** The import format of a complete file, or `null` when it is neither a PDF nor an EPUB. */
export async function detectImportFormat(bytes: Uint8Array): Promise<ImportFormat | null> {
  if (isPdf(bytes)) return 'pdf';
  return (await isEpub(bytes)) ? 'epub' : null;
}
