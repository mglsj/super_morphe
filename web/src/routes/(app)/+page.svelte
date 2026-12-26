<script lang="ts">
	import Loading from '#lib/components/app/loading.svelte';
	import PageSkeleton from '#lib/components/app/page-skeleton.svelte';
	import Dashboard from './dashboard.svelte';

	let { data } = $props();
</script>

<Loading data={data.content}>
	{#snippet skeleton()}
		<div class="mx-auto grid max-w-screen-2xl gap-6">
			<h1 class="sr-only">Dashboard</h1>
			<PageSkeleton kind="dashboard" />
		</div>
	{/snippet}
	{#snippet children(content)}<Dashboard data={content} />{/snippet}
</Loading>
