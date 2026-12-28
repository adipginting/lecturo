import type {
  CreateDocumentInput,
  DocumentPage,
  DocumentRecord,
  DocumentRepository,
  OpenedDocument,
} from './repository';

/** Document use cases. */
export class DocumentService {
  constructor(private readonly repo: DocumentRepository) {}

  /** Returns a page of the user's documents, newest first. */
  list(userId: string, limit: number, cursor: string): Promise<DocumentPage> {
    return this.repo.list(userId, limit, cursor);
  }

  /** Sniffs the payload and stores it, refusing anything not a book. */
  create(input: CreateDocumentInput): Promise<DocumentRecord> {
    return this.repo.create(input);
  }

  /** Loads one document. */
  get(userId: string, id: string): Promise<DocumentRecord> {
    return this.repo.get(userId, id);
  }

  /** Streams a document's stored bytes. */
  open(userId: string, id: string): Promise<OpenedDocument> {
    return this.repo.open(userId, id);
  }

  /** Stores the reader's opaque locator. */
  updatePosition(userId: string, id: string, locator: string): Promise<void> {
    return this.repo.updatePosition(userId, id, locator);
  }

  /** Removes a document row and its bytes. */
  delete(userId: string, id: string): Promise<void> {
    return this.repo.delete(userId, id);
  }

  /** Maps each remote id that already has a local document to its local id. */
  downloadedIds(
    userId: string,
    source: string,
    remoteIds: readonly string[],
  ): Promise<Map<string, string>> {
    return this.repo.downloadedIds(userId, source, remoteIds);
  }
}
