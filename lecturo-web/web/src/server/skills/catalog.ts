import { parseSkillManifest } from '../../domain/skills';
import type { RemoteSkill } from './types';

const INVALID = Symbol('invalid');

function isObject(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

/** Every manifest field is a string; other JSON types (except null) fail the entry. */
function stringField(record: Record<string, unknown>, name: string): string | typeof INVALID {
  const raw = record[name];
  if (raw === undefined || raw === null) return '';
  if (typeof raw === 'string') return raw;
  return INVALID;
}

/**
 * Applies the canonical skill-manifest rules (shared with `src/domain/skills`):
 * required id, name and template (the legacy `prompt` key is still read as a
 * fallback), trimmed metadata, canonical scope/trigger defaults.
 */
export function parseCatalogEntry(entry: unknown): RemoteSkill | null {
  if (!isObject(entry)) return null;

  const templateRaw = stringField(entry, 'template');
  const promptRaw = stringField(entry, 'prompt');
  if (templateRaw === INVALID || promptRaw === INVALID) return null;

  let template = templateRaw.trim();
  if (template === '') template = promptRaw.trim();
  if (template === '') return null;

  const manifest = parseSkillManifest({ ...entry, template });
  if (!manifest) return null;
  return {
    skillId: manifest.id,
    name: manifest.name,
    description: manifest.description,
    author: manifest.author ?? '',
    version: manifest.version,
    scope: manifest.scope,
    trigger: manifest.trigger,
    prompt: manifest.template,
    price: manifest.price ?? '',
  };
}

/**
 * Parses a marketplace JSON document: either a `{"skills":[…]}` envelope or a
 * bare array. Entries without an id, name or template are dropped. Throws when
 * the document itself is not valid JSON or has the wrong top-level shape.
 */
export function parseCatalog(text: string): RemoteSkill[] {
  let root: unknown;
  try {
    root = JSON.parse(text) as unknown;
  } catch (error) {
    throw new Error(`skills: parse catalog: ${errorMessage(error)}`, { cause: error });
  }

  let entries: unknown[];
  if (Array.isArray(root)) {
    entries = root;
  } else if (root === null) {
    entries = [];
  } else if (isObject(root)) {
    const skills = root['skills'];
    if (skills === undefined || skills === null) {
      entries = [];
    } else if (Array.isArray(skills)) {
      entries = skills;
    } else {
      throw new Error('skills: parse catalog: "skills" must be an array');
    }
  } else {
    throw new Error('skills: parse catalog: expected an object or an array');
  }

  const out: RemoteSkill[] = [];
  for (const entry of entries) {
    const skill = parseCatalogEntry(entry);
    if (skill) out.push(skill);
  }
  return out;
}

export interface SkillCatalog {
  fetch(marketplaceUrl: string): Promise<RemoteSkill[]>;
}

export interface HttpSkillCatalogOptions {
  readonly fetchImpl?: typeof fetch;
  readonly timeoutMs?: number;
}

/** Fetches and parses a skills marketplace JSON over HTTP. */
export class HttpSkillCatalog implements SkillCatalog {
  private readonly fetchImpl: typeof fetch;
  private readonly timeoutMs: number;

  constructor(options: HttpSkillCatalogOptions = {}) {
    this.fetchImpl = options.fetchImpl ?? globalThis.fetch.bind(globalThis);
    this.timeoutMs = options.timeoutMs ?? 45_000;
  }

  async fetch(marketplaceUrl: string): Promise<RemoteSkill[]> {
    if (marketplaceUrl.trim() === '') {
      throw new Error('skills: no marketplace URL');
    }

    let response: Response;
    try {
      response = await this.fetchImpl(marketplaceUrl, {
        method: 'GET',
        signal: AbortSignal.timeout(this.timeoutMs),
      });
    } catch (error) {
      throw new Error(`skills: fetch catalog: ${errorMessage(error)}`, { cause: error });
    }
    if (response.status !== 200) {
      throw new Error(`skills: catalog answered ${response.status}`);
    }
    return parseCatalog(await response.text());
  }
}
