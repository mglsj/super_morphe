<script lang="ts">
	import { SvelteSet } from 'svelte/reactivity';
	import type { Snippet } from 'svelte';
	import * as InputGroup from '#lib/components/ui/input-group/index.js';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import { Label } from '#lib/components/ui/label/index.js';
	import { Switch } from '#lib/components/ui/switch/index.js';
	import AppIcon from '#lib/components/apps/app-icon.svelte';
	import RepoAvatar from './repo-avatar.svelte';
	import SourceWarning from './source-warning.svelte';
	import { api, errorMessage } from '#lib/api/client.js';
	import { identifier } from '#lib/forms.js';
	import { plural, timeAgo } from '#lib/format.js';
	import type { SourceApp } from '#lib/api/gen/SourceApp.js';
	import type { SourceDetails } from '#lib/api/gen/SourceDetails.js';
	import type { SourceView } from '#lib/api/gen/SourceView.js';
	import Search from '@lucide/svelte/icons/search';
	import Star from '@lucide/svelte/icons/star';
	import History from '@lucide/svelte/icons/history';
	import Blocks from '@lucide/svelte/icons/blocks';
	import ShieldCheck from '@lucide/svelte/icons/shield-check';
	import ShieldAlert from '@lucide/svelte/icons/shield-alert';
	import ExternalLink from '@lucide/svelte/icons/external-link';

	let {
		details,
		save: saveLabel,
		onsaved,
		secondary
	}: {
		details: SourceDetails;
		/** What the main button says. */
		save: string;
		onsaved: (s: SourceView) => void;
		/** A second action, left of the main one. */
		secondary?: Snippet<[boolean]>;
	} = $props();

	const source = $derived(details.source);
	// Start from what the server has; edited here until saved.
	let used = $derived(new SvelteSet(details.apps.filter((a) => a.used).map((a) => a.package_name)));
	let includeNew = $derived(details.include_new_apps);
	let query = $state('');
	let busy = $state(false);
	let error = $state<string | null>(null);

	const label = (a: SourceApp) => a.name ?? a.package_name;
	const shown = $derived.by(() => {
		const q = query.trim().toLowerCase();
		return details.apps.filter((a) => !q || label(a).toLowerCase().includes(q) || a.package_name.toLowerCase().includes(q));
	});
	const allShown = $derived(shown.length > 0 && shown.every((a) => used.has(a.package_name)));
	/** Added apps that would stop getting this source's patches. */
	const losing = $derived(details.apps.filter((a) => a.app_id !== null && a.used && !used.has(a.package_name)));

	function set(apps: SourceApp[], on: boolean) {
		for (const a of apps) {
			if (on) used.add(a.package_name);
			else used.delete(a.package_name);
		}
	}

	async function save() {
		busy = true;
		error = null;
		try {
			const d = await api().setSourceApps(source.id, { include_new_apps: includeNew, used: [...used] });
			onsaved(d.source);
		} catch (e) {
			error = errorMessage(e);
		} finally {
			busy = false;
		}
	}
</script>

<div class="flex items-start gap-3">
	<RepoAvatar repo={source.repo} class="size-12 text-lg" />
	<div class="min-w-0 flex-1">
		<a
			class="text-muted-foreground hover:text-foreground inline-flex max-w-full items-center gap-1 text-sm wrap-anywhere hover:underline"
			href="https://github.com/{source.repo}"
			target="_blank"
			rel="noreferrer"
		>
			{source.repo}
			<ExternalLink class="size-3.5 shrink-0" />
		</a>
		<p class="mt-0.5 line-clamp-3">
			{source.description ?? details.manifest?.description ?? 'This repository has no description.'}
		</p>
	</div>
</div>

