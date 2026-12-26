import { expect, it } from 'vitest';
import { warningText } from './sources.js';

it('says how long a quiet source has been quiet', () => {
	const now = Date.UTC(2026, 0, 1);
	const days = (n: number) => now / 1000 - n * 86400;
	expect(warningText('inactive', days(90), now).detail).toContain('3 months ago');
	expect(warningText('inactive', null, now).detail).toContain('more than 30 days ago');
	expect(warningText('archived', days(1), now).title).toBe('This repository is archived');
});
