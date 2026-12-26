<script lang="ts">
	import * as Card from '#lib/components/ui/card/index.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import { Label } from '#lib/components/ui/label/index.js';
	import RepoAvatar from '#lib/components/sources/repo-avatar.svelte';
	import { api } from '#lib/api/client.js';
	import { withToast } from '#lib/toast.js';
	import { plural } from '#lib/format.js';
	import { warningLabel, warningText } from '#lib/sources.js';
	import type { ProfileView } from '#lib/api/gen/ProfileView.js';
	import type { SourceForApp } from '#lib/api/gen/SourceForApp.js';
	import TriangleAlert from '@lucide/svelte/icons/triangle-alert';

	let {
		profile,
		appName,
		sources,
		onchange
	}: {
		profile: ProfileView;
		appName: string;
		/** The enabled sources, the most useful to the app first. */
		sources: SourceForApp[];
		onchange: (p: ProfileView) => void;
	} = $props();

	const made = $derived(sources.filter((s) => s.patch_count > 0 && !s.left_out));
	const universal = $derived(sources.filter((s) => s.patch_count === 0 && s.universal_patch_count > 0));
	const unknown = $derived(sources.filter((s) => !s.downloaded));
	/** Sources with nothing for the app, or told to leave it out. */
	const hidden = $derived(sources.length - made.length - universal.length - unknown.length);

	async function toggle(id: number, on: boolean) {
		const source_ids = on ? [...profile.source_ids, id] : profile.source_ids.filter((s) => s !== id);
		const updated = await withToast(() => api().updateProfile(profile.id, { source_ids }));
		if (updated) onchange(updated);
	}
</script>

{#snippet row(s: SourceForApp, offer: string, strong: boolean)}
	{@const on = profile.source_ids.includes(s.id)}
	<Label
		class={[
			'flex cursor-pointer items-center gap-3 rounded-lg border px-3 py-2.5 font-normal transition-colors',
			strong && on ? 'border-section/40 bg-section/8' : 'hover:bg-muted/50'
		]}
	>
		<Checkbox checked={on} onCheckedChange={(v) => toggle(s.id, v)} aria-label={s.name} />
		{#if strong}<RepoAvatar repo={s.repo} class="size-8 rounded-lg text-sm" />{/if}
		<span class="grid min-w-0 flex-1 gap-0.5">
			<span class="truncate font-medium">{s.name}</span>
			<span class={strong ? 'text-section' : 'text-muted-foreground'}>{offer}</span>
		</span>
		{#if s.warning}
			<Badge variant="outline" class="border-warning/40 text-warning" title={warningText(s.warning, s.last_activity_at).detail}>
				<TriangleAlert />
				{warningLabel[s.warning]}
			</Badge>
		{/if}
	</Label>
{/snippet}

<Card.Root>
	<Card.Header>
		<Card.Title>Patch sources</Card.Title>
		<Card.Description>Where this profile takes its patches from.</Card.Description>
	</Card.Header>
	<Card.Content class="grid gap-4">
		{#if made.length}
			<div class="grid gap-2">
				{#each made as s (s.id)}
					{@render row(s, `${plural(s.patch_count, 'patch', 'patches')} for ${appName}`, true)}
				{/each}
			</div>
		{:else}
			<p class="text-muted-foreground">None of your sources has patches made for {appName}.</p>
		{/if}
		{#if universal.length}
			<div class="grid gap-2">
				<h3 class="text-muted-foreground">Only patches that work on any app</h3>
				{#each universal as s (s.id)}
					{@render row(s, plural(s.universal_patch_count, 'general patch', 'general patches'), false)}
				{/each}
			</div>
		{/if}
		{#if unknown.length}
			<div class="grid gap-2">
				<h3 class="text-muted-foreground">Not downloaded yet</h3>
				{#each unknown as s (s.id)}{@render row(s, 'Download its patches to see what it offers', false)}{/each}
			</div>
		{/if}
		{#if hidden > 0}
			<p class="text-muted-foreground">
				{plural(hidden, 'other source')}
				{hidden === 1 ? 'has' : 'have'} nothing for {appName}, or {hidden === 1 ? 'leaves' : 'leave'} it out. Change that on the
				<a class="underline" href="/sources">Patch sources</a> page.
			</p>
		{/if}
	</Card.Content>
</Card.Root>
