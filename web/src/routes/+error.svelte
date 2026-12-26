<script lang="ts">
	import ErrorView from '#lib/components/app/error-view.svelte';
	import { page } from '$app/state';
</script>

<svelte:head><title>{page.status === 404 ? 'Not found' : 'Error'} · SuperMorphe</title></svelte:head>

<main class="grid min-h-svh place-items-center p-6"><ErrorView /></main>
