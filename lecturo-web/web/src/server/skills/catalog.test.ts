// @vitest-environment node
import { describe, expect, it, vi } from 'vitest';
import { HttpSkillCatalog, parseCatalog, parseCatalogEntry } from './catalog';
import { isRemoteSkillPaid } from './types';

describe('parseCatalog', () => {
  it('accepts a {"skills":[...]} envelope', () => {
    const got = parseCatalog(
      `{"skills":[{"id":"summarize","name":"Summarize","template":"Summarize {{book}}","price":"free"}]}`,
    );
    expect(got).toHaveLength(1);
    expect(got[0]).toMatchObject({
      skillId: 'summarize',
      name: 'Summarize',
      prompt: 'Summarize {{book}}',
      price: 'free',
    });
    expect(isRemoteSkillPaid(got[0]!)).toBe(false);
  });

  it('accepts a bare array and drops invalid entries', () => {
    const got = parseCatalog(
      `[
        {"id":"a","name":"A","template":"Do a"},
        {"name":"no id","template":"Do b"},
        {"id":"missing-name","template":"Do c"},
        {"id":"missing-template","name":"No template"},
        {"id":"wrong-name-type","name":5,"template":"Do d"},
        {"id":"b","name":"B","prompt":"Legacy prompt","price":"$5"},
        null,
        "not an object"
      ]`,
    );
    expect(got.map((skill) => skill.skillId)).toEqual(['a', 'b']);
    expect(got[1]?.prompt).toBe('Legacy prompt');
    expect(isRemoteSkillPaid(got[1]!)).toBe(true);
  });

  it('applies canonical defaults and trims metadata', () => {
    const got = parseCatalog(`[{
      "id":" a ","name":" A ","description":" d ","author":" Ada ","version":" 2 ",
      "scope":" Conversation ","trigger":" On-Save ","template":" Do {{book}} ","price":" free "
    }]`);
    expect(got).toHaveLength(1);
    expect(got[0]).toEqual({
      skillId: 'a',
      name: 'A',
      description: 'd',
      author: 'Ada',
      version: '2',
      scope: 'conversation',
      trigger: 'on-save',
      prompt: 'Do {{book}}',
      price: 'free',
    });

    const defaults = parseCatalog(
      `[{"id":"a","name":"A","template":"Hi","scope":"chapter","trigger":"auto"}]`,
    );
    expect(defaults).toHaveLength(1);
    expect(defaults[0]?.scope).toBe('book');
    expect(defaults[0]?.trigger).toBe('manual');
    expect(defaults[0]?.author).toBe('');
    expect(defaults[0]?.description).toBe('');
    expect(defaults[0]?.version).toBe('');
    expect(defaults[0]?.price).toBe('');
  });

  it('reads the legacy prompt key as a template fallback', () => {
    const got = parseCatalog(`[{"id":"a","name":"A","prompt":"Legacy"}]`);
    expect(got).toHaveLength(1);
    expect(got[0]?.prompt).toBe('Legacy');
  });

  it('prefers a non-blank template over the legacy prompt key', () => {
    const got = parseCatalog(`[{"id":"a","name":"A","template":"Template","prompt":"Legacy"}]`);
    expect(got[0]?.prompt).toBe('Template');
  });

  it('rejects entries whose template or prompt is the wrong JSON type', () => {
    expect(parseCatalogEntry({ id: 'a', name: 'A', template: 5, prompt: 'Legacy' })).toBeNull();
    expect(parseCatalogEntry({ id: 'a', name: 'A', template: '', prompt: 5 })).toBeNull();
    expect(parseCatalogEntry({ id: 'a', name: 'A', template: '   ', prompt: 5 })).toBeNull();
    expect(parseCatalogEntry({ id: 'a', name: 'A', template: '   ' })).toBeNull();
  });

  it('treats password/null fields like string fields', () => {
    expect(
      parseCatalog(
        `[{"id":"a","name":"A","template":"Hi","description":null,"author":null,"scope":null,"trigger":null,"price":null}]`,
      ),
    ).toEqual([
      {
        skillId: 'a',
        name: 'A',
        description: '',
        author: '',
        version: '',
        scope: 'book',
        trigger: 'manual',
        prompt: 'Hi',
        price: '',
      },
    ]);
  });

  it('returns no skills for an envelope without a skills array', () => {
    expect(parseCatalog('{}')).toEqual([]);
    expect(parseCatalog('{"skills":null}')).toEqual([]);
    expect(parseCatalog('null')).toEqual([]);
  });

  it('rejects malformed documents', () => {
    expect(() => parseCatalog('not json')).toThrow(/parse catalog/);
    expect(() => parseCatalog('{"skills":"nope"}')).toThrow(/skills/);
    expect(() => parseCatalog('"a string"')).toThrow(/parse catalog/);
    expect(() => parseCatalog('5')).toThrow(/parse catalog/);
  });
});

describe('HttpSkillCatalog', () => {
  it('fetches and parses a marketplace over HTTP', async () => {
    const fetchImpl = vi.fn(
      async () =>
        new Response(`{"skills":[{"id":"a","name":"A","template":"Do {{book}}"}]}`, {
          status: 200,
        }),
    );
    const catalog = new HttpSkillCatalog({ fetchImpl });
    const got = await catalog.fetch('https://market.example/catalog.json');
    expect(got).toHaveLength(1);
    expect(fetchImpl).toHaveBeenCalledWith(
      'https://market.example/catalog.json',
      expect.objectContaining({ method: 'GET' }),
    );
  });

  it('refuses a blank marketplace URL without fetching', async () => {
    const fetchImpl = vi.fn(async () => new Response('[]', { status: 200 }));
    const catalog = new HttpSkillCatalog({ fetchImpl });
    await expect(catalog.fetch('   ')).rejects.toThrow(/no marketplace URL/);
    expect(fetchImpl).not.toHaveBeenCalled();
  });

  it('reports a non-200 response as an upstream failure', async () => {
    const catalog = new HttpSkillCatalog({
      fetchImpl: async () => new Response('nope', { status: 404 }),
    });
    await expect(catalog.fetch('https://market.example/catalog.json')).rejects.toThrow(
      /answered 404/,
    );
  });
});
