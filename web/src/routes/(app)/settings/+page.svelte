<script lang="ts">
	import Loading from '#lib/components/app/loading.svelte';
	import PageSkeleton from '#lib/components/app/page-skeleton.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import Settings from '@lucide/svelte/icons/settings';
	import SettingsPage from './settings.svelte';

	let { data } = $props();
</script>

<Loading data={data.content}>
	{#snippet skeleton()}
		<div class="mx-auto grid max-w-3xl gap-6">
			<PageHeader icon={Settings} title="Settings" />
			<PageSkeleton kind="panels" count={8} />
		</div>
	{/snippet}
	{#snippet children(content)}<SettingsPage data={content} />{/snippet}
</Loading>
