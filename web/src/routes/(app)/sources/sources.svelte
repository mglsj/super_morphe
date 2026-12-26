<script lang="ts">
	import type { PageData } from './$types';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import Package from '@lucide/svelte/icons/package';
	import CommunityPatches from '#lib/components/sources/community-patches.svelte';
	import SourceCard from '#lib/components/sources/source-card.svelte';
	import AddSourceDialog from '#lib/components/sources/add-source-dialog.svelte';
	import type { SourceView } from '#lib/api/gen/SourceView.js';

	let { data }: { data: Awaited<PageData['content']> } = $props();
	let sources = $derived<SourceView[]>(data.sources);

	const replace = (s: SourceView) => (sources = sources.map((x) => (x.id === s.id ? s : x)));
	const ondelete = (id: number) => (sources = sources.filter((s) => s.id !== id));
</script>

<div class="mx-auto grid max-w-5xl gap-6">
	<PageHeader icon={Package} title="Patch sources" description="Where patches come from. Pick the apps you want from each.">
		{#snippet actions()}
			<CommunityPatches />
			<AddSourceDialog onadded={(s) => (sources = [...sources, s])} onchange={replace} {ondelete} />
		{/snippet}
	</PageHeader>
	{#each sources as source (source.id)}
		<SourceCard {source} onchange={replace} {ondelete} />
	{/each}
</div>
