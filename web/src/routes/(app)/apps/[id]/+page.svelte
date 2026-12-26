<script lang="ts">
	import Loading from '#lib/components/app/loading.svelte';
	import PageSkeleton from '#lib/components/app/page-skeleton.svelte';
	import AppPage from './app-page.svelte';

	let { data } = $props();
</script>

<!-- Another one starts over, rather than showing the last until its data comes. -->
{#key data.id}
	<Loading data={data.content}>
		{#snippet skeleton()}
			<div class="mx-auto grid max-w-5xl gap-6">
				<PageSkeleton title kind="panels" count={5} />
			</div>
		{/snippet}
		{#snippet children(content)}<AppPage data={content} />{/snippet}
	</Loading>
{/key}
