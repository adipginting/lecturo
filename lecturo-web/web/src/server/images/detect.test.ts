// @vitest-environment node
import { describe, expect, it } from 'vitest';
import { detectImageContentType, imageExtension } from './detect';

const PNG = new Uint8Array([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0]);
const JPEG = new Uint8Array([0xff, 0xd8, 0xff, 0xe0]);
const GIF87 = new TextEncoder().encode('GIF87a....');
const GIF89 = new TextEncoder().encode('GIF89a....');
const WEBP = new Uint8Array([
  ...new TextEncoder().encode('RIFF'),
  0,
  0,
  0,
  0,
  ...new TextEncoder().encode('WEBP'),
]);

describe('detectImageContentType', () => {
  it('recognises PNG, JPEG, GIF87a, GIF89a and WEBP', () => {
    expect(detectImageContentType(PNG)).toBe('image/png');
    expect(detectImageContentType(JPEG)).toBe('image/jpeg');
    expect(detectImageContentType(GIF87)).toBe('image/gif');
    expect(detectImageContentType(GIF89)).toBe('image/gif');
    expect(detectImageContentType(WEBP)).toBe('image/webp');
  });

  it('rejects unknown and truncated payloads', () => {
    expect(detectImageContentType(new TextEncoder().encode('just some text'))).toBe('');
    expect(detectImageContentType(PNG.subarray(0, 7))).toBe('');
    expect(detectImageContentType(JPEG.subarray(0, 2))).toBe('');
    expect(detectImageContentType(new TextEncoder().encode('RIFF....WAVE'))).toBe('');
    expect(detectImageContentType(new Uint8Array())).toBe('');
  });

  it('maps content types to blob extensions', () => {
    expect(imageExtension('image/png')).toBe('png');
    expect(imageExtension('image/jpeg')).toBe('jpg');
    expect(imageExtension('image/gif')).toBe('gif');
    expect(imageExtension('image/webp')).toBe('webp');
    expect(imageExtension('application/octet-stream')).toBe('bin');
  });
});
