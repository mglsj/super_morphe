import { error } from '@sveltejs/kit';
import { ApiError } from './client.js';

/**
 * Data a page shows once it arrives: the page opens without waiting for it.
 * `missing` is what to say when the server doesn't have it.
 */
export function later<T>(work: () => Promise<T>, missing?: string): Promise<T> {
	const result = work().catch((e: unknown) => {
		if (missing && e instanceof ApiError && e.status === 404) error(404, missing);
		throw e;
	});
	// `<Loading>` shows a failure; it may not be on the page yet when one comes.
	result.catch(() => {});
	return result;
}
