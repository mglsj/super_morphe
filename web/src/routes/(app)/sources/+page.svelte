<script lang="ts">
	import Loading from '#lib/components/app/loading.svelte';
	import PageSkeleton from '#lib/components/app/page-skeleton.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import Package from '@lucide/svelte/icons/package';
	import Sources from './sources.svelte';

	let { data } = $props();
</script>

<Loading data={data.content}>
	{#snippet skeleton()}
		<div class="mx-auto grid max-w-5xl gap-6">
			<PageHeader icon={Package} title="Patch sources" description="Where patches come from. Pick the apps you want from each." />
			<PageSkeleton kind="panels" count={3} />
		</div>
	{/snippet}
	{#snippet children(content)}<Sources data={content} />{/snippet}
</Loading>
