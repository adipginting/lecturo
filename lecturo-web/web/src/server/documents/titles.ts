/**
 * Document title inference:
 * `titleFromFilename` (basename + strip extension + trim),
 * `titleFromURL` (Content-Disposition filename, then URL path), plus the
 * small slice of `mime.ParseMediaType` needed for the filename parameter.
 */

/** POSIX basename. */
export function baseName(path: string): string {
  if (path === '') return '.';
  let end = path.length;
  while (end > 0 && path[end - 1] === '/') end -= 1;
  if (end === 0) return '/';
  const trimmed = path.slice(0, end);
  const slash = trimmed.lastIndexOf('/');
  return slash < 0 ? trimmed : trimmed.slice(slash + 1);
}

/** POSIX extension. */
export function extensionOf(path: string): string {
  for (let index = path.length - 1; index >= 0 && path[index] !== '/'; index -= 1) {
    if (path[index] === '.') return path.slice(index);
  }
  return '';
}

/** `titleFromFilename`: the final path element without its extension, trimmed. */
export function titleFromFilename(name: string): string {
  const base = baseName(name);
  const extension = extensionOf(base);
  const withoutExtension =
    extension !== '' && base.endsWith(extension)
      ? base.slice(0, base.length - extension.length)
      : base;
  return withoutExtension.trim();
}

function splitHeaderParameters(header: string): string[] | null {
  const parts: string[] = [];
  let current = '';
  let quoted = false;
  let escaped = false;
  for (const character of header) {
    if (escaped) {
      current += character;
      escaped = false;
      continue;
    }
    if (quoted && character === '\\') {
      current += character;
      escaped = true;
      continue;
    }
    if (character === '"') {
      quoted = !quoted;
      current += character;
      continue;
    }
    if (character === ';' && !quoted) {
      parts.push(current);
      current = '';
      continue;
    }
    current += character;
  }
  if (quoted || escaped) return null;
  parts.push(current);
  return parts;
}

function unquoteParameterValue(raw: string): string | null {
  const value = raw.trim();
  if (value.startsWith('"')) {
    if (!value.endsWith('"') || value.length < 2) return null;
    let output = '';
    for (let index = 1; index < value.length - 1; index += 1) {
      const character = value[index] as string;
      if (character === '\\') {
        index += 1;
        if (index >= value.length - 1) return null;
        output += value[index] as string;
      } else if (character === '"') {
        return null;
      } else {
        output += character;
      }
    }
    return output;
  }
  if (value === '' || /[\s"]/.test(value)) return null;
  return value;
}

function decodeRfc2231(value: string): string {
  const match = /^([^']*)'[^']*'(.*)$/.exec(value);
  const encoded = match ? (match[2] ?? value) : value;
  try {
    return decodeURIComponent(encoded);
  } catch {
    return encoded;
  }
}

const TOKEN = /^[!#$%&'*+.^_`|~0-9A-Za-z-]+$/;

function validMediaType(mediaType: string): boolean {
  if (mediaType === '') return false;
  const parts = mediaType.split('/');
  if (parts.length > 2) return false;
  return parts.every((part) => TOKEN.test(part));
}

/**
 * The `filename` parameter of a Content-Disposition header, or null when the
 * header cannot be parsed (quoted strings, escapes, RFC 2231 `filename*`).
 */
export function mediaTypeFilename(header: string): string | null {
  const parts = splitHeaderParameters(header);
  if (parts === null || parts.length === 0) return null;
  const mediaType = (parts[0] ?? '').trim().toLowerCase();
  if (!validMediaType(mediaType)) return null;
  let filename: string | null = null;
  let extended: string | null = null;
  const seen = new Set<string>();
  for (const part of parts.slice(1)) {
    if (part.trim() === '') continue;
    const equals = part.indexOf('=');
    if (equals < 0) return null;
    const name = part.slice(0, equals).trim().toLowerCase();
    if (name === '' || !TOKEN.test(name) || seen.has(name)) return null;
    seen.add(name);
    const value = unquoteParameterValue(part.slice(equals + 1));
    if (value === null) return null;
    if (name === 'filename') filename = value;
    else if (name === 'filename*') extended = decodeRfc2231(value);
  }
  return extended ?? filename;
}

function decodedPath(target: URL): string {
  try {
    return decodeURIComponent(target.pathname);
  } catch {
    return target.pathname;
  }
}

/** `titleFromURL`: Content-Disposition filename first, then the URL path. */
export function titleFromUrl(target: URL, contentDisposition: string): string {
  if (contentDisposition !== '') {
    const filename = mediaTypeFilename(contentDisposition);
    if (filename !== null && filename !== '') {
      const title = titleFromFilename(filename);
      if (title !== '') return title;
    }
  }
  const path = decodedPath(target);
  // WHATWG URL always reports "/" for a bare origin, which should fall through
  // to "Untitled".
  if (path !== '' && path !== '/') {
    const title = titleFromFilename(path);
    if (title !== '') return title;
  }
  return 'Untitled';
}
