/** URL encoding for the query/path strings the remote sources send. */

function escapeBangChars(value: string): string {
  return value.replace(/[!'()*]/g, (char) => `%${char.charCodeAt(0).toString(16).toUpperCase()}`);
}

/**
 * Query escaping: unreserved characters stay, space becomes `+`, and
 * `! ' ( ) *` are escaped (encodeURIComponent leaves them alone).
 */
export function queryEscape(value: string): string {
  return escapeBangChars(encodeURIComponent(value)).replace(/%20/g, '+');
}

/**
 * Path-segment escaping: encode a single path segment. The reserved characters
 * `$ & + : = @` are restored after encodeURIComponent.
 */
export function pathEscape(value: string): string {
  return escapeBangChars(encodeURIComponent(value))
    .replace(/%24/g, '$')
    .replace(/%26/g, '&')
    .replace(/%2B/g, '+')
    .replace(/%3A/g, ':')
    .replace(/%3D/g, '=')
    .replace(/%40/g, '@');
}

/**
 * Resolve a link: absolute `http...` hrefs pass through; otherwise resolve
 * against the base URL, returning the href unchanged if either URL is bad.
 */
export function resolveUrl(base: string, href: string): string {
  if (href.startsWith('http')) return href;
  try {
    return new URL(href, base).toString();
  } catch {
    return href;
  }
}
