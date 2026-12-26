<script lang="ts">
	import { onMount } from 'svelte';
	import { api, type AgentSettings, type Preferences } from '#lib/api/client.js';
	import { withToast } from '#lib/toast.js';
	import { timeAgo } from '#lib/format.js';
	import Disclosure from '#lib/components/app/disclosure.svelte';
	import * as Dialog from '#lib/components/ui/dialog/index.js';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import { Switch } from '#lib/components/ui/switch/index.js';
	import { Label } from '#lib/components/ui/label/index.js';
	import CopyButton from '#lib/components/app/copy-button.svelte';
	import ConfirmDialog from '#lib/components/app/confirm-dialog.svelte';
	import Bell from '@lucide/svelte/icons/bell';
	import Plug from '@lucide/svelte/icons/plug';

	/** One half of it: what to be told about, or access for MCP clients. */
	let { part }: { part: 'notifications' | 'agents' } = $props();

	let preferences = $state<Preferences>();
	/** As the server has them, to tell what is unsaved. */
	let saved = $state('');
	const dirty = $derived(!!preferences && JSON.stringify(preferences) !== saved);
	let agents = $state<AgentSettings>();
	let name = $state('');
	let days = $state(30);
	let forever = $state(false);
	let scopes = $state(['read']);
	let secret = $state('');
	let revoking = $state<number | null>(null);
	let busy = $state(false);
	let creating = $state(false);
	const options = [
		['updates','App, patch and tool updates'],
		['successes','Successful builds'],
		['automatic','Automatic build groups']
	] as const;
	const descriptions: Record<string,string> = {
		read: 'Read apps, builds and notifications',
		diagnostics: 'Inspect runtime checks and redacted logs',
		'builds:write': 'Start, retry and cancel builds',
		'updates:write': 'Apply updates and run automation, including automatic builds',
		'notifications:write': 'Mark notifications read'
	};
	const endpoint = $derived(agents?.endpoint ?? (import.meta.env.DEV ? 'http://127.0.0.1:8080/mcp' : location.origin + '/mcp'));
	// The server accepts MCP calls addressed to localhost, an IP address or BASE_URL
	// (so a rebound DNS name can't reach it): a host name here needs BASE_URL.
	const unreachable = $derived.by(() => {
		if (agents?.endpoint || import.meta.env.DEV) return false;
		const host = location.hostname.replace(/^\[|\]$/g, '');
		return host !== 'localhost' && !/^[\d.]+$/.test(host) && !host.includes(':');
	});
	function lifetime(c: AgentSettings['credentials'][number]) {
		if (c.revoked_at) return 'Revoked';
		if (c.expires_at === null) return 'Never expires';
		return (c.expires_at * 1000 > Date.now() ? 'Expires ' : 'Expired ') + timeAgo(c.expires_at);
	}
	async function refresh() {
		agents = await withToast(() => api().agents());
	}
	onMount(() => {
		if (part === 'agents') void refresh();
		else void withToast(() => api().notifications('all', '', 0, 0)).then(f => {
			preferences = f?.preferences;
			saved = JSON.stringify(preferences ?? null);
		});
	});
	async function save() {
		const sent = $state.snapshot(preferences);
		if (!sent) return;
		busy = true;
		if (await withToast(() => api().savePreferences(sent), 'Saved')) saved = JSON.stringify(sent);
		busy = false;
	}
	async function update(action: () => Promise<unknown>) {
		busy = true;
		try { await action(); await refresh(); } finally { busy = false; }
	}
	async function create(event: SubmitEvent) {
		event.preventDefault();
		await update(async () => {
			const result = await withToast(() => api().createAgent(name, forever ? null : days, scopes));
			if (result) {
				secret = result.token;
				name = '';
				scopes = ['read'];
				days = 30;
				forever = false;
			}
		});
	}
</script>

