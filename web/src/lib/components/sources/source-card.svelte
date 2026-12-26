<script lang="ts">
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import ConfirmDialog from '#lib/components/app/confirm-dialog.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as DropdownMenu from '#lib/components/ui/dropdown-menu/index.js';
	import { Spinner } from '#lib/components/ui/spinner/index.js';
	import { goto } from '$app/navigation';
	import RepoAvatar from './repo-avatar.svelte';
	import SourceAppsDialog from './source-apps-dialog.svelte';
	import SourceWarning from './source-warning.svelte';
	import { Switch } from '#lib/components/ui/switch/index.js';
	import { api } from '#lib/api/client.js';
	import { withToast } from '#lib/toast.js';
	import { formatBytes, plural, shortKey, timeAgo } from '#lib/format.js';
	import type { SourceView } from '#lib/api/gen/SourceView.js';
	import RefreshCw from '@lucide/svelte/icons/refresh-cw';
	import ShieldCheck from '@lucide/svelte/icons/shield-check';
	import ShieldAlert from '@lucide/svelte/icons/shield-alert';
	import ArrowUpCircle from '@lucide/svelte/icons/circle-arrow-up';
	import Trash2 from '@lucide/svelte/icons/trash-2';
	import Blocks from '@lucide/svelte/icons/blocks';
	import Download from '@lucide/svelte/icons/download';
	import EllipsisVertical from '@lucide/svelte/icons/ellipsis-vertical';
	import ExternalLink from '@lucide/svelte/icons/external-link';
	import ListTree from '@lucide/svelte/icons/list-tree';

	let {
		source,
		onchange,
		ondelete
	}: { source: SourceView; onchange: (s: SourceView) => void; ondelete: (id: number) => void } = $props();

	let busy = $state<null | 'refresh' | 'update' | 'delete'>(null);
	let confirmDelete = $state(false);
	let choosingApps = $state(false);
	const hasNotes = $derived(
		!!source.last_error || !!source.warning || source.update_available || !source.bundle || busy === 'refresh'
	);

	async function run(kind: 'refresh' | 'update', f: () => Promise<SourceView>, done: string) {
		busy = kind;
		const updated = await withToast(f, done);
		// On failure the server records the error on the source; reload it to show that.
		const shown = updated ?? (await api().source(source.id).catch(() => undefined));
		if (shown) onchange(shown);
		busy = null;
	}

	const refresh = () => run('refresh', () => api().refreshSource(source.id), `${source.name} is up to date`);
	const applyUpdate = () =>
		run('update', () => api().applySourceUpdate(source.id), `${source.name} updated to ${source.latest_tag}`);

	async function toggle(field: 'enabled' | 'prerelease', value: boolean) {
		const updated = await withToast(() => api().updateSource(source.id, { [field]: value }));
		if (updated) onchange(updated);
	}

	async function remove() {
		busy = 'delete';
		if (await withToast(() => api().deleteSource(source.id))) {
			confirmDelete = false;
			ondelete(source.id);
		}
		busy = null;
	}
</script>

