// Started by the browser_regressions Rust test against a temporary server.
import { checkActivity } from './activity.mjs';
import assert from 'node:assert/strict';
import { stat } from 'node:fs/promises';
import { chromium } from 'playwright-core';

const [, , baseURL, size] = process.argv;
const width = Number(size);
const browser = await chromium.launch({ executablePath: process.env.BROWSER_EXECUTABLE });
try {
	const page = await browser.newPage({
		baseURL,
		viewport: { width, height: 844 },
		isMobile: width < 768,
		hasTouch: width < 768
	});
	page.setDefaultTimeout(10000);
	const errors = [];
	page.on('pageerror', (e) => errors.push(e.message));
	// Faults in what `<Loading>` shows are caught there and only logged.
	page.on('console', (m) => {
		if (m.type() === 'error' && !m.text().startsWith('Failed to load resource')) errors.push(m.text());
	});
	page.on('response', (r) => {
		// Avatars come from GitHub; only this server's answers count.
		if (r.url().startsWith(baseURL) && r.status() >= 400 && !(r.status() === 401 && r.url().endsWith('/api/auth/me'))) {
			const { pathname } = new URL(r.url());
			// Made-up apps have no icon on Google Play: they keep their letter.
			if (r.status() === 404 && pathname.startsWith('/api/icons/com.example.')) return;
			errors.push(r.status() + ' ' + pathname);
		}
	});
	const shot = async (name) => {
		if (!process.env.UI_SCREENSHOTS) return;
		await page.evaluate(() => Promise.all(document.getAnimations().filter(a => a.effect.getTiming().iterations !== Infinity).map(a => a.finished.catch(() => {}))));
		await page.screenshot({ path: process.env.UI_SCREENSHOTS + '/' + name + '-' + width + '.png' });
	};
	const button = (name) => page.getByRole('button', { name, exact: true });
	const selector = '/apps/1/profiles/1';
	await page.goto('/login');
	await page.fill('#username', 'tester');
	await page.fill('#password', process.env.UI_TEST_PASSWORD);
	await button('Sign in').click();
	await page.waitForURL(baseURL + '/');

	await checkActivity(page, width);
	for (const path of ['/', '/apps', '/apps/1', '/sources', '/builds', '/builds/1', '/settings', '/downloads', selector]) {
		await page.goto(path);
		await page.waitForFunction(() => document.body.innerText.trim().length > 20);
		await page.locator('[data-loading]').waitFor({ state: 'detached' });
		await page.evaluate(() => document.fonts.ready);
		if (path === '/apps') {
			const card = page.locator('a[href="/apps/1"]').filter({ hasText: 'Built with' });
			await card.getByText(/ v2$/).waitFor();
			await card.getByText('v3 available').waitFor();
			if (process.env.UI_SCREENSHOTS) {
				await page.screenshot({ path: process.env.UI_SCREENSHOTS + '/apps-' + width + '.png' });
			}
		}
		if (path === '/') {
			await page.getByRole('table', { name: 'Build history' }).waitFor();
			await page.locator('[data-slot="chart"] svg path:visible').first().waitFor();
			for (const days of [30, 14, 7]) {
				const period = page.getByRole('radio', { name: days + ' days', exact: true });
				await period.click();
				await period.click();
				assert.equal(await period.isChecked(), true);
				await button('Daily totals').click();
				await page.getByText('1 build · 1 succeeded', { exact: true }).waitFor();
				assert.equal(await page.locator('dl dt').count(), days);
				if (days === 30) {
					const header = page.locator('main > header');
					const content = page.locator('[data-slot="page-content"]');
					const original = page.viewportSize();
					const sizes = width < 768 ? [original, { width: 718, height: 768 }] : [original];
					for (const size of sizes) {
						await page.setViewportSize(size);
						await content.evaluate((el) => el.scrollTop = 0);
						const top = (await header.boundingBox()).y;
						assert.ok(top >= 0 && top <= 8);
						await content.evaluate((el) => el.scrollTop = el.scrollHeight);
						assert.ok(await content.evaluate((el) => el.scrollTop > 0));
						assert.equal((await header.boundingBox()).y, top);
						assert.equal(await page.evaluate(() => window.scrollY), 0);
					}
					await page.setViewportSize(original);
					await content.evaluate((el) => el.scrollTop = 0);
				}
				await button('Daily totals').click();
				await page.locator('dl dt').first().waitFor({ state: 'hidden' });
			}
			if (process.env.UI_SCREENSHOTS) {
				await page.screenshot({ path: process.env.UI_SCREENSHOTS + '/dashboard-' + width + '.png', fullPage: true });
			}
		}
		const overflow = await page.evaluate(() => document.documentElement.scrollWidth - innerWidth);
		assert.equal(overflow, 0, path + ' overflow at ' + width + 'px: ' + overflow);
		if (path === '/settings') await shot('settings');
		if (process.env.UI_SCREENSHOTS && path === selector) {
			await page.screenshot({ path: process.env.UI_SCREENSHOTS + '/selector-' + width + '.png', fullPage: true });
		}
	}

	await page.locator('[data-slot="breadcrumb-page"]').filter({ hasText: 'Patches' }).waitFor();
	// Every page opens before its data comes, and a skeleton holds its place.
	for (const path of ['/', '/apps', '/apps/1', '/sources', '/sources/1', '/builds', '/builds/1', '/settings', '/downloads', selector]) {
		let send;
		const held = new Promise((r) => (send = r));
		const slow = (url) => url.pathname.startsWith('/api/') && !/^\/api\/(auth|setup|events|notifications|icons)/.test(url.pathname);
		await page.route(slow, async (route) => {
			await held;
			await route.continue();
		});
		await page.goto(path);
		const loading = page.locator('[data-loading]');
		await loading.getByText('Loading…').waitFor({ state: 'attached' });
		await loading.locator('[data-slot="skeleton"]').first().waitFor();
		assert.equal(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth), 0, path + ' skeleton overflow');
		await shot('skeleton' + path.replaceAll('/', '-'));
		send();
		await loading.waitFor({ state: 'detached' });
		await page.getByRole('heading', { level: 1 }).first().waitFor({ state: 'attached' });
		assert.equal(await page.getByText('Something went wrong').count(), 0, path);
		await page.unroute(slow);
	}
	// Links inside a page still lead there when it comes later.
	await page.goto('/settings#keys');
	await page.locator('details#keys[open]').waitFor();
	// Each page names itself in the tab and at the top.
	for (const [path, title] of [
		['/', 'Dashboard'], ['/apps/1', 'YouTube · Apps'], ['/builds/1', 'Build #1 · Builds'], ['/settings', 'Settings'],
		['/apps/99', 'Not found'], ['/nowhere', 'Not found'], ['/downloads', 'Downloads'], [selector, 'Patches · YouTube · Apps']
	]) {
		const expected = errors.length;
		await page.goto(path);
		await page.waitForFunction((t) => document.title === t, title + ' · SuperMorphe');
		if (title !== 'Not found') continue;
		await page.getByRole('heading', { level: 1, name: path === '/nowhere' ? 'Page not found' : 'App not found' }).waitFor();
		await page.getByRole('link', { name: 'Go to the home page' }).waitFor();
		assert.equal(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth), 0);
		await shot(path === '/nowhere' ? 'not-found' : 'app-not-found');
		// Asking for what isn't there is the point here.
		errors.splice(0, errors.length, ...errors.filter((e, i) => i < expected || !e.startsWith('404 /api/apps/99')));
	}
	// The way back from a missing page clears the error.
	const beforeMissing = errors.length;
	await page.goto('/apps/99');
	await page.getByRole('link', { name: 'Go to the home page' }).click();
	await page.waitForFunction(() => document.title === 'Dashboard · SuperMorphe');
	await page.getByRole('table', { name: 'Build history' }).waitFor();
	errors.splice(0, errors.length, ...errors.filter((e, i) => i < beforeMissing || !e.startsWith('404 /api/apps/99')));
	await page.goto(selector);
	const patchSearch = page.getByLabel('Search patches', { exact: true });
	await patchSearch.fill('Wildcard');
	await page.getByRole('checkbox', { name: 'Hide ads' }).waitFor({ state: 'hidden' });
	await patchSearch.fill('');
	await button('Options for Wildcard').click();
	const slider = page.getByRole('slider', { name: 'Level' });
	await slider.press('ArrowRight');
	assert.equal(await slider.getAttribute('aria-valuenow'), '3');
	await page.getByRole('radio', { name: 'High' }).click();
	assert.equal(await slider.getAttribute('aria-valuenow'), '8');
	await button('Changed').click();
	assert.equal(await slider.getAttribute('aria-valuenow'), '2');
	await button('Options for Wildcard').click();
	const save = button('Save');
	const banner = page.getByText(/new patch since you last saved/);
	await banner.waitFor();
	await page.getByText('Any version', { exact: true }).first().waitFor();
	assert.equal(await page.getByRole('checkbox', { name: 'Wildcard' }).isChecked(), true);
	assert.equal(await save.isEnabled(), true);
	await save.click();
	await banner.waitFor({ state: 'hidden' });

	// Hold the response until after a second edit. The saved baseline should
	// advance, but All should still be selected and pending when it arrives.
	let release;
	const gate = new Promise((resolve) => { release = resolve; });
	const pattern = '**/api/profiles/1/selection';
	await page.route(pattern, async (route) => {
		const response = await route.fetch();
		await gate;
		await route.fulfill({ response });
	});
	await button('None').click();
	await save.click();
	await button('Saving…').waitFor();
	await button('All').click();
	release();
	await save.waitFor();
	assert.equal(await page.getByRole('checkbox', { checked: true }).count(), 3);
	assert.equal(await save.isEnabled(), true);
	await page.unroute(pattern);
	await save.click();
	await page.locator('button:disabled').filter({ hasText: /^Save$/ }).waitFor();
	await page.reload();
	await page.getByText('3 of 3 selected').waitFor();

	// Adding a source shows what it is and offers before anything uses it.
	await page.goto('/sources');
	await button('Add source').first().click();
	const source = page.getByRole('dialog');
	await source.getByLabel('Repository').fill('example/patches');
	await shot('add-source');
	await source.getByRole('button', { name: 'Add source' }).click();
	await source.getByText('Patches for everyday apps').waitFor();
	await source.getByText('This repository is archived').waitFor();
	await source.getByText('7 of 7').waitFor();
	await source.getByText('It also has 1 patch that can be applied to any app.').waitFor();
	await source.getByRole('button', { name: 'Deselect all' }).click();
	await source.getByText('YouTube is on your server and will stop getting patches').waitFor();
	await source.getByRole('checkbox', { name: 'YouTube' }).click();
	await source.getByLabel('Search apps').fill('notes');
	await source.getByRole('checkbox', { name: 'Notes' }).click();
	await source.getByLabel('Search apps').fill('');
	await source.getByText('2 of 7').waitFor();
	await shot('add-source-details');
	assert.equal(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth), 0);
	await button('Use this source').click();
	await source.waitFor({ state: 'hidden' });
	await page.getByText('2 of 7 apps').waitFor();
	await page.getByText('This repository is archived').waitFor();
	await shot('sources');
	// The app's page puts it with the sources made for the app.
	await page.goto('/apps/1');
	await page.getByRole('checkbox', { name: 'patches', exact: true }).waitFor();
	await page.getByText('1 patch for YouTube').waitFor();
	await shot('app');
	// The app's Google Play icon takes the place of its letter.
	await page.waitForFunction(() => document.querySelector('main img[src="/api/icons/com.google.android.youtube"]')?.naturalWidth);
	// A build that would install as another app says so next to the Build button.
	const selectionApi = '**/api/profiles/1/selection';
	await page.route(selectionApi, async (route) => {
		const response = await route.fetch();
		const package_change = { current: 'app.morphe.android.youtube', expected: 'com.google.android.youtube' };
		await route.fulfill({ response, json: { ...(await response.json()), package_change } });
	});
	await page.reload();
	await page.getByText('This build will be a separate app').waitFor();
	await page.getByText("can't be installed while the original app is on the phone").waitFor();
	assert.equal(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth), 0);
	await shot('package-change');
	await page.unroute(selectionApi);

	// A long file name stays inside the dialog, with its buttons in reach.
	const apksApi = '**/api/apps/1/apks';
	await page.route(apksApi, async (route) => {
		const response = await route.fetch();
		const files = await response.json();
		files[0].original_name = 'com.example_1.2.3-' + 'c998bd5999db93a9ed65c9'.repeat(8) + '.apkm';
		await route.fulfill({ response, json: files });
	});
	await page.reload();
	await page.locator('#original-app > summary').click();
	await page.getByRole('button', { name: /^Delete com\.example_1/ }).click();
	const confirmDelete = page.getByRole('alertdialog');
	await confirmDelete.getByText(/^com\.example_1/).waitFor();
	const fits = await confirmDelete.evaluate((el) => {
		const box = el.getBoundingClientRect();
		return el.scrollWidth <= el.clientWidth && [...el.querySelectorAll('*')].every((c) => c.getBoundingClientRect().right <= box.right + 1);
	});
	assert.ok(fits, 'a long file name overflows the dialog');
	await shot('delete-apk');
	await confirmDelete.getByRole('button', { name: 'Cancel' }).click();
	await confirmDelete.waitFor({ state: 'hidden' });
	await page.unroute(apksApi);

	// A card says when its app is being built.
	for (const [active_build, text] of [['running', 'Building'], ['queued', 'Queued']]) {
		await page.route(/\/api\/apps$/, async (route) => {
			const response = await route.fetch();
			await route.fulfill({ response, json: (await response.json()).map((a) => ({ ...a, active_build })) });
		});
		await page.goto('/apps');
		const card = page.locator('main a[href="/apps/1"]');
		await card.getByText(text, { exact: true }).waitFor();
		assert.equal(await card.getByText('Up to date').count(), 0);
		assert.equal(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth), 0);
		await shot(`apps-${active_build}`);
		await page.unroute(/\/api\/apps$/);
	}

	// Failed builds show on the Apps page and at the top of the app's page.
	const failure = {
		build_id: 1, profile_id: 1, profile_name: 'Default', version: '20.3.0', abi: 'armeabi-v7a', version_code: 20003001,
		error: 'could not get ' + 'com.google.android.youtube '.repeat(20), needs_apk: true, apk_ready: false, finished_at: 1700000000
	};
	const fail = (failed_builds) => page.route(/\/api\/apps(\/1)?$/, async (route) => {
		const response = await route.fetch();
		const body = await response.json();
		const json = Array.isArray(body) ? body.map((a) => ({ ...a, failed_builds })) : { ...body, failed_builds };
		await route.fulfill({ response, json });
	});
	await fail([failure, { ...failure, build_id: 2, abi: 'arm64-v8a', needs_apk: false }]);
	await page.goto('/apps');
	const failedCard = page.locator('a[href="/apps/1"]').filter({ hasText: 'Built with' });
	await failedCard.getByText('Needs an APK from you').waitFor();
	await failedCard.getByText('20.3.0, version code 20003001, armeabi-v7a').waitFor();
	await failedCard.getByText('Last build failed (arm64-v8a)').waitFor();
	assert.equal(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth), 0);
	await shot('apps-failed');
	// The dashboard says which app needs something, not just how many builds failed.
	await page.goto('/');
	const attention = page.getByRole('region', { name: 'Needs attention' });
	await attention.locator('a[href="/apps/1"]').getByText('Needs an APK from you').waitFor();
	assert.equal(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth), 0);
	await shot('dashboard-failed');
	await page.goto('/apps/1');
	await page.getByText('Needs an APK from you (armeabi-v7a)').waitFor();
	assert.equal(
		await page.getByRole('link', { name: 'Find it on APKMirror' }).getAttribute('href'),
		'/api/apkmirror/com.google.android.youtube?version=20.3.0&abi=armeabi-v7a&code=20003001'
	);
	await page.getByText('Last build failed (arm64-v8a)').waitFor();
	assert.equal(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth), 0);
	await shot('app-failed');
	await button('Upload APK').click();
	await page.getByText('Stored APKs', { exact: true }).waitFor();
	await page.unroute(/\/api\/apps(\/1)?$/);
	await fail([{ ...failure, apk_ready: true }]);
	await page.reload();
	await page.getByText('The APK is here, try again').waitFor();
	assert.equal(await button('Upload APK').count(), 0);
	await page.unroute(/\/api\/apps(\/1)?$/);
	// Leave it as it was, for the checks that follow.
	await page.goto('/sources');
	await page.getByRole('button', { name: 'More for patches' }).click();
	await page.getByRole('menuitem', { name: 'Delete source' }).click();
	await button('Delete').click();
	await page.getByRole('button', { name: 'More for patches' }).waitFor({ state: 'hidden' });
	await page.goto(selector);

	const nav = page.getByRole('navigation', { name: 'Main' });
	const apps = nav.getByRole('link', { name: 'Apps', exact: true });
	if (width < 768) {
		await button('Menu').click();
		await button('Close menu').click();
		await nav.waitFor({ state: 'hidden' });
		await button('Menu').click();
		await nav.waitFor();
		await page.keyboard.press('Escape');
		await nav.waitFor({ state: 'hidden' });
		await button('Menu').click();
	} else {
		await button('Toggle sidebar').click();
		await page.locator('[data-collapsible="icon"]').waitFor();
		await page.reload();
		await page.locator('[data-collapsible="icon"]').waitFor();
		await apps.hover();
		await page.locator('[data-slot="tooltip-content"]').filter({ hasText: 'Apps' }).waitFor();
		await page.keyboard.press('Control+b');
		await page.locator('[data-slot="sidebar"][data-state="expanded"]').waitFor();
	}
	await apps.waitFor();
	assert.equal(await apps.getAttribute('aria-current'), 'page');
	assert.equal(await nav.locator('[data-active]').count(), 1);
	assert.equal(await nav.getByRole('link', { name: 'Public downloads' }).getAttribute('target'), '_blank');
	if (process.env.UI_SCREENSHOTS) {
		await page.locator('[data-sidebar="header"]').getByText('SuperMorphe').waitFor();
		await page.evaluate(() => Promise.all(document.getAnimations().filter(a => a.effect.getTiming().iterations !== Infinity).map(a => a.finished.catch(() => {}))));
		await page.screenshot({ path: process.env.UI_SCREENSHOTS + '/sidebar-' + width + '.png' });
	}
	await button('Add app').click();
	const addDialog = page.getByRole('dialog', { name: 'Add app' });
	await addDialog.waitFor();
	const search = addDialog.getByRole('combobox');
	assert.equal(await search.getAttribute('aria-controls'), await addDialog.getByRole('listbox').getAttribute('id'));
	await search.fill('com.example.custom');
	await addDialog.getByRole('option', { name: /Add com.example.custom/ }).waitFor();
	await search.fill('');
	await page.keyboard.press('Escape');
	await addDialog.waitFor({ state: 'hidden' });
	await apps.click();
	if (width < 768) await nav.waitFor({ state: 'hidden' });
	await page.locator('a[href="/apps/1"]').click();
	await page.getByRole('button', { name: /^More for / }).click();
	await page.getByRole('menuitem', { name: 'Remove app' }).click();
	const confirmation = page.getByRole('alertdialog');
	await confirmation.getByRole('button', { name: 'Cancel' }).click();
	await confirmation.waitFor({ state: 'hidden' });
	await button('New profile').click();
	const copyFrom = page.getByLabel('Start from');
	await copyFrom.selectOption('1');
	assert.equal(await copyFrom.inputValue(), '1');
	await page.keyboard.press('Escape');
	// The app page asks for the app again when the build ends; the answer may come after leaving it.
	let answer;
	const left = new Promise((r) => (answer = r));
	const appApi = /\/api\/apps\/1$/;
	await page.route(appApi, async (route) => {
		await left;
		await route.continue();
	});
	const asked = page.waitForRequest(appApi);
	await button('Build').click();
	await asked;
	await page.locator('a[href="/builds/2"]').first().click();
	await page.getByText('Succeeded', { exact: true }).first().waitFor();
	await page.getByRole('heading', { name: 'Build #2' }).waitFor();
	const late = page.waitForResponse(appApi);
	answer();
	await (await late).finished();
	await page.evaluate(() => new Promise((r) => setTimeout(r, 50)));
	await page.unroute(appApi);
	if (width < 768) await button('Menu').click();
	await button('Account menu').click();
	const beforeSignOut = errors.length;
	await page.getByRole('menuitem', { name: 'Sign out' }).click();
	await page.waitForURL('**/login');
	// The apps show while the server is still preparing the repo, which takes seconds after a restart.
	let prepared;
	const preparing = new Promise((r) => (prepared = r));
	await page.route('**/api/public/repo', async (route) => {
		await preparing;
		await route.continue();
	});
	await page.goto('/downloads');
	const details = page.locator('summary').filter({ hasText: /patch(es)? from / });
	await details.first().click();
	await page.getByRole('link', { name: /^Download / }).waitFor();
	await page.getByText('Preparing the F-Droid and Obtainium links').waitFor();
	await shot('downloads-preparing');
	prepared();
	await page.getByText('Preparing the F-Droid and Obtainium links').waitFor({ state: 'hidden' });
	await page.unroute('**/api/public/repo');
	await page.locator('a[href^="https://github.com/"]').first().waitFor();
	await page.getByText('Get updates automatically').click();
	await page.getByText('F-Droid, Droid-ify or Neo Store').waitFor();
	await shot('downloads');
	await button('QR').first().click();
	await page.locator('[role="dialog"] svg[aria-label]').waitFor();
	await page.keyboard.press('Escape');
	const [download] = await Promise.all([
		page.waitForEvent('download'),
		page.getByRole('link', { name: /^Download / }).click()
	]);
	assert.match(download.suggestedFilename(), /\.apk$/);
	assert.ok((await stat(await download.path())).size > 0);
	// The bell may refresh once more just as the session ends.
	assert.deepEqual(errors.filter((e, i) => i < beforeSignOut || e !== '401 /api/notifications'), []);
	console.log(width + 'px: layout, selection, build, logout, QR and download passed');
} finally {
	await browser.close();
}
