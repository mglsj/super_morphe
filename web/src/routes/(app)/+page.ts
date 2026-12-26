import { api } from '#lib/api/client.js';
import { later } from '#lib/api/later.js';

/** Bound the history used for dashboard metrics and activity. */
export const _RECENT = 30;

export function load({ fetch }) {
	const client = api(fetch);
	return {
		content: later(async () => {
			const [builds, keystore, apps] = await Promise.all([
				client.builds({ limit: _RECENT }),
				client.keystore(),
				client.apps()
			]);
			return { builds, keystore, apps };
		})
	};
}
