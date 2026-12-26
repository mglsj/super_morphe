<script lang="ts">
	import { Skeleton } from '#lib/components/ui/skeleton/index.js';

	let {
		kind,
		title = false,
		count = 4
	}: {
		/** The shape of what is coming. */
		kind: 'cards' | 'rows' | 'panels' | 'dashboard';
		/** Also stand in for a heading that needs the data: a way back, an icon and a name. */
		title?: boolean;
		count?: number;
	} = $props();
</script>

<div class="late grid gap-6" aria-hidden="true">
	{#if title}
		<div class="grid gap-4">
			<Skeleton class="h-4 w-20" />
			<div class="flex items-center gap-4">
				<Skeleton class="size-14 shrink-0 rounded-xl" />
				<div class="grid flex-1 gap-2">
					<Skeleton class="h-6 w-48 max-w-full" />
					<Skeleton class="h-4 w-64 max-w-full" />
				</div>
			</div>
		</div>
	{/if}

	{#if kind === 'dashboard'}
		<div class="grid grid-cols-2 gap-3 @3xl/main:grid-cols-4 lg:gap-4">
			{#each { length: 4 }, i (i)}<Skeleton class="h-32 rounded-xl" />{/each}
		</div>
		<Skeleton class="h-72 rounded-xl" />
	{/if}

	{#if kind === 'cards'}
		<div class="grid gap-3 sm:grid-cols-2 lg:grid-cols-3">
			{#each { length: count }, i (i)}<Skeleton class="h-28 rounded-lg" />{/each}
		</div>
	{:else if kind === 'panels'}
		<div class="grid gap-3">
			{#each { length: count }, i (i)}<Skeleton class="h-17 rounded-xl" />{/each}
		</div>
	{:else}
		<div class="divide-y rounded-xl border">
			{#each { length: count }, i (i)}
				<div class="flex items-center gap-3 p-4">
					<Skeleton class="size-10 shrink-0" />
					<div class="grid flex-1 gap-2">
						<Skeleton class="h-4 w-40 max-w-full" />
						<Skeleton class="h-3 w-56 max-w-full" />
					</div>
				</div>
			{/each}
		</div>
	{/if}
</div>

<style>
	/* Most answers come at once: only slow ones are worth showing a wait for. */
	.late {
		animation: appear 150ms 150ms ease-out both;
	}
	@keyframes appear {
		from {
			opacity: 0;
		}
	}
</style>
