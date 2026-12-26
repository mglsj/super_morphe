<script lang="ts">
	import type { PageData } from './$types';
	import { tick, untrack } from 'svelte';
	import { goto } from '$app/navigation';
	import * as Tabs from '#lib/components/ui/tabs/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Switch } from '#lib/components/ui/switch/index.js';
	import { Label } from '#lib/components/ui/label/index.js';
	import AppIcon from '#lib/components/apps/app-icon.svelte';
	import Disclosure from '#lib/components/app/disclosure.svelte';
	import * as DropdownMenu from '#lib/components/ui/dropdown-menu/index.js';
	import FailedBuild from '#lib/components/apps/failed-build.svelte';
	import PackageChange from '#lib/components/apps/package-change.svelte';
	import ProfileSources from '#lib/components/apps/profile-sources.svelte';
	import ProfileSettings from '#lib/components/apps/profile-settings.svelte';
	import NewProfileDialog from '#lib/components/apps/new-profile-dialog.svelte';
	import ConfirmDialog from '#lib/components/app/confirm-dialog.svelte';
	import ApkFiles from '#lib/components/apps/apk-files.svelte';
	import AppSource from '#lib/components/apps/app-source.svelte';
	import type { AppView } from '#lib/api/gen/AppView.js';
	import type { AppVersions } from '#lib/api/gen/AppVersions.js';
	import BuildList from '#lib/components/builds/build-list.svelte';
	import type { ApkFileView } from '#lib/api/gen/ApkFileView.js';
	import type { BuildView } from '#lib/api/gen/BuildView.js';
	import { api } from '#lib/api/client.js';
	import { withToast } from '#lib/toast.js';
	import { plural } from '#lib/format.js';
	import { selectionStats } from '#lib/selection.js';
	import { isActive } from '#lib/builds.js';
	import { mayHaveBuilt, onServerEvent } from '#lib/events.js';
	import { _RECENT } from './+page.js';
	import type { ProfileView } from '#lib/api/gen/ProfileView.js';
	import type { ProfileSelection } from '#lib/api/gen/ProfileSelection.js';
	import ArrowLeft from '@lucide/svelte/icons/arrow-left';
	import CalendarClock from '@lucide/svelte/icons/calendar-clock';
	import EllipsisVertical from '@lucide/svelte/icons/ellipsis-vertical';
	import FileBox from '@lucide/svelte/icons/file-box';
	import Hammer from '@lucide/svelte/icons/hammer';
	import ListChecks from '@lucide/svelte/icons/list-checks';
	import Trash2 from '@lucide/svelte/icons/trash-2';
	import TriangleAlert from '@lucide/svelte/icons/triangle-alert';

	let { data }: { data: Awaited<PageData['content']> } = $props();

	// Reset from `data` on navigation; reassigned as things change here.
	let selections = $derived<ProfileSelection[]>(data.selections);
	let apks = $derived<ApkFileView[]>(data.apks);
	let builds = $derived<BuildView[]>(data.builds);
	let app = $derived<AppView>(data.app);
	let versions = $derived<AppVersions>(data.versions);
	let tab = $derived(String(data.profileId ?? ''));
	const targets = $derived([
		...new Set(selections.map((s) => s.target_version).filter((v): v is string => v !== null))
	]);
	const offered = $derived(versions.versions.filter((v) => v.stores.length > 0).map((v) => v.version));
	/** A profile targets a version that is neither stored nor offered by a store. */
	const needsApk = $derived(
		targets.some((v) => !apks.some((f) => f.version === v) && !offered.includes(v)) ||
			(app.apk_source === 'upload' && apks.length === 0)
	);
	// Open at first when something is needed from the reader; theirs to close after that.
	let originalOpen = $derived((void data.app.id, untrack(() => needsApk)));
	const from = { upload: 'Uploaded by you', auto: 'From Google Play or APKPure', play: 'From Google Play', apkpure: 'From APKPure' };
	const original = $derived(`${from[app.apk_source]}, ${apks.length ? plural(apks.length, 'APK') + ' stored' : 'none stored yet'}`);
	const automation = (p: ProfileView) =>
		(p.enabled ? 'Rebuilds by itself' : 'Off: builds only when you press Build') +
		(p.publish ? ', published to the F-Droid repo' : '');
	let starting = $state<number | null>(null);

	function missingArm64(s: ProfileSelection, files: ApkFileView[]) {
		if (!s.profile.abis.includes('arm64-v8a')) return false;
		const version = s.target_version ?? files[0]?.version;
		const candidates = files.filter((file) => file.version === version);
		return candidates.length > 0 && candidates.every(({ architectures }) => {
			const abis = architectures.map((a) => a.toLowerCase().replaceAll('_', '-'));
			return abis.includes('armeabi-v7a') && !abis.includes('arm64-v8a');
		});
	}

	async function build(s: ProfileSelection) {
		starting = s.profile.id;
		const b = await withToast(() => api().startBuild(s.profile.id), 'Build queued');
		if (b) builds = [b, ...builds.filter((x) => x.id !== b.id)];
		starting = null;
	}

	/** A failed build again: for the same architecture, with the APKs there are now. */
	async function retry(id: number) {
		const b = await withToast(() => api().rebuild(id), 'Build queued');
		if (b) builds = [b, ...builds.filter((x) => x.id !== b.id)];
	}

	async function showOriginal() {
		originalOpen = true;
		await tick();
		document.getElementById('original-app')?.scrollIntoView({ block: 'start' });
	}

	// The failures at the top change when a build finishes.
	$effect(() => {
		const id = data.app.id;
		// After leaving the page, `data` is the next page's: don't read it when a late answer comes.
		let current = true;
		const off = onServerEvent(async (e) => {
			if (!mayHaveBuilt(e)) return;
			const fresh = await withToast(() => api().app(id));
			if (fresh && current) app = fresh;
		});
		return () => {
			current = false;
			off();
		};
	});

	let deleteApp = $state(false);
	let deleteProfile = $state<ProfileView | null>(null);
	let deleteProfileOpen = $state(false);
	let busy = $state(false);

	async function changed(p: ProfileView) {
		// Sources or version changes alter what the selector resolves.
		const fresh = await withToast(() => api().selection(p.id));
		if (fresh) selections = selections.map((s) => (s.profile.id === p.id ? fresh : s));
	}

	function selectTab(v: string) {
		tab = v;
		history.replaceState(history.state, '', `?profile=${v}`);
	}

	async function added(p: ProfileView) {
		await goto(`/apps/${data.app.id}?profile=${p.id}`, { invalidateAll: true });
	}

	async function removeProfile() {
		if (!deleteProfile) return;
		busy = true;
		if (await withToast(() => api().deleteProfile(deleteProfile!.id), 'Profile deleted')) {
			deleteProfileOpen = false;
			await goto(`/apps/${data.app.id}`, { invalidateAll: true });
		}
		busy = false;
	}

	async function removeApp() {
		busy = true;
		if (await withToast(() => api().deleteApp(data.app.id), `${data.app.name} removed`)) await goto('/apps');
		busy = false;
	}
