import { describe, expect, it } from 'vitest';
import { loadFixture } from '../test/fixtures';
import {
  ERROR_CODES,
  isErrorEnvelope,
  makeErrorEnvelope,
  parseErrorEnvelope,
  type ErrorEnvelope,
} from './error-envelope';

interface EnvelopeExample {
  name: string;
  status: number;
  body: ErrorEnvelope;
}

interface ErrorFixture {
  schemaVersion: number;
  shape: { error: { code: string; message: string } };
  requiredFields: string[];
  examples: EnvelopeExample[];
}

const fixture = loadFixture<ErrorFixture>('error-envelope.json');

describe('error envelope', () => {
  it('implements schema version 1 of the fixture', () => {
    expect(fixture.schemaVersion).toBe(1);
    expect(fixture.requiredFields).toEqual(['code', 'message']);
    expect(fixture.shape.error.code).toBe('string');
    expect(fixture.shape.error.message).toBe('string');
  });

  for (const example of fixture.examples) {
    it(`${example.name}: ${example.body.error.code}`, () => {
      expect(isErrorEnvelope(example.body)).toBe(true);
      expect(parseErrorEnvelope(example.body)).toEqual(example.body);
      expect(makeErrorEnvelope(example.body.error.code, example.body.error.message)).toEqual(
        example.body,
      );
    });
  }

  it('rejects values that are not the canonical envelope', () => {
    expect(isErrorEnvelope(null)).toBe(false);
    expect(isErrorEnvelope('error')).toBe(false);
    expect(isErrorEnvelope({})).toBe(false);
    expect(isErrorEnvelope({ error: null })).toBe(false);
    expect(isErrorEnvelope({ error: { code: 'not_found' } })).toBe(false);
    expect(isErrorEnvelope({ error: { code: '', message: 'Empty code.' } })).toBe(false);
    expect(isErrorEnvelope({ error: { code: 404, message: 'Wrong type.' } })).toBe(false);
    expect(parseErrorEnvelope({ error: { message: 'No code.' } })).toBeNull();
  });

  it('names the stable snake_case codes', () => {
    expect(ERROR_CODES.invalidPayload).toBe('invalid_payload');
    expect(ERROR_CODES.unauthorized).toBe('unauthorized');
    expect(ERROR_CODES.notFound).toBe('not_found');
    expect(ERROR_CODES.quotaExceeded).toBe('quota_exceeded');
    expect(ERROR_CODES.upstreamFailed).toBe('upstream_failed');
  });
});
