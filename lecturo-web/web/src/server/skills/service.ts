import { HttpSkillCatalog, type SkillCatalog } from './catalog';
import { PgSkillStore, type Queryable } from './store';
import type { RemoteSkill, Skill, SkillRun } from './types';

/** Persistence port for skills and their runs. */
export interface SkillRepository {
  list(userId: string): Promise<Skill[]>;
  install(userId: string, skill: RemoteSkill): Promise<void>;
  uninstall(userId: string, skillId: string): Promise<void>;
  setEnabled(userId: string, skillId: string, enabled: boolean): Promise<void>;
  listRuns(userId: string, documentId: string | null): Promise<SkillRun[]>;
}

/** Skill use cases. */
export class SkillsService {
  constructor(
    private readonly repo: SkillRepository,
    private readonly catalog: SkillCatalog,
  ) {}

  list(userId: string): Promise<Skill[]> {
    return this.repo.list(userId);
  }

  browse(url: string): Promise<RemoteSkill[]> {
    return this.catalog.fetch(url);
  }

  install(userId: string, skill: RemoteSkill): Promise<void> {
    return this.repo.install(userId, skill);
  }

  uninstall(userId: string, skillId: string): Promise<void> {
    return this.repo.uninstall(userId, skillId);
  }

  setEnabled(userId: string, skillId: string, enabled: boolean): Promise<void> {
    return this.repo.setEnabled(userId, skillId, enabled);
  }

  runs(userId: string, documentId: string | null): Promise<SkillRun[]> {
    return this.repo.listRuns(userId, documentId);
  }
}

/** Builds the Postgres-backed skills service with the HTTP marketplace catalog. */
export function createSkillsService(
  pool: Queryable,
  catalog: SkillCatalog = new HttpSkillCatalog(),
): SkillsService {
  return new SkillsService(new PgSkillStore(pool), catalog);
}

export * from './types';
