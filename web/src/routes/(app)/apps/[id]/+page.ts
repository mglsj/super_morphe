import { api } from '#lib/api/client.js';
import { later } from '#lib/api/later.js';

/** How many recent builds the page shows. */
export const _RECENT = 10;

export function load({ fetch, params, url }) {
	const client = api(fetch);
	const id = Number(params.id);
	const wanted = Number(url.searchParams.get('profile'));
	const content = later(async () => {
		const found = client.app(id);
		const [app, selections, appSources, apks, builds, versions] = await Promise.all([
			found,
			// As soon as the profiles are known, not after everything else.
			found.then((app) => Promise.all(app.profiles.map((p) => client.selection(p.id)))),
			client.appSources(id),
			client.apks(id),
			client.builds({ app_id: id, limit: _RECENT }),
			client.appVersions(id)
		]);
		const profileId = app.profiles.some((p) => p.id === wanted) ? wanted : app.profiles[0]?.id;
		return { app, appSources, selections, profileId, apks, builds, versions };
	}, 'App not found');
	return { id, content, name: later(async () => (await content).app.name) };
}
