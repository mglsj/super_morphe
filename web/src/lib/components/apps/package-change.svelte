<script lang="ts">
	import type { PackageChange } from '#lib/api/gen/PackageChange.js';
	import TriangleAlert from '@lucide/svelte/icons/triangle-alert';

	/** The next build won't update the app on phones. `original` is the unpatched app's package. */
	let { change, original }: { change: PackageChange; original: string } = $props();
</script>

<TriangleAlert class="mt-0.5 size-4 shrink-0" />
<div role="status" class="grid gap-1">
	{#if change.expected}
		<p class="font-medium">This build will be a separate app</p>
		<p class="text-muted-foreground wrap-anywhere">
			It will install as {change.expected}, not {change.current}, so it won't update the one on your phone.
			{#if change.expected === original}It also can't be installed while the original app is on the phone.{/if}
		</p>
	{:else}
		<p class="font-medium">This build may be a separate app</p>
		<p class="text-muted-foreground wrap-anywhere">
			The patches that set the app's package name changed. To keep updating the app on your phone, look for a package
			name option under Choose patches and set it to {change.current}.
		</p>
	{/if}
</div>
