<script lang="ts">
	import { page } from '$app/state';
	import * as Empty from '#lib/components/ui/empty/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import CircleAlert from '@lucide/svelte/icons/circle-alert';
	import SearchX from '@lucide/svelte/icons/search-x';

	const missing = $derived(page.status === 404);
	/** SvelteKit's own words for an unknown address; the pages' say what is missing. */
	const message = $derived(page.error?.message ?? '');
	const title = $derived(
		!missing ? 'Something went wrong' : !message || message === 'Not Found' ? 'Page not found' : message
	);
</script>

<Empty.Root class="mx-auto w-full max-w-lg border">
	<Empty.Header>
		<Empty.Media variant="icon">{#if missing}<SearchX />{:else}<CircleAlert />{/if}</Empty.Media>
		<Empty.Title><h1>{title}</h1></Empty.Title>
		<Empty.Description>
			{missing
				? 'It may have been deleted, or the address is wrong.'
				: "The page couldn't be loaded. Check that the server is running, then try again."}
		</Empty.Description>
	</Empty.Header>
	<Empty.Content>
		<div class="flex flex-wrap justify-center gap-2">
			{#if !missing}<Button onclick={() => location.reload()}>Try again</Button>{/if}
			<Button variant={missing ? 'default' : 'outline'} href="/">Go to the home page</Button>
		</div>
	</Empty.Content>
</Empty.Root>
