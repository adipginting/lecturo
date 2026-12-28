import { describe, expect, it } from 'vitest';
import { loadFixture } from '../test/fixtures';
import {
  COMPACT_SUMMARY,
  MESSAGE_ROLES,
  PROVIDER_ROLES,
  SUPERSEDED_MESSAGE,
  isActiveMessage,
  isMessageRole,
  isSentToProvider,
  isSummaryMessage,
  providerRoleFor,
} from './message-roles';

interface MessageRolesFixture {
  schemaVersion: number;
  roles: string[];
  compactSummary: { role: string; isSummary: boolean; superseded: boolean };
  supersededMessage: { superseded: boolean };
  providerRoles: Record<string, string>;
}

const fixture = loadFixture<MessageRolesFixture>('message-roles.json');

describe('message roles', () => {
  it('implements schema version 1 of the fixture', () => {
    expect(fixture.schemaVersion).toBe(1);
  });

  it('stores exactly the two canonical roles', () => {
    expect(Array.from(MESSAGE_ROLES)).toEqual(fixture.roles);
    expect(isMessageRole('user')).toBe(true);
    expect(isMessageRole('assistant')).toBe(true);
    expect(isMessageRole('summary')).toBe(false);
    expect(isMessageRole('system')).toBe(false);
  });

  it('represents a compaction summary as a flagged assistant message', () => {
    expect(COMPACT_SUMMARY).toEqual(fixture.compactSummary);
    expect(SUPERSEDED_MESSAGE).toEqual(fixture.supersededMessage);
    expect(isSummaryMessage(COMPACT_SUMMARY)).toBe(true);
    expect(isSummaryMessage({ role: 'user', isSummary: true })).toBe(false);
    expect(isSummaryMessage({ role: 'assistant' })).toBe(false);
    expect(isActiveMessage(COMPACT_SUMMARY)).toBe(true);
    expect(isActiveMessage(SUPERSEDED_MESSAGE)).toBe(false);
    expect(isSentToProvider(SUPERSEDED_MESSAGE)).toBe(false);
    expect(isSentToProvider(COMPACT_SUMMARY)).toBe(true);
  });

  it('maps roles to provider roles, with summaries remaining assistant', () => {
    expect(PROVIDER_ROLES).toEqual(fixture.providerRoles);
    expect(providerRoleFor('user')).toBe(fixture.providerRoles.user);
    expect(providerRoleFor('assistant')).toBe(fixture.providerRoles.assistant);
    expect(providerRoleFor('summary')).toBe(fixture.providerRoles.summary);
  });
});
