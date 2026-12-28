// @vitest-environment node
import pg from 'pg';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { isUuidV7 } from '../../domain/uuidv7';
import { readFixtureFile } from '../../test/fixtures';
import { MemoryBlobStore } from '../blob';
import { migrate } from '../migrate';
import { Secretbox } from '../secretbox';
import { createServerSettingsService } from '../servers/service';
import { EncryptionUnavailableError } from '../servers/types';
import { PgSkillStore } from '../skills/store';
import type { RemoteSkill } from '../skills/types';
import { PgRemoteDocumentStore } from './documents';
import { NotABookError } from './types';

const { Pool } = pg;
const databaseUrl = process.env.TEST_DATABASE_URL ?? '';

describe.runIf(databaseUrl !== '')('Postgres integration', () => {
  let pool: InstanceType<typeof Pool>;
  let userId = '';
  const box = new Secretbox(new Uint8Array(32).fill(5));
  const pdfBytes = new TextEncoder().encode('%PDF-1.7\n%%EOF\n');

  beforeAll(async () => {
    pool = new Pool({ connectionString: databaseUrl });
    await migrate(pool);
    const inserted = await pool.query(
      `insert into users (email, password_hash) values ($1, $2) returning id::text`,
      [`stage2d-${Date.now()}-${Math.random().toString(36).slice(2)}@example.com`, 'x'],
    );
    userId = String(inserted.rows[0]?.id);
  });

  afterAll(async () => {
    if (userId !== '') {
      await pool.query(`delete from users where id = $1`, [userId]);
    }
    await pool.end();
  });

  it('round-trips encrypted server settings through real Postgres', async () => {
    const service = createServerSettingsService(pool, box);
    await expect(service.get(userId)).resolves.toEqual({
      calibreUrl: '',
      calibreUser: '',
      hasCalibrePassword: false,
      zoteroUserId: '',
      hasZoteroKey: false,
    });
    await expect(service.credentials(userId)).resolves.toEqual({
      calibreUrl: '',
      calibreUser: '',
      calibrePassword: '',
      zoteroUserId: '',
      zoteroApiKey: '',
    });

    const saved = await service.save(userId, {
      calibreUrl: 'http://calibre:8080',
      calibreUser: 'reader',
      calibrePassword: 'secret-password',
      zoteroUserId: '123',
      zoteroApiKey: 'secret-key',
    });
    expect(saved).toEqual({
      calibreUrl: 'http://calibre:8080',
      calibreUser: 'reader',
      hasCalibrePassword: true,
      zoteroUserId: '123',
      hasZoteroKey: true,
    });

    const raw = await pool.query(
      `select calibre_password_enc, zotero_api_key_enc from server_settings where user_id = $1`,
      [userId],
    );
    const calibreEnc = raw.rows[0]?.['calibre_password_enc'] as Buffer;
    const zoteroEnc = raw.rows[0]?.['zotero_api_key_enc'] as Buffer;
    expect(Buffer.isBuffer(calibreEnc)).toBe(true);
    expect(calibreEnc.equals(Buffer.from('secret-password'))).toBe(false);
    expect(box.open(calibreEnc).toString('utf8')).toBe('secret-password');
    expect(box.open(zoteroEnc).toString('utf8')).toBe('secret-key');

    await expect(service.credentials(userId)).resolves.toEqual({
      calibreUrl: 'http://calibre:8080',
      calibreUser: 'reader',
      calibrePassword: 'secret-password',
      zoteroUserId: '123',
      zoteroApiKey: 'secret-key',
    });

    const partial = await service.save(userId, { calibreUser: 'other' });
    expect(partial).toMatchObject({
      calibreUrl: 'http://calibre:8080',
      calibreUser: 'other',
      hasCalibrePassword: true,
      zoteroUserId: '123',
      hasZoteroKey: true,
    });
    const cleared = await service.save(userId, {
      calibreUrl: '',
      calibrePassword: '',
      zoteroApiKey: '',
    });
    expect(cleared).toEqual({
      calibreUrl: '',
      calibreUser: 'other',
      hasCalibrePassword: false,
      zoteroUserId: '123',
      hasZoteroKey: false,
    });

    const noBox = createServerSettingsService(pool, null);
    await expect(noBox.save(userId, { calibrePassword: 'new-secret' })).rejects.toBeInstanceOf(
      EncryptionUnavailableError,
    );
    const stillCleared = await noBox.get(userId);
    expect(stillCleared.hasCalibrePassword).toBe(false);
  });

  it('stores installed skills, toggles, reinstalls and records/filters runs', async () => {
    const store = new PgSkillStore(pool);
    const skill: RemoteSkill = {
      skillId: 'a',
      name: 'Alpha',
      description: 'd',
      author: 'Ada',
      version: '1',
      scope: 'book',
      trigger: 'manual',
      prompt: 'Do {{book}}',
      price: 'free',
    };
    await store.install(userId, skill);
    expect(await store.list(userId)).toEqual([
      {
        id: expect.any(String),
        skillId: 'a',
        name: 'Alpha',
        description: 'd',
        author: 'Ada',
        version: '1',
        scope: 'book',
        trigger: 'manual',
        prompt: 'Do {{book}}',
        price: 'free',
        enabled: true,
      },
    ]);

    await store.setEnabled(userId, 'a', false);
    await store.install(userId, { ...skill, name: 'Alpha 2', price: '$5' });
    const reinstalled = await store.list(userId);
    expect(reinstalled).toHaveLength(1);
    expect(reinstalled[0]).toMatchObject({
      skillId: 'a',
      name: 'Alpha 2',
      price: '$5',
      enabled: false,
    });

    await store.install(userId, { ...skill, skillId: 'b', name: 'Beta' });
    const ordered = await store.list(userId);
    expect(ordered.map((row) => row.skillId)).toEqual(['a', 'b']);

    const runId = await store.addRun(userId, { skillId: 'a', name: 'Alpha 2' }, null);
    expect(isUuidV7(runId)).toBe(true);
    await store.completeRun(userId, runId, 'done', 'the result', '');
    const runs = await store.listRuns(userId, null);
    expect(runs).toHaveLength(1);
    expect(runs[0]).toMatchObject({
      id: runId,
      skillId: 'a',
      skillName: 'Alpha 2',
      documentId: null,
      status: 'done',
      result: 'the result',
      error: '',
    });
    expect(new Date(runs[0]!.createdAt).toString()).not.toBe('Invalid Date');

    await store.uninstall(userId, 'a');
    await store.uninstall(userId, 'b');
    expect(await store.list(userId)).toEqual([]);
    // Runs outlive the installed skill.
    expect(await store.listRuns(userId, null)).toHaveLength(1);
  });

  it('stores remote document bytes with provenance and supports downloaded lookups', async () => {
    const blob = new MemoryBlobStore();
    const store = new PgRemoteDocumentStore(pool, blob);

    const doc = await store.create({
      userId,
      title: 'Inference Engineering',
      data: pdfBytes,
      source: 'calibre',
      remoteId: 'book:1#pdf',
    });
    expect(isUuidV7(doc.id)).toBe(true);
    expect(doc.format).toBe('pdf');
    expect(doc.byteSize).toBe(pdfBytes.byteLength);
    expect(doc.source).toBe('calibre');
    expect(doc.remoteId).toBe('book:1#pdf');
    expect(doc.locator).toBeNull();
    expect(blob.has(`documents/${userId}/${doc.id}.pdf`)).toBe(true);

    const epub = await store.create({
      userId,
      title: 'Minimal EPUB',
      data: readFixtureFile('files/minimal.epub'),
      source: 'zotero',
      remoteId: 'ZKEY1',
    });
    expect(epub.format).toBe('epub');
    expect(blob.has(`documents/${userId}/${epub.id}.epub`)).toBe(true);

    const found = await store.downloadedIds(userId, 'calibre', ['book:1#pdf', 'missing']);
    expect(found).toEqual(new Map([['book:1#pdf', doc.id]]));
    expect(await store.downloadedIds(userId, 'zotero', ['ZKEY1'])).toEqual(
      new Map([['ZKEY1', epub.id]]),
    );
    expect(await store.downloadedIds(userId, 'calibre', ['ZKEY1'])).toEqual(new Map());
    expect(await store.downloadedIds(userId, 'calibre', [])).toEqual(new Map());

    // Skill runs can be filtered by a real document id and cascade on delete.
    const runs = new PgSkillStore(pool);
    const runId = await runs.addRun(userId, { skillId: 'a', name: 'Alpha' }, doc.id);
    const filtered = await runs.listRuns(userId, doc.id);
    expect(filtered.map((run) => run.id)).toContain(runId);
    expect(filtered[0]).toMatchObject({ documentId: doc.id });
    expect(await runs.listRuns(userId, '01900000-0000-7000-8000-000000000000')).toEqual([]);

    await expect(
      store.create({
        userId,
        title: 'Not a book',
        data: new TextEncoder().encode('plain text'),
        source: 'calibre',
        remoteId: 'bad',
      }),
    ).rejects.toBeInstanceOf(NotABookError);

    // Duplicate provenance violates the partial unique index; the new blob is removed.
    const keysBefore = blob.keys().length;
    await expect(
      store.create({
        userId,
        title: 'Duplicate',
        data: pdfBytes,
        source: 'calibre',
        remoteId: 'book:1#pdf',
      }),
    ).rejects.toThrow(/library: insert:/);
    expect(blob.keys().length).toBe(keysBefore);
  });
});
