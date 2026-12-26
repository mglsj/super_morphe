import { api } from '#lib/api/client.js';
import { later } from '#lib/api/later.js';

export function load({ fetch }) {
	const client = api(fetch);
	return {
		content: later(async () => {
			const [settings, keystore] = await Promise.all([client.settings(), client.keystore()]);
			return { settings, keystore };
		})
	};
}
