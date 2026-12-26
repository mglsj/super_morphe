<script lang="ts">
	import * as Empty from '#lib/components/ui/empty/index.js';
	import * as Item from '#lib/components/ui/item/index.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import AddAppDialog from '#lib/components/apps/add-app-dialog.svelte';
	import AppIcon from '#lib/components/apps/app-icon.svelte';
	import { api } from '#lib/api/client.js';
	import { neededApk } from '#lib/builds.js';
	import { mayHaveBuilt, onServerEvent } from '#lib/events.js';
	import { plural } from '#lib/format.js';
	import { withToast } from '#lib/toast.js';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import Check from '@lucide/svelte/icons/check';
	import CircleX from '@lucide/svelte/icons/circle-x';
	import FileUp from '@lucide/svelte/icons/file-up';
	import Smartphone from '@lucide/svelte/icons/smartphone';

	let { data } = $props();
	let apps = $derived(data.apps);

	$effect(() =>
		onServerEvent(async (e) => {
			if (!mayHaveBuilt(e)) return;
			const fresh = await withToast(() => api().apps());
			if (fresh) apps = fresh;
		})
	);
</script>

<div class="mx-auto grid max-w-5xl gap-6">
	<PageHeader icon={Smartphone} title="Apps" description="Open an app to choose its patches and build it.">
		{#snippet actions()}<AddAppDialog />{/snippet}
	</PageHeader>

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
						{#each app.last_patches ?? [] as patch (patch.source_name)}
							<div class="flex flex-wrap items-center justify-between gap-1.5">
								<span class="min-w-0 wrap-anywhere">Built with {patch.source_name} {patch.version}</span>
								{#if patch.update_tag}
									<Badge class="bg-info/12 text-info h-auto max-w-full whitespace-normal wrap-anywhere">{patch.update_tag} available</Badge>
								{:else if patch.checked}
									<span class="text-success flex items-center gap-1"><Check class="size-3.5" /> Up to date</span>
								{/if}
							</div>
						{:else}
							<span class="text-muted-foreground">{app.last_patches ? 'Built, patch version unknown' : 'Not built yet'}</span>
						{/each}
					</div>
					{#each app.failed_builds as f (f.build_id)}
						{@const apk = neededApk(f)}
						<div class={['flex w-full min-w-0 items-start gap-2 rounded-md p-2 text-xs', f.needs_apk ? 'bg-warning/10' : 'bg-destructive/10']}>
							{#if f.needs_apk}
								<FileUp class="text-warning mt-px size-3.5 shrink-0" />
								<div class="min-w-0">
									<div class="text-warning font-medium">{f.apk_ready ? 'APK uploaded, ready to try again' : 'Needs an APK from you'}</div>
									{#if apk}<div class="wrap-anywhere">{apk}</div>{/if}
								</div>
							{:else}
								<CircleX class="text-destructive mt-px size-3.5 shrink-0" />
								<div class="min-w-0">
									<div class="text-destructive font-medium">Last build failed{f.abi ? ` (${f.abi})` : ''}</div>
									{#if f.error}<div class="line-clamp-2 wrap-anywhere">{f.error}</div>{/if}
								</div>
							{/if}
						</div>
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
</div>
