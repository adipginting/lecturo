/** The upload/download cap (256 MiB). */
export const MAX_DOCUMENT_BYTES = 256 << 20;

/** Content type for a stored document format. */
export function contentTypeForDocumentFormat(format: string): string {
  switch (format) {
    case 'pdf':
      return 'application/pdf';
    case 'epub':
      return 'application/epub+zip';
    default:
      return 'application/octet-stream';
  }
}
