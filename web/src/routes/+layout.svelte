<script lang="ts">
	import './layout.css';
	import logo from '#lib/assets/logo.svg';
	import { ModeWatcher } from 'mode-watcher';
	import { Toaster } from '#lib/components/ui/sonner/index.js';
	import type { LayoutProps } from './$types';

	let { children }: LayoutProps = $props();
</script>

<svelte:head>
	<link rel="icon" type="image/svg+xml" href={logo} />
	<title>SuperMorphe</title>
</svelte:head>

<ModeWatcher />
<Toaster richColors />
{@render children()}
