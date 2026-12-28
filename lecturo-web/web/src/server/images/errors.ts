/** An image does not exist for this user. */
export class ImageNotFoundError extends Error {
  constructor() {
    super('crop: not found');
    this.name = 'ImageNotFoundError';
  }
}

/** The payload is not a supported image. */
export class NotAnImageError extends Error {
  constructor() {
    super('crop: not a supported image');
    this.name = 'NotAnImageError';
  }
}
