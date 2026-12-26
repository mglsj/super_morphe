import type { SourceWarning } from './api/gen/SourceWarning.js';
import { timeAgo } from './format.js';

/** What to tell someone about a source that may be abandoned. */
export function warningText(
	warning: SourceWarning,
	lastActivity: number | null,
	now = Date.now()
): { title: string; detail: string } {
	switch (warning) {
		case 'deleted':
			return {
				title: 'This repository is gone',
				detail:
					"GitHub can't find it: it was deleted, renamed or made private. Patches already downloaded keep working, but won't be updated."
			};
		case 'archived':
			return {
				title: 'This repository is archived',
				detail: "Its owner has stopped working on it, so its patches won't follow new app versions."
			};
		case 'inactive':
			return {
				title: 'This source might be deprecated',
				detail: `Its last update was ${lastActivity === null ? 'more than 30 days ago' : timeAgo(lastActivity, now)}. Patches may not work with new app versions.`
			};
	}
}

/** A few words for the same, for lists. */
export const warningLabel: Record<SourceWarning, string> = {
	deleted: 'Repository gone',
	archived: 'Archived',
	inactive: 'Might be deprecated'
};
