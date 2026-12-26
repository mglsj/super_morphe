<script lang="ts">
	import { tick } from 'svelte';
	import { SvelteSet } from 'svelte/reactivity';
	import { copyText } from '#lib/clipboard.js';
	import * as Empty from '#lib/components/ui/empty/index.js';
	import Disclosure from '#lib/components/app/disclosure.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import AppIcon from '#lib/components/apps/app-icon.svelte';
	import QrDialog from '#lib/components/downloads/qr-dialog.svelte';
	import LogIn from '@lucide/svelte/icons/log-in';
	import LayoutDashboard from '@lucide/svelte/icons/layout-dashboard';
	import { Spinner } from '#lib/components/ui/spinner/index.js';
	import Loading from '#lib/components/app/loading.svelte';
	import PageSkeleton from '#lib/components/app/page-skeleton.svelte';
	import type { Download as DownloadView } from '#lib/api/gen/Download.js';
	import type { RepoInfo } from '#lib/api/gen/RepoInfo.js';
	import { formatBytes, plural, timeAgo } from '#lib/format.js';
	import Download from '@lucide/svelte/icons/download';
	import Copy from '@lucide/svelte/icons/copy';
	import Check from '@lucide/svelte/icons/check';
	import Blocks from '@lucide/svelte/icons/blocks';
	import ChevronDown from '@lucide/svelte/icons/chevron-down';
	import ExternalLink from '@lucide/svelte/icons/external-link';
	import PackageOpen from '@lucide/svelte/icons/package-open';
	import RefreshCw from '@lucide/svelte/icons/refresh-cw';
	import TriangleAlert from '@lucide/svelte/icons/triangle-alert';

	let { data } = $props();

	/** Downloads grouped by app, in the server's order. */
	function byPackage(downloads: DownloadView[]) {
		const byApp = new Map<string, DownloadView[]>();
		for (const d of downloads) byApp.set(d.package_name, [...(byApp.get(d.package_name) ?? []), d]);
		return [...byApp.values()];
	}

	/** The repo entry a download's build is listed under, if any. */
	const repoApp = (repo: RepoInfo | null, buildId: number) => repo?.apps.find((a) => a.build_ids.includes(buildId));

	/** Patches listed before asking for the rest, and the builds whose rest was asked for. */
	const SHORT = 18;
	const wholeList = new SvelteSet<number>();

	/** `AB12 CD34 …`, as F-Droid shows fingerprints. */
	const grouped = (hex: string) => hex.match(/.{1,4}/g)?.join(' ') ?? hex;

	/** Result of the last copy, shown and announced for a moment. */
	let copyResult = $state<'Copied' | 'Copy failed' | ''>('');
	let copyTimer: ReturnType<typeof setTimeout> | undefined;
	async function copyAddress(repo: RepoInfo) {
		clearTimeout(copyTimer);
		copyResult = '';
		await tick(); // so a repeated result is announced again
		copyResult = (await copyText(repo.share_url)) ? 'Copied' : 'Copy failed';
		copyTimer = setTimeout(() => (copyResult = ''), 2000);
	}
</script>

<svelte:head><title>Downloads · SuperMorphe</title></svelte:head>

