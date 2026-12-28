/** Installed skills, marketplace entries, and run records. */

/** One entry in a marketplace catalog. */
export interface RemoteSkill {
  readonly skillId: string;
  readonly name: string;
  readonly description: string;
  readonly author: string;
  readonly version: string;
  readonly scope: string;
  readonly trigger: string;
  readonly prompt: string;
  readonly price: string;
}

/** Whether the marketplace marks the skill as paid. */
export function isRemoteSkillPaid(skill: Pick<RemoteSkill, 'price'>): boolean {
  return skill.price !== '' && skill.price !== 'free';
}

/** An installed skill. */
export interface Skill {
  readonly id: string;
  readonly skillId: string;
  readonly name: string;
  readonly description: string;
  readonly author: string;
  readonly version: string;
  readonly scope: string;
  readonly trigger: string;
  readonly prompt: string;
  readonly price: string;
  readonly enabled: boolean;
}

/** How a skill run ended, or that it has not ended yet. */
export type RunStatus = 'running' | 'done' | 'failed';

/** One run of a skill against a document; timestamps are ISO-8601 strings. */
export interface SkillRun {
  readonly id: string;
  readonly skillId: string;
  readonly skillName: string;
  readonly documentId: string | null;
  readonly status: RunStatus;
  readonly result: string;
  readonly error: string;
  readonly createdAt: string;
}
