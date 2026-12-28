// @vitest-environment node
import { createHash } from 'node:crypto';
import { describe, expect, it } from 'vitest';
import { migrations } from './migrations';

describe('embedded migrations', () => {
  it('contains the baseline migration in filename order', () => {
    expect(migrations.map((migration) => migration.name)).toEqual(['0001_init.sql']);
  });

  it('embeds the baseline migration SQL unchanged (SHA-256)', () => {
    const digest = createHash('sha256').update(migrations[0]!.sql, 'utf8').digest('hex');
    // Update this digest together with the migration SQL.
    expect(digest).toBe('4c6167e1308d9b159fd9c38a058f232f7509cb01be0696f02d5b460eeb377cda');
  });

  it('carries the full schema: users, sessions, documents, prompts, images, conversations, messages, provider, servers, skills', () => {
    const sql = migrations[0]!.sql;
    for (const statement of [
      'create table users (',
      'create unique index users_email_lower_idx on users (lower(email));',
      'create table sessions (',
      'create table documents (',
      'create table saved_prompts (',
      'create table images (',
      'create table conversations (',
      'create table messages (',
      'create table provider_settings (',
      'create table provider_credentials (',
      'create table server_settings (',
      'create table model_vision_overrides (',
      'create table skills (',
      'create table skill_runs (',
    ]) {
      expect(sql).toContain(statement);
    }
    expect(sql).toContain('default uuidv7()');
    expect(sql).toContain("check (format in ('pdf', 'epub'))");
    expect(sql).toContain("check (role in ('user', 'assistant'))");
    // Keep the backticked SQL comments intact through the TS template literal.
    expect(sql).toContain('`uuidv7()`');
  });

  it('has balanced statement terminators and no template-literal artifacts', () => {
    const sql = migrations[0]!.sql;
    expect(sql.trimEnd().endsWith(';')).toBe(true);
    expect(sql).not.toContain('\\`');
    expect(sql).not.toContain('${');
    expect(sql).not.toContain('\\n');
    expect(sql.split(';').filter((part) => part.trim() !== '')).toHaveLength(
      (sql.match(/;/g) ?? []).length,
    );
  });
});