<div class="min-h-svh" data-section="downloads">
<main class="mx-auto grid max-w-3xl gap-6 p-4 sm:p-10">
	<PageHeader icon={Download} title="Downloads" description="The newest patched build of each app.">
		{#snippet actions()}
			<svelte:boundary>
				{#snippet pending()}{/snippet}
				{#if await data.signedIn}
					<Button variant="outline" href="/"><LayoutDashboard data-icon="inline-start" /> Dashboard</Button>
				{:else}
					<Button variant="ghost" href="/login"><LogIn data-icon="inline-start" /> Admin sign in</Button>
				{/if}
			</svelte:boundary>
		{/snippet}
	</PageHeader>

	<Loading data={data.downloads}>
		{#snippet skeleton()}<PageSkeleton kind="rows" count={5} />{/snippet}
		{#snippet children(downloads)}
			{@const apps = byPackage(downloads)}
			{#if apps.length === 0}
				<Empty.Root class="border">
					<Empty.Header>
						<Empty.Media variant="icon"><PackageOpen /></Empty.Media>
						<Empty.Title>Nothing to download yet</Empty.Title>
						<Empty.Description>Apps show up here after their first successful build.</Empty.Description>
					</Empty.Header>
				</Empty.Root>
			{:else}
				<ul class="bg-card ring-foreground/10 divide-y rounded-xl text-sm ring-1">
					{#each apps as builds (builds[0].package_name)}
						{@const app = builds[0]}
						{#each builds as d (d.build_id)}
							{@const count = d.sources.reduce((n, s) => n + s.patches.length, 0)}
							<li class="grid gap-2 p-4">
								<div class="flex items-center gap-3">
									<AppIcon name={app.app_name} color={app.icon_color} packageName={app.package_name} class="size-12" />
									<div class="min-w-0 flex-1">
										<h2 class="truncate text-base font-medium">
											{app.app_name}{#if builds.length > 1}<span class="text-muted-foreground font-normal">, {d.profile_name}</span>{/if}
										</h2>
										<p class="text-muted-foreground">
											Version {d.app_version}, built {timeAgo(d.built_at)}
										</p>
									</div>
									<Button href={d.url} download aria-label="Download {app.app_name}">
										<Download data-icon="inline-start" />
										<span class="max-sm:hidden">Download</span>
									</Button>
								</div>
								<details class="disclosure sm:ml-15">
									<summary
										class="text-muted-foreground hover:text-foreground focus-visible:ring-ring/50 -mx-1 inline-flex max-w-full cursor-pointer items-center gap-1.5 rounded-md px-1 py-0.5 outline-none focus-visible:ring-3"
									>
										<Blocks class="text-section size-4 shrink-0" />
										<span class="min-w-0 wrap-anywhere">
											{#if count}
												{plural(count, 'patch', 'patches')} from {d.sources.map((s) => s.name).join(' and ')}
											{:else}
												Details
											{/if}
										</span>
										<ChevronDown class="disclosure-chevron size-4 shrink-0" />
									</summary>
									<div class="grid gap-4 pt-3 pb-1">
										{#each d.sources as s (s.name + s.version)}
											<section class="grid gap-2">
												<h3 class="flex flex-wrap items-baseline gap-x-2">
													<span class="font-medium">{s.name} {s.version}</span>
													{#if s.repo}
														<a
															class="text-section inline-flex items-center gap-1 wrap-anywhere hover:underline"
															href="https://github.com/{s.repo}"
															target="_blank"
															rel="noreferrer"
														>
															{s.repo} <ExternalLink class="size-3.5 shrink-0" />
														</a>
													{/if}
												</h3>
												<ul class="flex flex-wrap gap-1.5">
													{#each wholeList.has(d.build_id) ? s.patches : s.patches.slice(0, SHORT) as patch (patch)}
														<li class="bg-section/10 rounded-md px-2 py-0.5">{patch}</li>
													{/each}
													{#if s.patches.length > SHORT && !wholeList.has(d.build_id)}
														<li>
															<Button variant="ghost" size="xs" onclick={() => wholeList.add(d.build_id)}>
																Show all {s.patches.length}
															</Button>
														</li>
													{/if}
												</ul>
											</section>
										{/each}
										<section class="grid gap-2">
											<h3 class="font-medium">File</h3>
											<dl class="grid grid-cols-[auto_minmax(0,1fr)] gap-x-4 gap-y-1">
												<dt class="text-muted-foreground">Size</dt>
												<dd>{formatBytes(d.size)}</dd>
												<dt class="text-muted-foreground">Package</dt>
												<dd class="wrap-anywhere">{d.package_name}</dd>
												<dt class="text-muted-foreground">SHA-256</dt>
												<dd class="font-mono text-xs/5 break-all">{d.sha256}</dd>
											</dl>
										</section>
										<svelte:boundary>
											{#snippet pending()}{/snippet}
											{@const link = repoApp(await data.repo, d.build_id)?.obtainium_link}
											{#if link}
												<div class="flex flex-wrap gap-2">
													<Button variant="outline" size="sm" href={link}>Add to Obtainium</Button>
													<QrDialog
														value={link}
														title="Add {app.app_name} to Obtainium"
														description="Scan with your phone's camera to open it in Obtainium."
														label="QR"
														size="sm"
													/>
												</div>
											{/if}
										</svelte:boundary>
									</div>
								</details>
							</li>
						{/each}
					{/each}
				</ul>
			{/if}

		{/snippet}
	</Loading>

	<svelte:boundary>
		{#snippet pending()}
			<p role="status" class="text-muted-foreground flex items-center gap-2 text-sm">
				<Spinner class="shrink-0" role="presentation" aria-label={null} aria-hidden="true" /> Preparing the F-Droid and Obtainium links…
			</p>
		{/snippet}
		{@const repo = await data.repo}
		{#if repo}
			<Disclosure icon={RefreshCw} title="Get updates automatically" summary="Add this server to F-Droid or Obtainium on your phone">
				<section class="grid gap-3">
					<h3 class="font-medium">F-Droid, Droid-ify or Neo Store</h3>
					<div class="flex flex-wrap gap-2">
						<Button href={repo.fdroid_link}>Add the repository</Button>
						<QrDialog
							value={repo.fdroid_link}
							title="Add the repository"
							description="Scan with your phone's camera to open the repository in F-Droid, Droid-ify or Neo Store."
						/>
						<Button variant="outline" onclick={() => copyAddress(repo)}>
							{#if copyResult === 'Copied'}<Check data-icon="inline-start" />{:else}<Copy data-icon="inline-start" />{/if}
							Copy address
						</Button>
						<!-- Visible and announced; outside the button, whose content isn't read as a live region. -->
						<span
							role="status"
							class={['self-center', copyResult === 'Copy failed' ? 'text-destructive' : 'text-muted-foreground']}
						>
							{copyResult}
						</span>
					</div>
					{#if repo.address.startsWith('http://')}
						<!-- F-Droid opens only fdroidrepos:// links and refuses cleartext HTTP to anything but .onion. -->
						<p class="text-warning flex items-start gap-2">
							<TriangleAlert class="mt-0.5 size-4 shrink-0" />
							<span>
								The F-Droid app itself needs HTTPS, which this server doesn't use. Copy the address into Droid-ify or Neo
								Store instead.{#if await data.signedIn}
									{' '}To support F-Droid, serve SuperMorphe over HTTPS and set BASE_URL to that address.{/if}
							</span>
						</p>
					{/if}
					<details class="disclosure">
						<summary
							class="text-muted-foreground hover:text-foreground focus-visible:ring-ring/50 -mx-1 inline-flex cursor-pointer items-center gap-1.5 rounded-md px-1 py-0.5 outline-none focus-visible:ring-3"
						>
							Add it by hand <ChevronDown class="disclosure-chevron size-4" />
						</summary>
						<dl class="grid gap-2 pt-3">
							<div>
								<dt class="text-muted-foreground">Address</dt>
								<dd class="font-mono text-xs/5 break-all">{repo.address}</dd>
							</div>
							<div>
								<dt class="text-muted-foreground">Fingerprint, to compare with what your phone shows</dt>
								<dd class="font-mono text-xs/5 break-all">{grouped(repo.fingerprint)}</dd>
							</div>
						</dl>
					</details>
				</section>
				<section class="grid gap-3 border-t pt-4">
					<div>
						<h3 class="font-medium">Obtainium</h3>
						<p class="text-muted-foreground">
							Import every app at once: download this file, then open Import/Export in Obtainium. For a single app, open its
							details above.
						</p>
					</div>
					<div>
						<Button variant="outline" href={repo.obtainium_url} download><Download data-icon="inline-start" /> Obtainium import file</Button>
					</div>
				</section>
				{#each repo.conflicts as conflict (conflict)}
					<p class="text-warning flex items-start gap-2">
						<TriangleAlert class="mt-0.5 size-4 shrink-0" />
						{conflict}
					</p>
				{/each}
			</Disclosure>
		{:else}
			<!-- Say so rather than hide it: the cause is in the server log. -->
			<p class="text-muted-foreground flex items-start gap-2 text-sm">
				<TriangleAlert class="mt-0.5 size-4 shrink-0" />
				<span>
					The F-Droid repository and Obtainium links aren't available right now.
					{#if await data.signedIn}The server log says why.{/if}
				</span>
			</p>
		{/if}
	</svelte:boundary>
</main>
</div>
