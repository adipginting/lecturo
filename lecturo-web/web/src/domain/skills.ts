/**
 * Skill manifests, canonical defaults, and the starter skills.
 *
 * Pinned by `spec/fixtures/skills.json`.
 */

export const REQUIRED_FIELDS = ['id', 'name', 'template'] as const;
export const TRIMMED_FIELDS = [
  'id',
  'name',
  'description',
  'author',
  'version',
  'scope',
  'trigger',
  'template',
  'price',
] as const;
export const SCOPES = ['message', 'conversation', 'book'] as const;
export const TRIGGERS = ['manual', 'on-save'] as const;
export const MANIFEST_TEMPLATE_KEY = 'template';
export const STARTER_OUTCOME = 'insight';
export const DEFAULT_SCOPE = 'book';
export const DEFAULT_TRIGGER = 'manual';

export type SkillScope = (typeof SCOPES)[number];
export type SkillTrigger = (typeof TRIGGERS)[number];

export interface SkillManifest {
  readonly id: string;
  readonly name: string;
  readonly description: string;
  readonly author: string | null;
  readonly version: string;
  readonly scope: SkillScope;
  readonly trigger: SkillTrigger;
  readonly template: string;
  readonly price: string | null;
}

/**
 * `message` and `conversation` are accepted case-insensitively after trimming;
 * anything else becomes `book`.
 */
export function parseSkillScope(input: string): SkillScope {
  switch (input.trim().toLowerCase()) {
    case 'message':
      return 'message';
    case 'conversation':
      return 'conversation';
    default:
      return 'book';
  }
}

/** `on-save` is accepted case-insensitively after trimming; anything else becomes `manual`. */
export function parseSkillTrigger(input: string): SkillTrigger {
  return input.trim().toLowerCase() === 'on-save' ? 'on-save' : 'manual';
}

function isObject(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function requiredTrimmed(object: Record<string, unknown>, field: string): string | null {
  const value = object[field];
  if (typeof value !== 'string') return null;
  const trimmed = value.trim();
  return trimmed.length > 0 ? trimmed : null;
}

/** Missing or `null` is `null`, a string is trimmed, any other JSON type is invalid. */
function optionalTrimmed(
  object: Record<string, unknown>,
  field: string,
): { readonly ok: boolean; readonly value: string | null } {
  if (!(field in object) || object[field] === null) return { ok: true, value: null };
  const value = object[field];
  if (typeof value !== 'string') return { ok: false, value: null };
  return { ok: true, value: value.trim() };
}

/**
 * Parse a skill manifest JSON object into its canonical form.
 *
 * Required fields (`id`, `name`, `template`) must be non-blank strings after
 * trimming. Missing or unknown scope becomes `book`; missing or unknown
 * trigger becomes `manual`. Returns `null` when the input is not an object or
 * a required field is missing/blank.
 */
export function parseSkillManifest(input: unknown): SkillManifest | null {
  if (!isObject(input)) return null;

  const id = requiredTrimmed(input, 'id');
  const name = requiredTrimmed(input, 'name');
  const template = requiredTrimmed(input, 'template');
  if (id === null || name === null || template === null) return null;

  const description = optionalTrimmed(input, 'description');
  const author = optionalTrimmed(input, 'author');
  const version = optionalTrimmed(input, 'version');
  const scope = optionalTrimmed(input, 'scope');
  const trigger = optionalTrimmed(input, 'trigger');
  const price = optionalTrimmed(input, 'price');
  if (!description.ok || !author.ok || !version.ok || !scope.ok || !trigger.ok || !price.ok) {
    return null;
  }

  return {
    id,
    name,
    description: description.value ?? '',
    author: author.value,
    version: version.value ?? '',
    scope: parseSkillScope(scope.value ?? ''),
    trigger: parseSkillTrigger(trigger.value ?? ''),
    template,
    price: price.value,
  };
}

/** The starter skills every installation begins with. */
export const STARTER_SKILLS: readonly SkillManifest[] = [
  {
    id: 'starter.summary',
    name: 'Summarise this book',
    description: 'A short summary of the text you are reading.',
    author: 'Lecturo',
    version: '1',
    scope: 'book',
    trigger: 'manual',
    template:
      'Summarise the following text in a few plain paragraphs. Say what it is about and what matters in it.\n\n{{book}}',
    price: null,
  },
  {
    id: 'starter.notes',
    name: 'Study notes',
    description: 'Turn the text into notes worth revising from.',
    author: 'Lecturo',
    version: '1',
    scope: 'book',
    trigger: 'manual',
    template:
      "Turn the following text into study notes: short headed sections, then bullets of the points a reader should remember. Keep the author's meaning, drop the filler.\n\n{{book}}",
    price: null,
  },
  {
    id: 'starter.explain',
    name: 'Explain the passage',
    description: 'Explain a selected passage in plain language.',
    author: 'Lecturo',
    version: '1',
    scope: 'message',
    trigger: 'manual',
    template:
      'Explain the following passage in plain language, assuming the reader is new to the subject. Then say why it matters in the text around it.\n\n{{excerpt}}',
    price: null,
  },
];
