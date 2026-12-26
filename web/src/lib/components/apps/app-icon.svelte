<script lang="ts">
	import { cn } from '#lib/utils.js';

	/** The app's icon; its colored initial shows until that loads, or when there is none. */
	let {
		name,
		color,
		packageName,
		class: className
	}: { name: string; color: string | null; packageName: string; class?: string } = $props();
	const src = $derived(`/api/icons/${encodeURIComponent(packageName)}`);
	// A new `src` starts over.
	let status = $derived<'loading' | 'loaded' | 'failed'>((void src, 'loading'));
</script>

<div
	class={cn(
		'relative flex size-10 shrink-0 items-center justify-center overflow-hidden rounded-xl text-base font-semibold text-white shadow-sm',
		!color && status !== 'loaded' && 'bg-muted-foreground',
		className
	)}
	style:background-color={status === 'loaded' ? null : color}
	aria-hidden="true"
>
	{#if status !== 'loaded'}{name.slice(0, 1).toUpperCase()}{/if}
	{#if status !== 'failed'}
		<img
			{src}
			alt=""
			loading="lazy"
			class={cn('absolute inset-0 size-full object-cover', status === 'loading' && 'opacity-0')}
			onload={() => (status = 'loaded')}
			onerror={() => (status = 'failed')}
		/>
	{/if}
</div>
