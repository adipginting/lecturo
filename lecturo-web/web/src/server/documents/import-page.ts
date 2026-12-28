/**
 * HTML "download page" parsing: a meta refresh wins over a direct link to a
 * .pdf/.epub, and relative references resolve against the page's URL.
 */

const META_REFRESH_PATTERN =
  /<meta[^>]+http-equiv=["']?refresh["']?[^>]*content=["'][^"']*url=([^"'\s>]+)/is;
const BOOK_LINK_PATTERN = /<a[^>]+href=["']([^"']+\.(?:pdf|epub)(?:\?[^"']*)?)["']/is;

/** Resolves a reference against a base URL; empty when it cannot be parsed. */
export function resolveRef(base: URL | string, href: string): string {
  try {
    return new URL(href, base).toString();
  } catch {
    return '';
  }
}

/** Finds where an HTML page points for its download, if it does. */
export function nextDownloadUrl(body: Uint8Array | string, from: URL | string): string {
  const html = typeof body === 'string' ? body : new TextDecoder('utf-8').decode(body);
  const meta = META_REFRESH_PATTERN.exec(html);
  if (meta?.[1]) return resolveRef(from, meta[1].trim());
  const link = BOOK_LINK_PATTERN.exec(html);
  if (link?.[1]) return resolveRef(from, link[1].trim());
  return '';
}