<ul class="flex flex-wrap gap-x-5 gap-y-1.5 [&_svg]:size-4 [&_svg]:shrink-0 [&>li]:flex [&>li]:items-center [&>li]:gap-1.5">
	{#if source.bundle}
		<li><Blocks class="text-section" /> {plural(source.bundle.patch_count, 'patch', 'patches')}, {source.bundle.version}</li>
	{/if}
	{#if source.last_activity_at !== null}
		<li><History class="text-section" /> Updated {timeAgo(source.last_activity_at)}</li>
	{/if}
	{#if source.stars !== null}
		<li><Star class="text-section" /> {plural(source.stars, 'star')}</li>
	{/if}
	{#if source.pinned_signer}
		<li><ShieldCheck class="text-success" /> Signed</li>
	{:else if source.bundle}
		<li title="Nothing proves later releases come from the same author"><ShieldAlert class="text-warning" /> Not signed</li>
	{/if}
</ul>

<SourceWarning {source} />

{#if error}
	<Alert.Root variant="destructive"><Alert.Description>{error}</Alert.Description></Alert.Root>
{/if}

{#if details.apps.length}
	<section class="grid min-h-0 gap-2" aria-label="Apps">
		<div class="flex flex-wrap items-center justify-between gap-2">
			<h3 class="font-medium">Apps to use <span class="text-muted-foreground font-normal">{used.size} of {details.apps.length}</span></h3>
			<Button variant="ghost" size="sm" disabled={!shown.length} onclick={() => set(shown, !allShown)}>
				{allShown ? 'Deselect all' : 'Select all'}
			</Button>
		</div>
		{#if details.apps.length > 6}
			<InputGroup.Root>
				<InputGroup.Input type="search" placeholder="Search apps" aria-label="Search apps" {...identifier} bind:value={query} />
				<InputGroup.Addon><Search /></InputGroup.Addon>
			</InputGroup.Root>
		{/if}
		<ul class="max-h-[34svh] divide-y overflow-y-auto rounded-lg border">
			{#each shown as a (a.package_name)}
				{@const on = used.has(a.package_name)}
				<li>
					<Label
						class={['hover:bg-muted/50 flex cursor-pointer items-center gap-3 px-3 py-2 font-normal transition-opacity', !on && 'opacity-60']}
					>
						<Checkbox checked={on} onCheckedChange={(v) => set([a], v)} aria-label={label(a)} />
						<AppIcon name={label(a)} color={a.icon_color} packageName={a.package_name} class="size-8 rounded-lg text-sm" />
						<span class="grid min-w-0 flex-1 gap-0.5">
							<span class="flex items-center gap-1.5">
								<span class="truncate font-medium">{label(a)}</span>
								{#if a.is_new}<Badge class="bg-section/12 text-section">New</Badge>{/if}
								{#if a.app_id !== null}<Badge variant="secondary">On your server</Badge>{/if}
							</span>
							{#if a.name}<span class="text-muted-foreground truncate text-xs">{a.package_name}</span>{/if}
						</span>
						<span class="text-muted-foreground shrink-0 text-xs tabular-nums">{plural(a.patch_count, 'patch', 'patches')}</span>
					</Label>
				</li>
			{:else}
				<li class="text-muted-foreground px-3 py-6 text-center">No app matches “{query}”.</li>
			{/each}
		</ul>
	</section>
	{#if details.universal_patch_count}
		<p class="text-muted-foreground">
			It also has {plural(details.universal_patch_count, 'patch', 'patches')} that can be applied to any app.
		</p>
	{/if}
	<div class="flex items-center justify-between gap-4">
		<Label for="new-apps-{source.id}" class="grid gap-0.5 font-normal">
			<span class="font-medium">Use apps it adds later</span>
			<span class="text-muted-foreground">New apps in its next releases are switched on by themselves.</span>
		</Label>
		<Switch id="new-apps-{source.id}" bind:checked={includeNew} />
	</div>
{:else if details.universal_patch_count}
	<p>
		This source has no patches for particular apps, only {plural(details.universal_patch_count, 'patch', 'patches')} that can
		be applied to any app.
	</p>
{:else}
	<p class="text-muted-foreground">No patches have been downloaded from this source yet. Check it for updates first.</p>
{/if}

{#if losing.length}
	<p class="text-warning">
		{losing.map(label).join(', ')}
		{losing.length === 1 ? 'is' : 'are'} on your server and will stop getting patches from this source.
	</p>
{/if}

<!-- Stays in view while a long list scrolls behind it. -->
<div class="bg-popover sticky -bottom-4 -mx-4 -mb-4 flex flex-wrap justify-end gap-2 border-t px-4 py-3">
	{@render secondary?.(busy)}
	<Button disabled={busy} onclick={save}>{busy ? 'Saving…' : saveLabel}</Button>
</div>
