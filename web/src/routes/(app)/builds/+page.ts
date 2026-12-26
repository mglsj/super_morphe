import { api } from '#lib/api/client.js';
import { later } from '#lib/api/later.js';

export const _PAGE = 30;

export function load({ fetch, url }) {
	const client = api(fetch);
	const appId = Number(url.searchParams.get('app')) || undefined;
	return {
		id: appId,
		content: later(async () => {
			const [builds, apps] = await Promise.all([client.builds({ app_id: appId, limit: _PAGE }), client.apps()]);
			return { builds, appId, app: apps.find((a) => a.id === appId) ?? null };
		})
	};
}
