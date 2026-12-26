import { api } from '#lib/api/client.js';
import { later } from '#lib/api/later.js';

export function load({ fetch }) {
	const client = api(fetch);
	return {
		downloads: later(() => client.downloads()),
		// Signing the repo takes seconds after a restart. Null when it can't be made (e.g. no Java).
		repo: client.repo().catch(() => null),
		// Only picks the header link: Dashboard or Admin sign in.
		signedIn: client.me().then(
			() => true,
			() => false
		)
	};
}
