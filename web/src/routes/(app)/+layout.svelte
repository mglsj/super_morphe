<script lang="ts">
	import * as Breadcrumb from '#lib/components/ui/breadcrumb/index.js';
	import { Separator } from '#lib/components/ui/separator/index.js';
	import NotificationBell from '#lib/components/activity/notification-bell.svelte';
	import { afterNavigate } from '$app/navigation';
	import type { Snapshot } from '@sveltejs/kit';
	import { page } from '$app/state';
	import { Button } from '#lib/components/ui/button/index.js';
	import { setMode, userPrefersMode } from 'mode-watcher';
	import SunMoon from '@lucide/svelte/icons/sun-moon';
	import Sun from '@lucide/svelte/icons/sun';
	import Moon from '@lucide/svelte/icons/moon';
	import AppSidebar from '#lib/components/app-sidebar.svelte';
	import * as Sidebar from '#lib/components/ui/sidebar/index.js';
	import { SIDEBAR_COOKIE_NAME } from '#lib/components/ui/sidebar/constants.js';

	let { data, children } = $props();
	const initiallyOpen = !document.cookie.split('; ').includes(`${SIDEBAR_COOKIE_NAME}=false`);

	/** The theme button cycles: follow the system, then light, then dark. */
	const themes = {
		system: { label: 'System', icon: SunMoon, next: 'light' },
		light: { label: 'Light', icon: Sun, next: 'dark' },
		dark: { label: 'Dark', icon: Moon, next: 'system' }
	} as const;
	const theme = $derived(themes[userPrefersMode.current]);

	const sections: Record<string, string> = {
		notifications: 'Notifications', apps: 'Apps', sources: 'Patch sources', builds: 'Builds', settings: 'Settings'
	};
	const section = $derived(sections[page.url.pathname.split('/')[1]] ?? 'Dashboard');
	/** Which of the section colours the page uses. */
	const hue = $derived(
		{ apps: 'apps', sources: 'sources', builds: 'builds', settings: 'settings' }[page.url.pathname.split('/')[1]] ?? 'home'
	);
	const parts = $derived(page.url.pathname.split('/'));
	const place = $derived(parts.slice(1, 3).join('/'));
	/** What the open app or source is called; comes after the page. */
	let known = $state.raw<{ place: string; name: string }>();
	$effect(() => {
		const name: Promise<string> | undefined = page.data.name;
		const at = place;
		let current = true;
		name?.then(
			(name) => {
				if (current) known = { place: at, name };
			},
			() => {} // the page says what went wrong
		);
		return () => (current = false);
	});
	/** Where the page is, outermost first; all but the last are links. */
	const crumbs = $derived.by((): { label: string; href?: string }[] => {
		const top = { label: section, href: '/' + parts[1] };
		if (page.error) return [{ label: page.status === 404 ? 'Not found' : 'Error' }];
		if (!parts[2]) return [top];
		const here = known?.place === place ? known : undefined;
		if (parts[1] === 'builds') return [top, { label: 'Build #' + parts[2] }];
		if (parts[1] === 'sources') return [top, { label: here?.name ?? 'Source' }];
		const name = { label: here?.name ?? 'App', href: '/apps/' + parts[2] };
		return parts[3] === 'profiles' ? [top, name, { label: 'Patches' }] : [top, name];
	});
	const title = $derived([...crumbs.map((c) => c.label).reverse(), 'SuperMorphe'].join(' · '));
	// On the root, so dialogs and menus (rendered outside the page) get it too.
	$effect(() => {
		document.documentElement.dataset.section = hue;
		return () => delete document.documentElement.dataset.section;
	});
	let open = $state(initiallyOpen);
	let content: HTMLDivElement;

	// Pages scroll inside `content`, not the window, so SvelteKit's own scroll
	// restoration doesn't apply: keep the position per history entry here.
	export const snapshot: Snapshot<number> = {
		capture: () => content?.scrollTop ?? 0,
		restore: (y) => holdScroll(y, 1500)
	};
	/**
	 * Pages that load data after mounting grow for a moment, and scroll
	 * anchoring then moves the position: hold it for `ms`, until the reader
	 * scrolls.
	 */
	function holdScroll(y: number, ms: number) {
		let until = performance.now() + ms;
		const events = ['wheel', 'touchstart', 'keydown', 'pointerdown'] as const;
		let held = true;
		const release = () => {
			held = false;
			for (const e of events) content?.removeEventListener(e, release);
		};
		for (const e of events) content?.addEventListener(e, release, { passive: true });
		const step = () => {
			if (!held || !content) return;
			content.scrollTop = y;
			// The page's data isn't here yet: there is nothing to scroll through.
			if (content.querySelector('[data-loading]')) until = performance.now() + ms;
			if (performance.now() < until) requestAnimationFrame(step);
			else release();
		};
		step();
	}

	afterNavigate(({ from, to, type }) => {
		if (type === 'popstate') return;
		if (to && !to.url.hash && from?.url.pathname !== to.url.pathname) {
			content.scrollTop = 0;
		}
	});
</script>

<svelte:head><title>{title}</title></svelte:head>

<Sidebar.Provider bind:open class="h-dvh min-h-0 overflow-hidden" style="--sidebar-width: 17rem;">
	<AppSidebar username={data.me.username} />
	<Sidebar.Inset class="min-h-0 min-w-0 overflow-hidden">
		<header class="flex h-14 shrink-0 items-center gap-3 border-b px-4 lg:px-6">
			<Sidebar.Trigger aria-label="Menu" class="-ml-2 size-10 md:hidden" />
			<Sidebar.Trigger aria-label="Toggle sidebar" aria-expanded={open} class="-ml-1 hidden md:inline-flex" />
			<Separator orientation="vertical" class="data-vertical:h-4 data-vertical:self-center" />
			<Breadcrumb.Root class="min-w-0 flex-1">
				<Breadcrumb.List class="flex-nowrap">
					{#each crumbs as crumb, i (i)}
						{#if i < crumbs.length - 1}
							<!-- Section names stay whole; an app's or source's name gives way. -->
							<Breadcrumb.Item class={i ? 'min-w-0' : 'shrink-0'}>
								<Breadcrumb.Link href={crumb.href} class="truncate py-1">{crumb.label}</Breadcrumb.Link>
							</Breadcrumb.Item>
							<Breadcrumb.Separator />
						{:else}
							<Breadcrumb.Item class={i === 1 ? 'min-w-0' : 'shrink-0'}>
								<Breadcrumb.Page class="truncate font-medium">{crumb.label}</Breadcrumb.Page>
							</Breadcrumb.Item>
						{/if}
					{/each}
				</Breadcrumb.List>
			</Breadcrumb.Root>
			<NotificationBell />
			<Button
				variant="ghost"
				size="icon-sm"
				class="max-md:size-11"
				onclick={() => setMode(theme.next)}
				aria-label="Theme: {theme.label}. Switch to {themes[theme.next].label}"
				title="Theme: {theme.label}"
			>
				<theme.icon />
			</Button>
		</header>
		<div bind:this={content} data-slot="page-content" class="@container/main min-h-0 flex-1 overflow-y-auto p-4 lg:p-6">
			{@render children()}
		</div>
	</Sidebar.Inset>
</Sidebar.Provider>
