<script lang="ts">
	import * as Alert from '#lib/components/ui/alert/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { neededApk } from '#lib/builds.js';
	import { timeAgo } from '#lib/format.js';
	import { apkMirrorUrl } from '#lib/stores.js';
	import type { FailedBuild } from '#lib/api/gen/FailedBuild.js';
	import CircleX from '@lucide/svelte/icons/circle-x';
	import ExternalLink from '@lucide/svelte/icons/external-link';
	import FileUp from '@lucide/svelte/icons/file-up';
	import RotateCw from '@lucide/svelte/icons/rotate-cw';
	import Upload from '@lucide/svelte/icons/upload';

	let {
		failed,
		packageName,
		abi,
		showProfile = false,
		busy = false,
		onupload,
		onretry
	}: {
		failed: FailedBuild;
		packageName: string;
		/** The architecture to get when the build was for all of the profile's. */
		abi?: string;
		/** Name the profile, when the app has several. */
		showProfile?: boolean;
		/** A build of the profile is waiting or running. */
		busy?: boolean;
		onupload: () => void;
		onretry: () => void;
	} = $props();

	const apk = $derived(neededApk(failed));
	const waiting = $derived(failed.needs_apk && !failed.apk_ready);
	const what = $derived([showProfile ? failed.profile_name : null, failed.abi].filter(Boolean).join(', '));
</script>

<Alert.Root variant={failed.needs_apk ? 'default' : 'destructive'} class={failed.needs_apk ? 'border-warning/40 bg-warning/10' : 'border-destructive/40'}>
	{#if failed.needs_apk}<FileUp class="text-warning!" />{:else}<CircleX />{/if}
	<Alert.Title class={failed.needs_apk ? 'text-warning' : ''}>
		{waiting ? 'Needs an APK from you' : failed.needs_apk ? 'The APK is here, try again' : 'Last build failed'}{what ? ` (${what})` : ''}
	</Alert.Title>
	<Alert.Description class="grid gap-3">
		{#if waiting}
			<div class="text-foreground wrap-anywhere">
				The stores don't have the original app this build needs{#if apk}: <strong class="font-medium">{apk}</strong>{/if}.
				{failed.version_code !== null ? 'Download exactly that one' : 'Download it'} and upload it here.
			</div>
		{/if}
		{#if failed.error}
			{#if failed.needs_apk && (failed.version_code !== null || failed.apk_ready)}
				<details class="text-muted-foreground">
					<summary class="w-fit cursor-pointer">Full error</summary>
					<p class="mt-1 wrap-anywhere">{failed.error}</p>
				</details>
			{:else}
				<!-- Without a known version code, the error is what says which build to get. -->
				<div class="wrap-anywhere">{failed.error}</div>
			{/if}
		{/if}
		<div class="flex flex-wrap items-center gap-2">
			{#if waiting}
				<Button size="sm" onclick={onupload}><Upload data-icon="inline-start" /> Upload APK</Button>
				<Button variant="outline" size="sm" class="no-underline!" href={apkMirrorUrl(packageName, failed.version, failed.abi ?? abi, failed.version_code)} target="_blank" rel="noopener noreferrer">
					Find it on APKMirror <ExternalLink data-icon="inline-end" />
				</Button>
			{/if}
			<Button variant={failed.apk_ready ? 'default' : 'outline'} size="sm" disabled={busy} onclick={onretry}>
				<RotateCw data-icon="inline-start" /> Try again
			</Button>
			<a class="text-muted-foreground text-sm underline underline-offset-4" href="/builds/{failed.build_id}">
				Build #{failed.build_id}{failed.finished_at !== null ? `, ${timeAgo(failed.finished_at)}` : ''}
			</a>
		</div>
	</Alert.Description>
</Alert.Root>
