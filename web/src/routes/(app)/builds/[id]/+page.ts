import { api } from '#lib/api/client.js';
import { later } from '#lib/api/later.js';

export function load({ fetch, params }) {
	const client = api(fetch);
	const id = Number(params.id);
	return {
		id,
		content: later(async () => {
			const [build, log] = await Promise.all([client.build(id), client.buildLog(id)]);
			return { build, log };
		}, 'Build not found')
	};
}
