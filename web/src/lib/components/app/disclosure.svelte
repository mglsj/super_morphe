<script lang="ts">
	import { tick, type Component, type Snippet } from 'svelte';
	import { page } from '$app/state';
	import ChevronDown from '@lucide/svelte/icons/chevron-down';
	import { cn } from '#lib/utils.js';

	let {
		id,
		icon: Icon,
		title,
		summary,
		badge,
		open = $bindable(false),
		flush = false,
		hue,
		children
	}: {
		/** Also opens it when the address ends in `#id`. */
		id?: string;
		icon: Component;
		title: string;
		/** The current state in a few words, so it needn't be opened to check. */
		summary?: string;
		badge?: Snippet;
		open?: boolean;
		/** No padding: the content brings its own. */
		flush?: boolean;
		/** The part of the app it is about, for its colour; the page's own by default. */
		hue?: 'home' | 'apps' | 'sources' | 'builds' | 'downloads' | 'settings';
		children: Snippet;
	} = $props();

	let element: HTMLDetailsElement;

	// Links such as /settings#keys lead inside: open it and bring it into view.
	$effect(() => {
		if (!id || page.url.hash !== '#' + id) return;
		open = true;
		void tick().then(() => element?.scrollIntoView({ block: 'start' }));
	});
</script>

<details {id} data-section={hue} bind:this={element} bind:open class="disclosure ring-foreground/10 bg-card min-w-0 overflow-hidden rounded-xl text-sm ring-1">
	<summary
		class="hover:bg-muted/50 focus-visible:ring-ring/50 flex cursor-pointer items-center gap-3 rounded-xl px-4 py-3 outline-none select-none focus-visible:ring-3 focus-visible:ring-inset"
	>
		<span class="bg-section/12 text-section grid size-9 shrink-0 place-items-center rounded-lg"><Icon class="size-4.5" /></span>
		<span class="grid min-w-0 flex-1 gap-0.5">
			<span class="text-base leading-snug font-medium">{title}</span>
			{#if summary}<span class="text-muted-foreground wrap-anywhere">{summary}</span>{/if}
		</span>
		{@render badge?.()}
		<ChevronDown class="disclosure-chevron text-muted-foreground size-4 shrink-0" />
	</summary>
	<div class={cn('border-t', !flush && 'grid gap-4 p-4')}>{@render children()}</div>
</details>
