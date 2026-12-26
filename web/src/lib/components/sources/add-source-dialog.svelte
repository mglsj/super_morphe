<script lang="ts">
	import { identifier } from '#lib/forms.js';
	import * as Dialog from '#lib/components/ui/dialog/index.js';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import * as Collapsible from '#lib/components/ui/collapsible/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Label } from '#lib/components/ui/label/index.js';
	import { Spinner } from '#lib/components/ui/spinner/index.js';
	import { Switch } from '#lib/components/ui/switch/index.js';
	import CommunityPatches from './community-patches.svelte';
	import RepoAvatar from './repo-avatar.svelte';
	import SourceSetup from './source-setup.svelte';
	import { api, errorMessage } from '#lib/api/client.js';
	import { withToast } from '#lib/toast.js';
	import { toast } from 'svelte-sonner';
	import type { SourceDetails } from '#lib/api/gen/SourceDetails.js';
	import type { SourceView } from '#lib/api/gen/SourceView.js';
	import Plus from '@lucide/svelte/icons/plus';
	import Check from '@lucide/svelte/icons/check';
	import ChevronDown from '@lucide/svelte/icons/chevron-down';

	let {
		onadded,
		onchange,
		ondelete
	}: {
		onadded: (s: SourceView) => void;
		onchange: (s: SourceView) => void;
		ondelete: (id: number) => void;
	} = $props();

	let open = $state(false);
	let repo = $state('');
	let name = $state('');
	let prerelease = $state(false);
	let busy = $state(false);
	let error = $state<string | null>(null);
	/** The source once it is on the server, and what it offers once downloaded. */
	let source = $state.raw<SourceView | null>(null);
	let details = $state.raw<SourceDetails | null>(null);

	function reset(opened: boolean) {
		if (!opened) return;
		repo = name = '';
		prerelease = false;
		error = null;
		source = details = null;
	}

	async function add(e: SubmitEvent) {
		e.preventDefault();
		busy = true;
		error = null;
		try {
			source = await api().createSource({ repo, name: name || undefined, prerelease });
			onadded(source);
		} catch (err) {
			error = errorMessage(err);
			busy = false;
			return;
		}
		await fetchBundle(source.id);
	}

	/** Downloads the newest release, then asks what is in it. */
	async function fetchBundle(id: number) {
		busy = true;
		error = null;
		try {
			source = await api().refreshSource(id);
			details = await api().sourceDetails(id);
		} catch (err) {
			error = errorMessage(err);
			source = await api().source(id).catch(() => source);
		}
		if (source) onchange(source);
		busy = false;
	}

	async function remove() {
		const id = source?.id;
		if (id === undefined || !(await withToast(() => api().deleteSource(id), 'Source removed'))) return;
		ondelete(id);
		open = false;
	}
</script>

<Dialog.Root bind:open onOpenChange={reset}>
	<Dialog.Trigger>
		{#snippet child({ props })}
			<Button {...props}><Plus data-icon="inline-start" /> Add source</Button>
		{/snippet}
	</Dialog.Trigger>
	<Dialog.Content class="max-h-[92svh] overflow-y-auto sm:max-w-lg">
		{#if source === null}
			<Dialog.Header>
				<Dialog.Title>Add patch source</Dialog.Title>
				<Dialog.Description>
					Paste the GitHub repository of a Morphe patch bundle. You'll see what it offers before choosing apps.
				</Dialog.Description>
			</Dialog.Header>
			<form class="grid gap-4" onsubmit={add}>
				{#if error}
					<Alert.Root variant="destructive"><Alert.Description>{error}</Alert.Description></Alert.Root>
				{/if}
				<div class="grid gap-2">
					<Label for="repo">Repository</Label>
					<Input id="repo" {...identifier} placeholder="github.com/owner/name" required bind:value={repo} />
				</div>
				<Collapsible.Root>
					<Collapsible.Trigger>
						{#snippet child({ props })}
							<Button {...props} variant="ghost" size="sm" class="-ml-2.5 [&[data-state=open]>svg]:rotate-180">
								More options <ChevronDown data-icon="inline-end" class="transition-transform" />
							</Button>
						{/snippet}
					</Collapsible.Trigger>
					<Collapsible.Content class="grid gap-4 pt-3">
						<div class="grid gap-2">
							<Label for="name">Name</Label>
							<Input id="name" placeholder="The repository's name" bind:value={name} />
						</div>
						<div class="flex items-center justify-between gap-4">
							<Label for="prerelease" class="grid gap-0.5 font-normal">
								<span class="font-medium">Use pre-releases</span>
								<span class="text-muted-foreground">Newer patches, less tested.</span>
							</Label>
							<Switch id="prerelease" bind:checked={prerelease} />
						</div>
					</Collapsible.Content>
				</Collapsible.Root>
				<Dialog.Footer>
					<CommunityPatches label="Find community patches" />
					<Button type="submit" disabled={busy}>{busy ? 'Adding…' : 'Add source'}</Button>
				</Dialog.Footer>
			</form>
		{:else if details}
			<Dialog.Header>
				<Dialog.Title>{details.manifest?.name ?? source.name}</Dialog.Title>
				<Dialog.Description>
					{details.manifest?.author ? `By ${details.manifest.author}. Choose` : 'Choose'} which apps to use it for.
				</Dialog.Description>
			</Dialog.Header>
			<SourceSetup
				{details}
				save="Use this source"
				onsaved={(s) => {
					onchange(s);
					toast.success(`${s.name} is ready to use`);
					open = false;
				}}
			>
				{#snippet secondary(saving)}
					<Button variant="ghost" disabled={saving} onclick={remove}>Remove source</Button>
				{/snippet}
			</SourceSetup>
		{:else}
			<Dialog.Header>
				<Dialog.Title>{source.name}</Dialog.Title>
				<Dialog.Description>{source.repo}</Dialog.Description>
			</Dialog.Header>
			<div class="flex items-center gap-4 py-2">
				<RepoAvatar repo={source.repo} class="size-12 text-lg" />
				<ol class="grid gap-1.5" aria-live="polite">
					<li class="flex items-center gap-2"><Check class="text-success size-4" /> Source added</li>
					{#if busy}
						<li class="flex items-center gap-2"><Spinner class="text-section" /> Downloading its patches…</li>
					{/if}
				</ol>
			</div>
			{#if error}
				<Alert.Root variant="destructive">
					<Alert.Title>Its patches couldn't be downloaded</Alert.Title>
					<Alert.Description>{error}</Alert.Description>
				</Alert.Root>
				<div class="flex flex-wrap justify-end gap-2">
					<Button variant="ghost" disabled={busy} onclick={remove}>Remove source</Button>
					<Button disabled={busy} onclick={() => source && fetchBundle(source.id)}>Try again</Button>
				</div>
			{/if}
		{/if}
	</Dialog.Content>
</Dialog.Root>
