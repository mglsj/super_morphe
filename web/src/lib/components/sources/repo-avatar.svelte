<script lang="ts">
	import { cn } from '#lib/utils.js';

	/** The GitHub picture of a repository's owner; its initial while (or if) that can't load. */
	let { repo, class: className }: { repo: string; class?: string } = $props();
	const owner = $derived(repo.split('/')[0]);
	let picture = $derived<'loading' | 'shown' | 'failed'>((void owner, 'loading'));
</script>

<span
	class={cn(
		'bg-section/12 text-section relative grid size-10 shrink-0 place-items-center overflow-hidden rounded-xl font-semibold',
		className
	)}
	aria-hidden="true"
>
	{owner.slice(0, 1).toUpperCase()}
	{#if picture !== 'failed'}
		<img
			src="https://github.com/{encodeURIComponent(owner)}.png?size=96"
			alt=""
			referrerpolicy="no-referrer"
			class={['bg-card absolute inset-0 size-full object-cover transition-opacity', picture === 'loading' && 'opacity-0']}
			onload={() => (picture = 'shown')}
			onerror={() => (picture = 'failed')}
		/>
	{/if}
</span>