{#if part === 'notifications'}
	<Disclosure id="notifications" icon={Bell} hue="home" title="Notifications" summary="What to be told about">
		<div class="flex flex-wrap items-start justify-between gap-3">
			<p class="text-muted-foreground min-w-60 flex-1">Failures and unresolved issues stay visible until resolved or dismissed.</p>
		</div>
		{#if preferences}
			<div class="grid gap-4">
				{#each options as [key,label]}
					<div class="flex items-center justify-between gap-3">
						<Label for={'notice-' + key}>{label}</Label>
						<Switch id={'notice-' + key} bind:checked={preferences[key]} />
					</div>
				{/each}
				<Label for="retention">History in days</Label>
				<Input id="retention" type="number" min={1} max={365} class="max-w-32" bind:value={preferences.retention} />
				<Button class="justify-self-start" disabled={!dirty || busy} onclick={save}>Save</Button>
			</div>
		{/if}
	</Disclosure>

{:else}
	<Disclosure id="agents" icon={Plug} title="Access for AI agents" summary={agents ? (agents.enabled ? 'On' : 'Off') : undefined}>
		<div class="flex flex-wrap items-start justify-between gap-3">
			<p class="text-muted-foreground min-w-60 flex-1">Connect MCP clients over Streamable HTTP. Use HTTPS for remote connections.</p>
		</div>
		{#if agents}
			<div class="grid min-w-0 grid-cols-1 gap-4">
				<div class="flex items-center justify-between">
					<Label for="enable-mcp">Enable MCP</Label>
					<Switch id="enable-mcp" checked={agents.enabled} disabled={busy}
						onCheckedChange={enabled => update(() => withToast(() => api().enableAgents(enabled)))} />
				</div>
				{#if agents.enabled}
					<div class="flex items-center justify-between gap-2">
						<code class="break-all">{endpoint}</code>
						<CopyButton text={() => endpoint} title="Copy endpoint" />
					</div>
					{#if unreachable}
						<p class="text-warning text-sm">
							MCP clients can't connect through {location.host}. Set BASE_URL on the server to this address, or connect
							through the server's IP address.
						</p>
					{/if}
					<p class="text-muted-foreground text-sm">Set the Authorization header to Bearer followed by the token. Keep it in your client's secret store.</p>
					<Button class="justify-self-start" onclick={() => creating = true}>Create agent token</Button>
				{/if}
				{#each agents.credentials as credential}
					<div class="flex flex-wrap items-center justify-between gap-2 border-t pt-3">
						<div class="min-w-0 text-sm break-all">
							<p class="font-medium">{credential.name} · #{credential.id}</p>
							<p>{credential.scopes}</p>
							<p class="text-muted-foreground text-xs">{lifetime(credential)} · {credential.last_used ? 'Used ' + timeAgo(credential.last_used) : 'Never used'}</p>
						</div>
						{#if !credential.revoked_at}
							<Button variant="destructive" size="sm" onclick={() => revoking = credential.id}>Revoke</Button>
						{/if}
					</div>
				{/each}
				<div class="flex items-center justify-between border-t pt-3">
					<h3 class="font-medium">Recent tool calls</h3>
					<Button variant="outline" size="sm" onclick={refresh}>Refresh activity</Button>
				</div>
				<div class="max-h-64 overflow-y-auto text-xs">
					{#each agents.audit as entry}
						<div class="flex flex-wrap justify-between gap-1 border-b py-2 break-all">
							<span>{entry.actor} · {entry.tool}{entry.target ? ' #' + entry.target : ''}</span>
							<span>{entry.result} · {timeAgo(entry.created_at)}</span>
						</div>
					{:else}
						<p class="text-muted-foreground">No tool calls yet.</p>
					{/each}
				</div>
			</div>
		{/if}
	</Disclosure>
{/if}

<ConfirmDialog bind:open={() => revoking !== null, (v) => { if (!v) revoking = null; }}
	title="Revoke agent token?" description="Clients using this token will lose access." confirm="Revoke token" destructive {busy}
	onconfirm={() => update(async () => {
		if (await withToast(() => api().revokeAgent(revoking!))) revoking = null;
	})} />

<Dialog.Root open={creating} onOpenChange={v => { if (!busy) {creating = v; secret = ''; scopes = ['read']; name = ''; days = 30; forever = false;} }}>
	<Dialog.Content class="max-h-[90svh] overflow-y-auto">
		<Dialog.Header>
			<Dialog.Title>{secret ? 'Save your token' : 'Create agent token'}</Dialog.Title>
			<Dialog.Description>{secret ? 'This token will only be shown once.' : 'Choose the minimum permissions this agent needs.'}</Dialog.Description>
		</Dialog.Header>
		{#if secret}
			<Alert.Root><Alert.Description class="break-all font-mono">{secret}</Alert.Description></Alert.Root>
			<CopyButton text={() => secret} label="Copy token" />
			<Button onclick={() => { creating = false; secret = ''; }}>Done</Button>
		{:else}
			<form class="grid gap-3" onsubmit={create}>
				<Label for="agent-name">Agent name</Label>
				<Input id="agent-name" required maxlength={80} bind:value={name} />
				<Label for="agent-days">Expires in days</Label>
				<Input id="agent-days" type="number" required min={1} max={365} disabled={forever} bind:value={days} />
				<div class="flex items-center gap-3">
					<Checkbox id="agent-forever" bind:checked={forever} />
					<Label for="agent-forever">Never expires</Label>
				</div>
				{#if forever}<p class="text-muted-foreground text-sm">It works until you revoke it, so anyone who gets hold of it keeps access until then.</p>{/if}
				{#each agents?.scopes ?? [] as scope}
					<div class="flex items-center gap-3">
						<Checkbox id={'agent-' + scope} checked={scopes.includes(scope)}
							onCheckedChange={v => scopes = v ? [...scopes,scope] : scopes.filter(s => s !== scope)} />
						<Label for={'agent-' + scope}>{descriptions[scope]}</Label>
					</div>
				{/each}
				<Button type="submit" disabled={busy || !scopes.length}>Generate token</Button>
			</form>
		{/if}
	</Dialog.Content>
</Dialog.Root>
