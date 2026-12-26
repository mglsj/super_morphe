import { api } from '#lib/api/client.js';
import { later } from '#lib/api/later.js';

export function load({ fetch, params }) {
	const id = Number(params.id);
	const content = later(
		async () => ({ bundle: await api(fetch).bundle(id) }),
		'This source has no downloaded patches yet.'
	);
	return {
		id,
		content,
		name: later(async () => {
			const { bundle } = await content;
			return bundle.manifest?.name ?? bundle.source.name;
		})
	};
}
