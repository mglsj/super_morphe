import { describe, expect, it } from 'vitest';
import { apkMirrorUrl, communityPatchesUrl } from './stores.js';

describe('apkMirrorUrl', () => {
	it('searches for the package and version', () => {
		expect(apkMirrorUrl('com.google.android.youtube', '20.14.43')).toBe(
			'https://www.apkmirror.com/?post_type=app_release&searchtype=apk&s=com.google.android.youtube+20.14.43'
		);
	});

	it('asks the server for the exact build when the architecture is known', () => {
		expect(apkMirrorUrl('com.facebook.katana', '591.1', 'armeabi-v7a', 708120119)).toBe(
			'/api/apkmirror/com.facebook.katana?version=591.1&abi=armeabi-v7a&code=708120119'
		);
		expect(apkMirrorUrl('com.facebook.katana', '591.1', 'arm64-v8a', null)).toBe(
			'/api/apkmirror/com.facebook.katana?version=591.1&abi=arm64-v8a'
		);
	});

	it('searches for the package alone without a version', () => {
		expect(apkMirrorUrl('com.google.android.youtube', '')).toBe(
			'https://www.apkmirror.com/?post_type=app_release&searchtype=apk&s=com.google.android.youtube'
		);
	});
});

describe('communityPatchesUrl', () => {
	it('opens the site, or a search on it', () => {
		expect(communityPatchesUrl()).toBe('https://morphe-patches.software');
		expect(communityPatchesUrl('  ')).toBe('https://morphe-patches.software');
		expect(communityPatchesUrl('com.reddit.frontpage')).toBe('https://morphe-patches.software/?search=com.reddit.frontpage');
		expect(communityPatchesUrl('Google Photos')).toBe('https://morphe-patches.software/?search=Google+Photos');
	});
});
