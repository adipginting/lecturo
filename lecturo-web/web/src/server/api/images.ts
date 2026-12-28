import { MAX_IMAGE_BYTES } from '../images/detect';
import { ImageNotFoundError, NotAnImageError } from '../images/errors';
import { createImageRepository, type ImageRecord } from '../images/repository';
import { ImageService } from '../images/service';
import { readFormFile } from '../documents/upload';
import { errorCodes, HttpError, jsonResponse, requireBlob, requirePool } from './http';
import type { ApiRoute, RequestContext } from './types';

interface ImageResponse {
  readonly id: string;
  readonly contentType: string;
  readonly byteSize: number;
  readonly createdAt: string;
}

function toImageResponse(image: ImageRecord): ImageResponse {
  return {
    id: image.id,
    contentType: image.contentType,
    byteSize: image.byteSize,
    createdAt: image.createdAt,
  };
}

function requireUserId(rc: RequestContext): string {
  if (!rc.user) throw new HttpError(401, errorCodes.unauthorized, 'You are not signed in.');
  return rc.user.id;
}

function imageService(rc: RequestContext): ImageService {
  const pool = requirePool(rc.ctx);
  const blob = requireBlob(rc.ctx);
  return new ImageService(createImageRepository(pool, blob));
}

async function uploadImage(rc: RequestContext): Promise<Response> {
  const userId = requireUserId(rc);
  const service = imageService(rc);

  const upload = await readFormFile(rc.request, {
    maxBytes: MAX_IMAGE_BYTES,
    tooLargeMessage: 'That image is too large (the limit is 12 MiB).',
    missingFileMessage: 'Attach an image under the `file` field.',
    readFileMessage: 'Could not read the image.',
  });

  try {
    const image = await service.create(userId, upload.data);
    return jsonResponse(toImageResponse(image), 201);
  } catch (error) {
    if (error instanceof NotAnImageError) {
      throw new HttpError(
        415,
        errorCodes.notAnImage,
        'Only PNG, JPEG, GIF and WEBP images are supported.',
      );
    }
    console.error('uploadImage:', error);
    throw new HttpError(500, errorCodes.internalError, 'Could not store the image.');
  }
}

async function getImage(rc: RequestContext): Promise<Response> {
  const userId = requireUserId(rc);
  const service = imageService(rc);
  try {
    const image = await service.open(userId, rc.params['id'] ?? '');
    return new Response(image.body as BodyInit, {
      status: 200,
      headers: {
        'Content-Type': image.contentType,
        'Cache-Control': 'private, max-age=3600',
      },
    });
  } catch (error) {
    if (error instanceof ImageNotFoundError) {
      throw new HttpError(404, errorCodes.notFound, 'That image does not exist.');
    }
    console.error('getImage:', error);
    throw new HttpError(502, errorCodes.upstreamFailed, 'Could not read the image.');
  }
}

/**
 * Image routes:
 * - POST /api/v1/images      (multipart `file`, PNG/JPEG/GIF/WEBP up to 12 MiB)
 * - GET  /api/v1/images/:id  (streamed bytes)
 */
export const routes: ApiRoute[] = [
  { method: 'POST', pattern: '/api/v1/images', auth: 'csrf', handler: uploadImage },
  { method: 'GET', pattern: '/api/v1/images/:id', auth: 'user', handler: getImage },
];
