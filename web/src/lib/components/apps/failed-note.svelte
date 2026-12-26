<script lang="ts">
	import { neededApk } from '#lib/builds.js';
	import type { FailedBuild } from '#lib/api/gen/FailedBuild.js';
	import CircleX from '@lucide/svelte/icons/circle-x';
	import FileUp from '@lucide/svelte/icons/file-up';

	/** What went wrong in a few words, for lists; the app's page has the rest. */
	let { failed }: { failed: FailedBuild } = $props();

	const apk = $derived(neededApk(failed));
</script>

<div class={['flex w-full min-w-0 items-start gap-2 rounded-md p-2 text-xs', failed.needs_apk ? 'bg-warning/10' : 'bg-destructive/10']}>
	{#if failed.needs_apk}
		<FileUp class="text-warning mt-px size-3.5 shrink-0" />
		<div class="min-w-0">
			<div class="text-warning font-medium">{failed.apk_ready ? 'APK uploaded, ready to try again' : 'Needs an APK from you'}</div>
			{#if apk}<div class="wrap-anywhere">{apk}</div>{/if}
		</div>
	{:else}
		<CircleX class="text-destructive mt-px size-3.5 shrink-0" />
		<div class="min-w-0">
			<div class="text-destructive font-medium">Last build failed{failed.abi ? ` (${failed.abi})` : ''}</div>
			{#if failed.error}<div class="line-clamp-2 wrap-anywhere">{failed.error}</div>{/if}
		</div>
	{/if}
</div>
