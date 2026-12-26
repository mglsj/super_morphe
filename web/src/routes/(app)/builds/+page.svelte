<script lang="ts">
	import Loading from '#lib/components/app/loading.svelte';
	import PageSkeleton from '#lib/components/app/page-skeleton.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import Hammer from '@lucide/svelte/icons/hammer';
	import Builds from './builds.svelte';

	let { data } = $props();
</script>

<!-- Another one starts over, rather than showing the last until its data comes. -->
{#key data.id}
	<Loading data={data.content}>
		{#snippet skeleton()}
			<div class="mx-auto grid max-w-5xl gap-6">
				<PageHeader icon={Hammer} title="Builds" description={data.id ? undefined : 'One runs at a time; the rest wait their turn.'} />
				<PageSkeleton kind="rows" count={8} />
			</div>
		{/snippet}
		{#snippet children(content)}<Builds data={content} />{/snippet}
	</Loading>
{/key}
