<script lang="ts">
	import type { PageData } from './$types';
	import * as Empty from '#lib/components/ui/empty/index.js';
	import * as Item from '#lib/components/ui/item/index.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import AddAppDialog from '#lib/components/apps/add-app-dialog.svelte';
	import BuildStatus from '#lib/components/builds/build-status.svelte';
	import FailedNote from '#lib/components/apps/failed-note.svelte';
	import AppIcon from '#lib/components/apps/app-icon.svelte';
	import { api } from '#lib/api/client.js';
	import { onServerEvent } from '#lib/events.js';
	import { plural } from '#lib/format.js';
	import { withToast } from '#lib/toast.js';
	import type { BuildStatus as BuildState } from '#lib/api/gen/BuildStatus.js';
	import Check from '@lucide/svelte/icons/check';
	import Smartphone from '@lucide/svelte/icons/smartphone';

	let { data }: { data: Awaited<PageData['content']> } = $props();
	let apps = $derived(data);

	async function refresh() {
		const fresh = await withToast(() => api().apps());
		if (fresh) apps = fresh;
	}

	$effect(() => {
		// A build that starts, waits or ends changes its app's card. Several can change at once.
		let pending: ReturnType<typeof setTimeout> | undefined;
		const off = onServerEvent((e) => {
			if (e.type !== 'build' && e.type !== 'lagged') return;
			clearTimeout(pending);
			pending = setTimeout(refresh, 150);
		});
		return () => {
			off();
			clearTimeout(pending);
		};
	});
</script>

{#snippet building(status: BuildState)}
	<BuildStatus {status} label={status === 'running' ? 'Building' : undefined} />
{/snippet}

{#if apps.length}
	<div class="grid gap-3 sm:grid-cols-2 lg:grid-cols-3">
		{#each apps as app (app.id)}
			<Item.Root variant="outline" class="hover:border-section/50 transition-colors min-w-0 content-start">
				{#snippet child({ props })}
				<a {...props} href="/apps/{app.id}">
				<AppIcon name={app.name} color={app.icon_color} packageName={app.package_name} />
				<!-- The count shares the name's line, so the package name gets the full width. -->
				<div class="grid min-w-0 flex-1 gap-0.5">
					<div class="flex items-baseline justify-between gap-2">
						<span class="truncate font-medium">{app.name}</span>
						{#if app.profiles.length > 1}<span class="text-muted-foreground shrink-0 text-xs">{plural(app.profiles.length, 'profile')}</span>{/if}
					</div>
					<div class="text-muted-foreground truncate text-xs" title={app.package_name}>{app.package_name}</div>
				</div>
				<div class="grid w-full min-w-0 gap-1.5 border-t pt-2 text-xs">
					{#each app.last_patches ?? [] as patch, i (patch.source_name)}
						<div class="flex flex-wrap items-center justify-between gap-1.5">
							<span class="min-w-0 wrap-anywhere">Built with {patch.source_name} {patch.version}</span>
							{#if app.active_build}
								{#if i === 0}{@render building(app.active_build)}{/if}
							{:else if patch.update_tag}
								<Badge class="bg-info/12 text-info h-auto max-w-full whitespace-normal wrap-anywhere">{patch.update_tag} available</Badge>
							{:else if patch.checked}
								<span class="text-success flex items-center gap-1"><Check class="size-3.5" /> Up to date</span>
							{/if}
						</div>
					{:else}
						<div class="flex flex-wrap items-center justify-between gap-1.5">
							<span class="text-muted-foreground">{app.last_patches ? 'Built, patch version unknown' : 'Not built yet'}</span>
							{#if app.active_build}{@render building(app.active_build)}{/if}
						</div>
					{/each}
				</div>
				{#each app.failed_builds as f (f.build_id)}
					<FailedNote failed={f} />
				{/each}
			</a>
				{/snippet}
			</Item.Root>
		{/each}
	</div>
{:else}
	<Empty.Root class="border">
		<Empty.Header>
			<Empty.Media variant="icon"><Smartphone /></Empty.Media>
			<Empty.Title>No apps yet</Empty.Title>
			<Empty.Description>Add an app to choose its patches.</Empty.Description>
		</Empty.Header>
		<AddAppDialog />
	</Empty.Root>
{/if}
