<script lang="ts">
	import type { Component, Snippet } from 'svelte';

	let {
		icon: Icon,
		title,
		description,
		actions
	}: { icon: Component; title: string; description?: string; actions?: Snippet } = $props();
</script>

<div class="flex flex-wrap items-center justify-between gap-4">
	<div class="icon-host flex min-w-0 items-center gap-3">
		<span class="bg-section/12 text-section grid size-11 shrink-0 place-items-center rounded-xl"><Icon class="size-5.5" /></span>
		<div class="min-w-0">
			<h1 class="text-2xl font-semibold tracking-tight">{title}</h1>
			{#if description}<p class="text-muted-foreground text-sm">{description}</p>{/if}
		</div>
	</div>
	{#if actions}<div class="flex flex-wrap gap-2">{@render actions()}</div>{/if}
</div>
