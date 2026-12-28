/** A document does not exist for this user. */
export class DocumentNotFoundError extends Error {
  constructor() {
    super('library: not found');
    this.name = 'DocumentNotFoundError';
  }
}

/**
 * The payload is neither a PDF nor an EPUB.
 * `title` carries the download's inferred title through `fetchDocument`, so
 * the HTTP layer can refuse a downloaded page by name.
 */
export class NotABookError extends Error {
  readonly title: string | undefined;

  constructor(title?: string) {
    super('library: not a PDF or EPUB');
    this.name = 'NotABookError';
    this.title = title;
  }
}

/** A remote download exceeded the payload cap. */
export class DownloadTooLargeError extends Error {
  constructor() {
    super('download is too large');
    this.name = 'DownloadTooLargeError';
  }
}