<Card.Root class={['transition-opacity', !source.enabled && 'opacity-70']}>
	<Card.Header class="flex items-center gap-3">
		<RepoAvatar repo={source.repo} />
		<div class="min-w-0 flex-1">
			<Card.Title class="flex flex-wrap items-center gap-2">
				{source.name}
				{#if source.official}<Badge class="bg-section/12 text-section">Official</Badge>{/if}
			</Card.Title>
			<Card.Description class="wrap-anywhere">
				{#if source.bundle}
					{source.bundle.version}, {plural(source.bundle.patch_count, 'patch', 'patches')}{#if source.app_count}
						{' '}for {source.used_app_count < source.app_count
							? `${source.used_app_count} of ${plural(source.app_count, 'app')}`
							: plural(source.app_count, 'app')}{/if}{#if source.last_activity_at !== null}, updated {timeAgo(
							source.last_activity_at
						)}{/if}
				{:else}
					No patches downloaded yet
				{/if}
			</Card.Description>
		</div>
		{#if source.bundle}
			<Button variant="outline" class="max-sm:hidden" onclick={() => (choosingApps = true)}>
				<Blocks data-icon="inline-start" /> Choose apps
			</Button>
		{/if}
		<Switch
			checked={source.enabled}
			onCheckedChange={(v) => toggle('enabled', v)}
			aria-label="Use {source.name}"
			title={source.enabled ? 'In use' : 'Turned off'}
		/>
		<DropdownMenu.Root>
			<DropdownMenu.Trigger>
				{#snippet child({ props })}
					<Button {...props} variant="ghost" size="icon" aria-label="More for {source.name}"><EllipsisVertical /></Button>
				{/snippet}
			</DropdownMenu.Trigger>
			<DropdownMenu.Content align="end" class="w-60">
				<DropdownMenu.Group>
					<DropdownMenu.Item disabled={busy !== null} onSelect={refresh}><RefreshCw /> Check for updates</DropdownMenu.Item>
					{#if source.bundle}
						<DropdownMenu.Item class="sm:hidden" onSelect={() => (choosingApps = true)}><Blocks /> Choose apps</DropdownMenu.Item>
						<DropdownMenu.Item onSelect={() => goto(`/sources/${source.id}`)}><ListTree /> Browse patches</DropdownMenu.Item>
					{/if}
					<DropdownMenu.Item onSelect={() => window.open(`https://github.com/${source.repo}`, '_blank', 'noopener,noreferrer')}>
						<ExternalLink /> Open on GitHub
					</DropdownMenu.Item>
				</DropdownMenu.Group>
				<DropdownMenu.Separator />
				<DropdownMenu.Group>
					<DropdownMenu.CheckboxItem checked={source.prerelease} onCheckedChange={(v) => toggle('prerelease', v)}>
						Use pre-releases
					</DropdownMenu.CheckboxItem>
				</DropdownMenu.Group>
				<DropdownMenu.Separator />
				<!-- Facts for checking the bundle by hand. -->
				<div class="text-muted-foreground grid gap-1 px-1.5 py-1 text-xs">
					<span class="flex items-center gap-1.5">
						{#if source.pinned_signer}
							<ShieldCheck class="text-success size-3.5" />
							<span title={`Pinned key: ${source.pinned_signer}`}>
								Signed with {source.official ? "Morphe's key" : `key ${shortKey(source.pinned_signer)}`}
							</span>
						{:else if source.bundle}
							<ShieldAlert class="text-warning size-3.5" /> Not signed
						{:else}
							Signature unknown
						{/if}
					</span>
					{#if source.bundle}<span>{formatBytes(source.bundle.size)}, release {source.bundle.tag}</span>{/if}
					<span>{source.last_checked_at ? `Checked ${timeAgo(source.last_checked_at)}` : 'Never checked'}</span>
				</div>
				{#if !source.official}
					<DropdownMenu.Separator />
					<DropdownMenu.Group>
						<DropdownMenu.Item variant="destructive" onSelect={() => (confirmDelete = true)}><Trash2 /> Delete source</DropdownMenu.Item>
					</DropdownMenu.Group>
				{/if}
			</DropdownMenu.Content>
		</DropdownMenu.Root>
	</Card.Header>
	{#if hasNotes}
		<Card.Content class="grid gap-3">
			{#if source.last_error}
				<Alert.Root variant="destructive">
					<Alert.Description>{source.last_error}</Alert.Description>
				</Alert.Root>
			{/if}
			<SourceWarning {source} />
			{#if source.update_available}
				<div class="border-info/30 bg-info/10 flex flex-wrap items-center justify-between gap-2 rounded-lg border px-3 py-2 text-sm">
					<span class="flex items-center gap-2">
						<ArrowUpCircle class="text-info size-4" />
						<span>Release <strong>{source.latest_tag}</strong> is available.</span>
					</span>
					<Button size="sm" onclick={applyUpdate} disabled={busy !== null}>
						{busy === 'update' ? 'Updating…' : `Update to ${source.latest_tag}`}
					</Button>
				</div>
			{/if}
			{#if !source.bundle}
				<Button variant="outline" class="justify-self-start" disabled={busy !== null} onclick={refresh}>
					<Download data-icon="inline-start" /> Download patches
				</Button>
			{/if}
			{#if busy === 'refresh'}
				<p role="status" class="text-muted-foreground flex items-center gap-1.5"><Spinner /> Checking for updates…</p>
			{/if}
		</Card.Content>
	{/if}
</Card.Root>

<SourceAppsDialog bind:open={choosingApps} {source} {onchange} />

<ConfirmDialog
	bind:open={confirmDelete}
	title="Delete {source.name}?"
	description="Its downloaded bundles are removed too."
	confirm="Delete"
	destructive
	busy={busy === 'delete'}
	onconfirm={remove}
/>
