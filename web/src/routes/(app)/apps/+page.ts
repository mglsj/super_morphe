import { api } from '#lib/api/client.js';
import { later } from '#lib/api/later.js';

export function load({ fetch }) {
	return { content: later(() => api(fetch).apps()) };
}
