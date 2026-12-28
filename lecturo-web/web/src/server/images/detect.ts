/** The image upload cap (12 MiB). */
export const MAX_IMAGE_BYTES = 12 << 20;

/** The image loader reads at most this much (20 MiB). */
export const IMAGE_LOAD_LIMIT = 20 << 20;

export type ImageContentType = 'image/png' | 'image/jpeg' | 'image/gif' | 'image/webp';

const PNG_MAGIC = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a] as const;

function startsWithBytes(data: Uint8Array, prefix: ArrayLike<number>): boolean {
  if (data.length < prefix.length) return false;
  for (let index = 0; index < prefix.length; index += 1) {
    if (data[index] !== prefix[index]) return false;
  }
  return true;
}

function startsWithText(data: Uint8Array, text: string): boolean {
  const prefix = new TextEncoder().encode(text);
  return startsWithBytes(data, prefix);
}

/** Reports the content type of a supported image, or ''. */
export function detectImageContentType(data: Uint8Array): ImageContentType | '' {
  if (startsWithBytes(data, PNG_MAGIC)) return 'image/png';
  if (data.length >= 3 && data[0] === 0xff && data[1] === 0xd8 && data[2] === 0xff) {
    return 'image/jpeg';
  }
  if (data.length >= 6 && (startsWithText(data, 'GIF87a') || startsWithText(data, 'GIF89a'))) {
    return 'image/gif';
  }
  if (
    data.length >= 12 &&
    startsWithText(data, 'RIFF') &&
    startsWithText(data.subarray(8), 'WEBP')
  ) {
    return 'image/webp';
  }
  return '';
}

/** The blob-key extension for a content type. */
export function imageExtension(contentType: string): string {
  switch (contentType) {
    case 'image/png':
      return 'png';
    case 'image/jpeg':
      return 'jpg';
    case 'image/gif':
      return 'gif';
    case 'image/webp':
      return 'webp';
    default:
      return 'bin';
  }
}
