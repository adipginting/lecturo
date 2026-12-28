import type { ImageRecord, ImageRepository, LoadedImage, OpenedImage } from './repository';

/** Image use cases. */
export class ImageService {
  constructor(private readonly repo: ImageRepository) {}

  /** Sniffs and stores a crop. */
  create(userId: string, data: Uint8Array): Promise<ImageRecord> {
    return this.repo.create(userId, data);
  }

  /** Streams a stored crop. */
  open(userId: string, id: string): Promise<OpenedImage> {
    return this.repo.open(userId, id);
  }

  /** Reads a stored crop's bytes and media type, for vision request payloads. */
  load(userId: string, id: string): Promise<LoadedImage> {
    return this.repo.load(userId, id);
  }
}
