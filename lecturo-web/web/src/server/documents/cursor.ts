/**
 * Opaque pagination cursor for the document library:
 *
 *   base64.RawURLEncoding( RFC3339Nano(updatedAt) + "|" + id )
 *
 * The timestamp is kept as text all the way to Postgres so its microsecond
 * precision survives (a JS Date only has millisecond precision).
 */

const RFC3339_NANO =
  /^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2}):(\d{2})(?:\.(\d{1,9}))?(Z|[+-]\d{2}:\d{2})$/;
const BASE64URL = /^[A-Za-z0-9_-]+$/;

export interface DocumentCursor {
  readonly updatedAt: string;
  readonly id: string;
}

function daysInMonth(year: number, month: number): number {
  switch (month) {
    case 2:
      return (year % 4 === 0 && year % 100 !== 0) || year % 400 === 0 ? 29 : 28;
    case 4:
    case 6:
    case 9:
    case 11:
      return 30;
    default:
      return 31;
  }
}

/** RFC 3339 nanosecond timestamp validity, without normalizing. */
export function isRfc3339Nano(value: string): boolean {
  const match = RFC3339_NANO.exec(value);
  if (!match) return false;
  const year = Number(match[1]);
  const month = Number(match[2]);
  const day = Number(match[3]);
  const hour = Number(match[4]);
  const minute = Number(match[5]);
  const second = Number(match[6]);
  if (month < 1 || month > 12) return false;
  if (day < 1 || day > daysInMonth(year, month)) return false;
  if (hour > 23 || minute > 59 || second > 59) return false;
  const zone = match[8];
  if (zone !== undefined && zone !== 'Z') {
    const zoneHour = Number(zone.slice(1, 3));
    const zoneMinute = Number(zone.slice(4, 6));
    if (zoneHour > 23 || zoneMinute > 59) return false;
  }
  return true;
}

/** Formats a Date as RFC 3339 UTC, trimming trailing fractional zeros (`...000Z` -> `...Z`). */
export function rfc3339NanoFromDate(value: Date): string {
  return value.toISOString().replace(/\.(\d{3})Z$/, (_whole, fraction: string) => {
    const trimmed = fraction.replace(/0+$/, '');
    return trimmed === '' ? 'Z' : `.${trimmed}Z`;
  });
}

export function encodeDocumentCursor(updatedAt: Date | string, id: string): string {
  const timestamp = typeof updatedAt === 'string' ? updatedAt : rfc3339NanoFromDate(updatedAt);
  return Buffer.from(`${timestamp}|${id}`, 'utf8').toString('base64url');
}

/** Throws `library: bad cursor` when the cursor is not one we minted. */
export function decodeDocumentCursor(cursor: string): DocumentCursor {
  const bad = (): Error => new Error('library: bad cursor');
  if (!BASE64URL.test(cursor) || cursor.length % 4 === 1) throw bad();
  const raw = Buffer.from(cursor, 'base64url').toString('utf8');
  const separator = raw.indexOf('|');
  if (separator < 0) throw bad();
  const updatedAt = raw.slice(0, separator);
  const id = raw.slice(separator + 1);
  if (!isRfc3339Nano(updatedAt)) throw bad();
  return { updatedAt, id };
}
