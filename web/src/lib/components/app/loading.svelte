<script lang="ts" generics="T">
	import type { Snippet } from 'svelte';
	import ErrorView from './error-view.svelte';

	let {
		data,
		skeleton,
		children
	}: {
		data: Promise<T>;
		/** Stands in for the content until its data comes. Not shown again when `data` changes. */
		skeleton: Snippet;
		children: Snippet<[T]>;
	} = $props();
</script>

<svelte:boundary>
	{@render children(await data)}
	{#snippet pending()}
		<div data-loading class="contents">
			<span role="status" class="sr-only">Loading…</span>
			{@render skeleton()}
		</div>
	{/snippet}
	<!-- SvelteKit puts what went wrong in `page.error`, as it does for `load`. -->
	{#snippet failed()}<ErrorView />{/snippet}
</svelte:boundary>
