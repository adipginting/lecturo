/**
 * RFC 9562 version 7 UUIDs.
 *
 * Pinned by `spec/fixtures/uuidv7.json`.
 */

export const UUIDV7_PATTERN =
  '^[0-9a-f]{8}-[0-9a-f]{4}-7[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$';

const UUIDV7_RE = new RegExp(UUIDV7_PATTERN);

const HEX = Array.from({ length: 256 }, (_, index) => index.toString(16).padStart(2, '0'));

/**
 * Build a UUIDv7 from a Unix millisecond timestamp and 10 random bytes.
 *
 * The 48-bit big-endian timestamp occupies bytes 0..6. Bytes 6..16 take the
 * random bytes, with version nibble `7` in byte 6 and the RFC variant `10xx`
 * in byte 8.
 */
export function uuidV7FromParts(unixMillis: number | bigint, random10: Uint8Array): string {
  if (random10.length < 10) throw new RangeError('uuidV7FromParts needs 10 random bytes.');

  const millis = BigInt(Math.trunc(Number(unixMillis))) & 0xffffffffffffn;
  const bytes = new Uint8Array(16);
  for (let i = 0; i < 6; i += 1) {
    bytes[i] = Number((millis >> BigInt(8 * (5 - i))) & 0xffn);
  }
  bytes.set(random10.subarray(0, 10), 6);
  bytes[6] = (bytes[6] & 0x0f) | 0x70;
  bytes[8] = (bytes[8] & 0x3f) | 0x80;

  const hex = Array.from(bytes, (byte) => HEX[byte]).join('');
  return `${hex.slice(0, 8)}-${hex.slice(8, 12)}-${hex.slice(12, 16)}-${hex.slice(16, 20)}-${hex.slice(20)}`;
}

/** Generate a UUIDv7 for the current time with operating-system randomness. */
export function uuidV7(unixMillis: number = Date.now()): string {
  const random10 = new Uint8Array(10);
  globalThis.crypto.getRandomValues(random10);
  return uuidV7FromParts(unixMillis, random10);
}

/** Whether `value` has the RFC 9562 version 7 layout. */
export function isUuidV7(value: string): boolean {
  return UUIDV7_RE.test(value);
}

/** The 48-bit Unix millisecond timestamp encoded in a UUIDv7. */
export function uuidV7TimestampMillis(value: string): number {
  if (!isUuidV7(value)) throw new RangeError('Not a UUIDv7.');
  return Number(BigInt(`0x${value.slice(0, 8)}${value.slice(9, 13)}`));
}
