import { error } from '@sveltejs/kit';
import { api } from '#lib/api/client.js';
import { later } from '#lib/api/later.js';

export function load({ fetch, params }) {
	const id = Number(params.pid);
	const content = later(async () => {
		const selection = await api(fetch).selection(id);
		if (selection.app.id !== Number(params.id)) error(404, 'Profile not found');
		return { selection };
	}, 'Profile not found');
	return { id, content, name: later(async () => (await content).selection.app.name) };
}
