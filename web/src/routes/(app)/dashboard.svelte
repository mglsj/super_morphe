<script lang="ts">
	import type { PageData } from './$types';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import AppIcon from '#lib/components/apps/app-icon.svelte';
	import FailedNote from '#lib/components/apps/failed-note.svelte';
	import { api } from '#lib/api/client.js';
	import { mayHaveBuilt, onServerEvent } from '#lib/events.js';
	import { withToast } from '#lib/toast.js';
	import BuildList from '#lib/components/builds/build-list.svelte';
	import BuildActivity from '#lib/components/builds/build-activity.svelte';
	import Smartphone from '@lucide/svelte/icons/smartphone';
	import Hammer from '@lucide/svelte/icons/hammer';
	import CircleCheck from '@lucide/svelte/icons/circle-check';
	import CircleX from '@lucide/svelte/icons/circle-x';
	import ArrowRight from '@lucide/svelte/icons/arrow-right';
	import { isActive } from '#lib/builds.js';
	import { plural } from '#lib/format.js';
	import type { BuildView } from '#lib/api/gen/BuildView.js';
	import { _RECENT } from './+page.js';
	import KeyRound from '@lucide/svelte/icons/key-round';

	let { data }: { data: Awaited<PageData['content']> } = $props();

	let builds = $derived<BuildView[]>(data.builds);
	let apps = $derived(data.apps);
	const troubled = $derived(apps.filter((a) => a.failed_builds.length));
	const profileCount = $derived(apps.reduce((n, a) => n + a.profiles.length, 0));

	$effect(() =>
		onServerEvent(async (e) => {
			if (!mayHaveBuilt(e)) return;
			const fresh = await withToast(() => api().apps());
			if (fresh) apps = fresh;
		})
	);
	const succeeded = $derived(builds.filter(b => b.status === 'succeeded').length);
	const failed = $derived(builds.filter(b => b.status === 'failed').length);
	const active = $derived(builds.filter(b => isActive(b.status)).length);
	const cards = $derived([
		{ label: 'Apps', section: 'apps', value: apps.length, icon: Smartphone, detail: plural(profileCount, 'build profile') },
		{ label: 'Recent builds', section: 'builds', value: builds.length, icon: Hammer, detail: active ? `${active} queued or running` : builds.length === _RECENT ? `Latest ${_RECENT} only` : 'No active builds' },
		{ label: 'Succeeded', section: 'downloads', value: succeeded, icon: CircleCheck, detail: succeeded + failed ? `${Math.round(100 * succeeded / (succeeded + failed))}% success rate` : 'No results yet' },
		{ label: 'Failed', section: failed ? 'failed' : 'settings', value: failed, icon: CircleX, detail: failed ? 'Check build logs' : builds.length ? 'No recent failures' : 'No builds yet' }
	]);
</script>

<div class="mx-auto grid max-w-screen-2xl min-w-0 grid-cols-1 gap-5 lg:gap-6">
	<h1 class="sr-only">Dashboard</h1>
	<section aria-label="Overview" class="grid grid-cols-2 gap-3 @3xl/main:grid-cols-4 lg:gap-4">
		{#each cards as card (card.label)}
			<Card.Root data-section={card.section} class="gap-1 p-4 lg:p-5">
				<div class="text-muted-foreground flex items-center justify-between gap-1 text-sm">
					{card.label}
					<span class="bg-section/12 text-section hidden size-8 shrink-0 place-items-center rounded-lg @sm/main:grid"><card.icon class="size-4" /></span>
				</div>
				<div class="text-2xl font-semibold tracking-tight tabular-nums lg:text-3xl">{card.value}</div>
				<div class="text-muted-foreground mt-2 text-xs">{card.detail}</div>
			</Card.Root>
		{/each}
	</section>

	{#if apps.length === 0}
		<Card.Root>
			<Card.Content class="flex flex-wrap items-center justify-between gap-3">
				<p class="text-sm">Add an app, pick its patches and build it to get started.</p>
				<Button href="/apps">Add an app</Button>
			</Card.Content>
		</Card.Root>
	{/if}

	{#if troubled.length}
		<section class="grid min-w-0 grid-cols-1 gap-3" aria-labelledby="attention">
			<h2 id="attention" class="text-lg font-semibold tracking-tight">Needs attention</h2>
			<ul class="grid gap-3 @2xl/main:grid-cols-2 @5xl/main:grid-cols-3">
				{#each troubled as app (app.id)}
					<li class="min-w-0">
						<a
							href="/apps/{app.id}"
							class="bg-card hover:border-section/50 focus-visible:border-ring focus-visible:ring-ring/50 grid h-full content-start gap-3 rounded-lg border p-3 transition-colors outline-none focus-visible:ring-3"
						>
							<span class="flex min-w-0 items-center gap-3">
								<AppIcon name={app.name} color={app.icon_color} packageName={app.package_name} />
								<span class="truncate text-sm font-medium">{app.name}</span>
							</span>
							{#each app.failed_builds as f (f.build_id)}<FailedNote failed={f} />{/each}
						</a>
					</li>
				{/each}
			</ul>
		</section>
	{/if}

	{#if data.keystore.apk && data.keystore.apk.backed_up_at === null}
		<Alert.Root class="border-warning/40 bg-warning/10">
			<KeyRound class="text-warning" />
			<Alert.Title>Back up your signing key</Alert.Title>
			<Alert.Description>
				<p>
					If this server's data is lost without a copy, phones can't update the apps you installed.
					<a class="underline" href="/settings#keys">Back it up</a>
				</p>
			</Alert.Description>
		</Alert.Root>
	{/if}

	<BuildActivity {builds} limit={_RECENT} />

	<section class="grid min-w-0 grid-cols-1 gap-3">
		<div class="flex items-center justify-between">
			<h2 class="text-lg font-semibold tracking-tight">Recent builds</h2>
			<Button variant="outline" size="sm" href="/builds">All builds <ArrowRight /></Button>
		</div>
		<BuildList bind:builds visibleRows={8} filter={{ limit: _RECENT }} />
	</section>
</div>
