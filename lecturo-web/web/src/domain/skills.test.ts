import { describe, expect, it } from 'vitest';
import { loadFixture } from '../test/fixtures';
import {
  DEFAULT_SCOPE,
  DEFAULT_TRIGGER,
  MANIFEST_TEMPLATE_KEY,
  REQUIRED_FIELDS,
  SCOPES,
  STARTER_OUTCOME,
  STARTER_SKILLS,
  TRIGGERS,
  parseSkillManifest,
  parseSkillScope,
  parseSkillTrigger,
  type SkillManifest,
} from './skills';

interface ManifestCase {
  name: string;
  input: unknown;
  expected: SkillManifest | null;
}

interface SkillsFixture {
  schemaVersion: number;
  rules: {
    requiredFields: string[];
    trimmedFields: string[];
    defaults: {
      description: string;
      author: null;
      version: string;
      scope: string;
      trigger: string;
      price: null;
    };
    scopes: string[];
    triggers: string[];
    manifestTemplateKey: string;
    starterOutcome: string;
  };
  starterSkills: SkillManifest[];
  manifestCases: ManifestCase[];
}

const fixture = loadFixture<SkillsFixture>('skills.json');

describe('skill manifests', () => {
  it('implements schema version 1 of the fixture', () => {
    expect(fixture.schemaVersion).toBe(1);
  });

  it('keeps its rule constants in step with the fixture', () => {
    expect(Array.from(REQUIRED_FIELDS)).toEqual(fixture.rules.requiredFields);
    expect(Array.from(SCOPES)).toEqual(fixture.rules.scopes);
    expect(Array.from(TRIGGERS)).toEqual(fixture.rules.triggers);
    expect(DEFAULT_SCOPE).toBe(fixture.rules.defaults.scope);
    expect(DEFAULT_TRIGGER).toBe(fixture.rules.defaults.trigger);
    expect(MANIFEST_TEMPLATE_KEY).toBe(fixture.rules.manifestTemplateKey);
    expect(STARTER_OUTCOME).toBe(fixture.rules.starterOutcome);
    expect(STARTER_SKILLS).toEqual(fixture.starterSkills);
  });

  for (const testCase of fixture.manifestCases) {
    it(testCase.name, () => {
      expect(parseSkillManifest(testCase.input)).toEqual(testCase.expected);
    });
  }

  it('normalizes scope and trigger case-insensitively', () => {
    expect(parseSkillScope(' Message ')).toBe('message');
    expect(parseSkillScope('Conversation')).toBe('conversation');
    expect(parseSkillScope('chapter')).toBe('book');
    expect(parseSkillTrigger(' ON-SAVE ')).toBe('on-save');
    expect(parseSkillTrigger('auto')).toBe('manual');
  });

  it('rejects non-object and non-string manifests', () => {
    expect(parseSkillManifest(null)).toBeNull();
    expect(parseSkillManifest('id')).toBeNull();
    expect(parseSkillManifest([])).toBeNull();
    expect(parseSkillManifest({ id: 1, name: 'X', template: 'Hi' })).toBeNull();
    expect(parseSkillManifest({ id: 'x', name: 'X', template: 'Hi', scope: 3 })).toBeNull();
  });
});
