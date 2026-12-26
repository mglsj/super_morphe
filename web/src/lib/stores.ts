import type { ApkOrigin } from './api/gen/ApkOrigin.js';
import type { Store } from './api/gen/Store.js';

export const STORE_LABELS: Record<Store, string> = {
	play: 'Google Play',
	apkpure: 'APKPure'
};

export const ORIGIN_LABELS: Record<ApkOrigin, string> = {
	upload: 'uploaded',
	...STORE_LABELS
};

/**
 * An app's release on APKMirror, for when no store has the APK: like the
 * Morphe app, the UI sends the user there to download it, then they upload
 * it here. With a version and architecture the server finds the exact build's
 * page (or falls back to the search); otherwise it is APKMirror's search, for
 * every release when there is no version.
 */
export function apkMirrorUrl(packageName: string, version?: string | null, abi?: string | null, code?: number | null): string {
	if (version && abi) {
		const build = new URLSearchParams({ version, abi });
		if (code != null) build.set('code', String(code));
		return `/api/apkmirror/${packageName}?${build}`;
	}
	const url = new URL('https://www.apkmirror.com/');
	url.searchParams.set('post_type', 'app_release');
	url.searchParams.set('searchtype', 'apk');
	url.searchParams.set('s', version ? `${packageName} ${version}` : packageName);
	return url.href;
}

/** Morphe's directory of community patch bundles, as the Morphe app links to it. */
export const COMMUNITY_PATCHES_URL = 'https://morphe-patches.software';

/** The community patches site, opened on a search for `search` when given (as the Morphe app does). */
export function communityPatchesUrl(search = ''): string {
	const query = search.trim();
	if (!query) return COMMUNITY_PATCHES_URL;
	const url = new URL(COMMUNITY_PATCHES_URL);
	url.searchParams.set('search', query);
	return url.href;
}
