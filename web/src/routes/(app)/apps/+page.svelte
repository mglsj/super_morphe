<script lang="ts">
	import Loading from '#lib/components/app/loading.svelte';
	import PageSkeleton from '#lib/components/app/page-skeleton.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import AddAppDialog from '#lib/components/apps/add-app-dialog.svelte';
	import AppGrid from './app-grid.svelte';
	import Smartphone from '@lucide/svelte/icons/smartphone';

	let { data } = $props();
</script>

<div class="mx-auto grid max-w-5xl gap-6">
	<PageHeader icon={Smartphone} title="Apps" description="Open an app to choose its patches and build it.">
		{#snippet actions()}<AddAppDialog />{/snippet}
	</PageHeader>
	<Loading data={data.content}>
		{#snippet skeleton()}<PageSkeleton kind="cards" count={6} />{/snippet}
		{#snippet children(content)}<AppGrid data={content} />{/snippet}
	</Loading>
</div>
