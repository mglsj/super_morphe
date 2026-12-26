<script lang="ts">
	import * as Dialog from '#lib/components/ui/dialog/index.js';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import { Skeleton } from '#lib/components/ui/skeleton/index.js';
	import SourceSetup from './source-setup.svelte';
	import { api, errorMessage } from '#lib/api/client.js';
	import type { SourceDetails } from '#lib/api/gen/SourceDetails.js';
	import type { SourceView } from '#lib/api/gen/SourceView.js';

	let {
		open = $bindable(false),
		source,
		onchange
	}: { open?: boolean; source: SourceView; onchange: (s: SourceView) => void } = $props();

	// Asked for on each opening, so it shows the current bundle.
	const details = $derived<Promise<SourceDetails> | null>(open ? api().sourceDetails(source.id) : null);
</script>

<Dialog.Root bind:open>
	<Dialog.Content class="max-h-[92svh] overflow-y-auto sm:max-w-lg">
		<Dialog.Header>
			<Dialog.Title>{source.name}</Dialog.Title>
			<Dialog.Description class="sr-only">Choose which apps use this patch source.</Dialog.Description>
		</Dialog.Header>
		{#await details}
			<Skeleton class="h-14 w-full" />
			<Skeleton class="h-56 w-full" />
		{:then d}
			{#if d}
				<SourceSetup
					details={d}
					save="Save apps"
					onsaved={(s) => {
						onchange(s);
						open = false;
					}}
				/>
			{/if}
		{:catch e}
			<Alert.Root variant="destructive"><Alert.Description>{errorMessage(e)}</Alert.Description></Alert.Root>
		{/await}
	</Dialog.Content>
</Dialog.Root>
