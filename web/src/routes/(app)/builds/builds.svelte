<script lang="ts">
	import type { PageData } from './$types';
	import { Button } from '#lib/components/ui/button/index.js';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import Hammer from '@lucide/svelte/icons/hammer';
	import BuildList from '#lib/components/builds/build-list.svelte';
	import { api } from '#lib/api/client.js';
	import { withToast } from '#lib/toast.js';
	import type { BuildView } from '#lib/api/gen/BuildView.js';
	import { _PAGE as PAGE } from './+page.js';

	let { data }: { data: Awaited<PageData['content']> } = $props();

	let builds = $derived<BuildView[]>(data.builds);
	let more = $derived(data.builds.length === PAGE);
	let loading = $state(false);

	async function loadMore() {
		loading = true;
		const before = builds.at(-1)?.id;
		const next = await withToast(() => api().builds({ app_id: data.appId, before, limit: PAGE }));
		if (next) {
			builds = [...builds, ...next];
			more = next.length === PAGE;
		}
		loading = false;
	}
</script>

<div class="mx-auto grid max-w-5xl gap-6">
	<PageHeader
		icon={Hammer}
		title={data.app ? `Builds of ${data.app.name}` : 'Builds'}
		description={data.app ? undefined : 'One runs at a time; the rest wait their turn.'}
	>
		{#snippet actions()}
			{#if data.app}<Button variant="outline" href="/builds">Show all builds</Button>{/if}
		{/snippet}
	</PageHeader>
	<!-- Paging keeps only the first page live; older pages don't change. -->
	<BuildList
		bind:builds
		filter={{ app_id: data.appId, limit: Math.max(PAGE, builds.length) }}
		empty="No builds yet. Start one from an app's page."
	/>
	{#if more}
		<Button variant="outline" class="justify-self-center" disabled={loading} onclick={loadMore}>Load more</Button>
	{/if}
</div>
