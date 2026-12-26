import { redirect } from '@sveltejs/kit';
import { api, ApiError } from '#lib/api/client.js';

export async function load({ fetch }) {
	const client = api(fetch);
	const signedIn = client.me();
	signedIn.catch(() => {});
	if ((await client.setupStatus()).needs_setup) redirect(307, '/setup');
	try {
		await signedIn;
	} catch (e: unknown) {
		if (e instanceof ApiError && e.status === 401) return;
		throw e;
	}
	redirect(307, '/'); // already signed in
}