</script>

<div class="mx-auto grid max-w-5xl gap-6">
	<a href="/apps" class="text-muted-foreground hover:text-foreground flex w-fit items-center gap-1 text-sm">
		<ArrowLeft class="size-4" /> Apps
	</a>

	<div class="flex flex-wrap items-center gap-4">
		<AppIcon name={data.app.name} color={data.app.icon_color} packageName={data.app.package_name} class="size-14 text-xl" />
		<div class="min-w-0 flex-1">
			<h1 class="text-2xl font-semibold tracking-tight">{data.app.name}</h1>
			<p class="text-muted-foreground text-sm wrap-anywhere">{data.app.package_name}</p>
		</div>
		<ConfirmDialog
			bind:open={deleteApp}
			title="Remove {data.app.name}?"
			description="Its profiles, patch selections, uploaded APKs and option files, and builds are deleted."
			confirm="Remove app"
			destructive
			{busy}
			onconfirm={removeApp}
		/>
		<DropdownMenu.Root>
			<DropdownMenu.Trigger>
				{#snippet child({ props })}
					<Button {...props} variant="ghost" size="icon" aria-label="More for {data.app.name}"><EllipsisVertical /></Button>
				{/snippet}
			</DropdownMenu.Trigger>
			<DropdownMenu.Content align="end" class="w-48">
				<DropdownMenu.Group>
					<DropdownMenu.Item variant="destructive" onSelect={() => (deleteApp = true)}><Trash2 /> Remove app</DropdownMenu.Item>
				</DropdownMenu.Group>
			</DropdownMenu.Content>
		</DropdownMenu.Root>
	</div>

	{#each app.failed_builds as f (f.build_id)}
		<FailedBuild
			failed={f}
			packageName={data.app.package_name}
			abi={selections.find((s) => s.profile.id === f.profile_id)?.profile.abis[0]}
			showProfile={selections.length > 1}
			busy={builds.some((b) => b.profile_id === f.profile_id && isActive(b.status))}
			onupload={showOriginal}
			onretry={() => retry(f.build_id)}
		/>
	{/each}

	<Tabs.Root value={tab} onValueChange={selectTab}>
		<div class="flex flex-wrap items-center justify-between gap-3">
			<Tabs.List>
				{#each selections as s (s.profile.id)}
					<Tabs.Trigger value={String(s.profile.id)}>
						{s.profile.name}
						{#if !s.profile.enabled}<span class="text-muted-foreground text-xs">(off)</span>{/if}
					</Tabs.Trigger>
				{/each}
			</Tabs.List>
			<NewProfileDialog appId={data.app.id} profiles={selections.map((s) => s.profile)} onadded={added} />
		</div>

		{#each selections as s (s.profile.id)}
			{@const c = selectionStats(s)}
			<Tabs.Content value={String(s.profile.id)} class="mt-4 grid gap-4">
				<Card.Root>
					<Card.Content class="flex flex-wrap items-center gap-4">
						<div class="flex flex-1 items-center gap-3">
							<span class="bg-section/12 text-section grid size-9 shrink-0 place-items-center rounded-lg"><ListChecks class="size-4.5" /></span>
							<div>
								<div class="font-medium">
									{c.selected} of {plural(c.total, 'patch', 'patches')} selected{#if c.changedOptions}<span class="text-muted-foreground font-normal">, {plural(c.changedOptions, 'option')} changed</span>{/if}
								</div>
								<div class="text-muted-foreground text-sm">
									Builds version {s.target_version ?? 'any'}
									{#if s.profile.version_mode === 'pinned'}<Badge variant="outline" class="ml-1">pinned</Badge>{/if}
								</div>
							</div>
						</div>
						{#if c.warnings}
							<Badge variant="outline" class="border-warning/40 text-warning">
								<TriangleAlert class="size-3" /> Needs review
							</Badge>
						{/if}
						<div class="flex gap-2 max-sm:w-full max-sm:*:flex-1">
							<Button variant="outline" href="/apps/{data.app.id}/profiles/{s.profile.id}">Choose patches</Button>
							<Button
								disabled={starting === s.profile.id || builds.some((b) => b.profile_id === s.profile.id && isActive(b.status))}
								onclick={() => build(s)}
							>
								<Hammer data-icon="inline-start" /> Build
							</Button>
						</div>
					</Card.Content>
					{#if s.package_change}
						<Card.Footer class="text-warning items-start gap-2 border-t text-sm">
							<PackageChange change={s.package_change} original={data.app.package_name} />
						</Card.Footer>
					{/if}
					{#if missingArm64(s, apks)}
						<Card.Footer class="text-warning gap-2 border-t text-sm">
							<TriangleAlert class="size-4 shrink-0" />
							<p role="status">
								ARM64 (arm64-v8a) is selected, but only ARMv7 (armeabi-v7a) is available for this version.
								Upload an ARM64 or universal APK for {s.target_version ?? apks[0]?.version}.
							</p>
						</Card.Footer>
					{/if}
					{#if c.missingBundles.length}
						<Card.Footer class="text-muted-foreground border-t text-sm">
							No patches downloaded yet for {c.missingBundles.join(', ')}. Refresh it on the
							<a class="underline" href="/sources">Patch sources</a> page.
						</Card.Footer>
					{/if}
				</Card.Root>

				<ProfileSources
					profile={s.profile}
					appName={data.app.name}
					sources={data.appSources}
					onchange={(p) => {
						s.profile = p;
						changed(p);
					}}
				/>

				<ProfileSettings
					selection={s}
					onchange={(p) => {
						s.profile = p;
						changed(p);
					}}
				/>

				<Disclosure icon={CalendarClock} title="Automatic updates" summary={automation(s.profile)}>
					<div class="flex items-center justify-between gap-4">
						<Label for="enabled-{s.profile.id}" class="grid gap-1 font-normal">
							<span class="font-medium">Build this profile automatically</span>
							<span class="text-muted-foreground">Rebuild when its patches or the app get an update.</span>
						</Label>
						<Switch
							id="enabled-{s.profile.id}"
							checked={s.profile.enabled}
							onCheckedChange={async (v) => {
								const p = await withToast(() => api().updateProfile(s.profile.id, { enabled: v }));
								if (p) s.profile = p;
							}}
						/>
					</div>
					<div class="flex items-center justify-between gap-4">
						<Label for="publish-{s.profile.id}" class="grid gap-1 font-normal">
							<span class="font-medium">Publish to the F-Droid repo</span>
							<span class="text-muted-foreground">
								Phones get its last 3 builds through F-Droid clients and Obtainium. One profile per app.
							</span>
						</Label>
						<Switch
							id="publish-{s.profile.id}"
							checked={s.profile.publish}
							onCheckedChange={async (v) => {
								const p = await withToast(() => api().updateProfile(s.profile.id, { publish: v }));
								if (!p) return;
								s.profile = p;
								// The server unpublishes the app's other profiles.
								if (v) for (const o of selections) if (o !== s) o.profile.publish = false;
							}}
						/>
					</div>
					{#if selections.length > 1}
						<div class="border-t pt-4">
							<Button
								variant="destructive"
								size="sm"
								onclick={() => {
									deleteProfile = s.profile;
									deleteProfileOpen = true;
								}}
							>
								<Trash2 data-icon="inline-start" /> Delete profile {s.profile.name}
							</Button>
						</div>
					{/if}
				</Disclosure>
			</Tabs.Content>
		{/each}
	</Tabs.Root>

	<Disclosure id="original-app" flush icon={FileBox} title="Original app" summary={original} bind:open={originalOpen}>
		{#snippet badge()}
			{#if needsApk}
				<Badge variant="outline" class="border-warning/40 text-warning"><TriangleAlert /> Needs an APK</Badge>
			{:else if app.check_error && app.apk_source !== 'upload'}
				<Badge variant="outline" class="border-warning/40 text-warning"><TriangleAlert /> Check failed</Badge>
			{/if}
		{/snippet}
		<div class="divide-y">
			<AppSource bind:app bind:versions {targets} />

			<ApkFiles
				appId={data.app.id}
				packageName={data.app.package_name}
				abi={app.profiles[0]?.abis[0]}
				bind:files={apks}
				{targets}
				{offered}
				onadded={async () => {
					const [a, v] = await Promise.all([api().app(data.app.id), api().appVersions(data.app.id)]);
					app = a;
					versions = v;
				}}
			/>
		</div>
	</Disclosure>

	<section class="grid gap-3">
		<div class="flex items-center justify-between">
			<h2 class="text-lg font-semibold tracking-tight">Recent builds</h2>
			<Button variant="ghost" size="sm" href="/builds?app={data.app.id}">All builds</Button>
		</div>
		<BuildList bind:builds filter={{ app_id: data.app.id, limit: _RECENT }} showApp={false} />
	</section>
</div>

<ConfirmDialog
	bind:open={deleteProfileOpen}
	title="Delete profile {deleteProfile?.name}?"
	description="Its patch selection, options, uploaded files and builds are deleted."
	confirm="Delete profile"
	destructive
	{busy}
	onconfirm={removeProfile}
/>
