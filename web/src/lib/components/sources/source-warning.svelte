<script lang="ts">
	import * as Alert from '#lib/components/ui/alert/index.js';
	import { warningText } from '#lib/sources.js';
	import type { SourceView } from '#lib/api/gen/SourceView.js';
	import TriangleAlert from '@lucide/svelte/icons/triangle-alert';

	let { source }: { source: Pick<SourceView, 'warning' | 'last_activity_at'> } = $props();
	const text = $derived(source.warning && warningText(source.warning, source.last_activity_at));
</script>

{#if text}
	<Alert.Root class="border-warning/40 bg-warning/10">
		<TriangleAlert class="text-warning" />
		<Alert.Title>{text.title}</Alert.Title>
		<Alert.Description>{text.detail}</Alert.Description>
	</Alert.Root>
{/if}
