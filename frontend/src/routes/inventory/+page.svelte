<script>
	import { goto } from '$app/navigation';
	import { api } from '$lib/api.js';
	import { auth } from '$lib/auth.svelte.js';
	import { formatDateTime } from '$lib/format.js';
	import { t } from '$lib/i18n.svelte.js';
	import { toast } from '$lib/toast.svelte.js';
	import { trapFocus } from '$lib/a11y.js';

	/** @typedef {{ id: string, name: string, location_id: string | null, location_name: string | null, status: string, notes: string | null, creator_name: string | null, started_at: string, closed_at: string | null, total_items: number, found_items: number }} Session */
	/** @typedef {{ id: string, name: string, type: string, is_active: boolean, children: LocationNode[] }} LocationNode */
	/** @typedef {{ id: string, name: string, depth: number }} LocationOption */

	let sessions = $state(/** @type {Session[]} */ ([]));
	let locations = $state(/** @type {LocationOption[]} */ ([]));
	let loading = $state(false);
	let started = $state(false);
	let formOpen = $state(false);
	let saving = $state(false);
	let form = $state({ name: '', location_id: '', notes: '' });

	const isAdmin = $derived(auth.user?.role === 'admin');

	$effect(() => {
		if (!auth.loaded) return;
		if (!auth.user) {
			goto('/login', { replaceState: true });
			return;
		}
		if (auth.user.role === 'employee') {
			goto('/assets', { replaceState: true });
			return;
		}
		if (!started) {
			started = true;
			void init();
		}
	});

	async function init() {
		try {
			const tree = await api('/api/v1/locations/tree', { cacheTtl: 30000 });
			/** @type {LocationOption[]} */
			const flat = [];
			/** @param {LocationNode[]} nodes @param {number} depth */
			const walk = (nodes, depth) => {
				for (const node of nodes) {
					if (node.is_active) flat.push({ id: node.id, name: node.name, depth });
					walk(node.children ?? [], depth + 1);
				}
			};
			walk(tree.data, 0);
			locations = flat;
		} catch {
			locations = [];
		}
		await loadSessions();
	}

	async function loadSessions() {
		loading = true;
		try {
			const payload = await api('/api/v1/inventory', { cacheTtl: 5000 });
			sessions = payload.data;
		} catch (err) {
			toast(err instanceof Error ? err.message : t('common_error'), 'error');
		} finally {
			loading = false;
		}
	}

	/** @param {SubmitEvent} event */
	async function createSession(event) {
		event.preventDefault();
		if (!form.name.trim()) {
			toast(t('common_required'), 'error');
			return;
		}
		saving = true;
		try {
			const payload = await api('/api/v1/inventory', {
				method: 'POST',
				body: {
					name: form.name.trim(),
					location_id: form.location_id || null,
					notes: form.notes.trim()
				}
			});
			formOpen = false;
			form = { name: '', location_id: '', notes: '' };
			toast(t('inventory_created'));
			await goto(`/inventory/${payload.data.id}`);
		} catch (err) {
			toast(err instanceof Error ? err.message : t('common_error'), 'error');
		} finally {
			saving = false;
		}
	}
</script>

<svelte:head><title>{t('inventory_title')}</title></svelte:head>

<main>
	<div class="card">
		<h1>{t('inventory_title')}</h1>
		{#if isAdmin}
			<div class="actions">
				<button type="button" onclick={() => (formOpen = true)}>{t('inventory_add')}</button>
			</div>
		{/if}
		{#if loading && sessions.length === 0}
			<p class="muted">{t('common_loading')}</p>
		{:else if sessions.length === 0}
			<p class="muted">{t('inventory_empty')}</p>
		{:else}
			<div class="table-wrap">
				<table class="employees-table">
					<thead>
						<tr>
							<th>{t('inventory_name')}</th>
							<th>{t('inventory_location')}</th>
							<th>{t('inventory_status')}</th>
							<th>{t('inventory_progress')}</th>
							<th>{t('audit_date')}</th>
							<th>{t('licenses_actions')}</th>
						</tr>
					</thead>
					<tbody>
						{#each sessions as session (session.id)}
							<tr>
								<td>{session.name}</td>
								<td>{session.location_name || '—'}</td>
								<td>{session.status === 'active' ? t('inventory_active') : t('inventory_closed')}</td>
								<td>{session.found_items} / {session.total_items}</td>
								<td>{formatDateTime(session.started_at)}</td>
								<td><a class="button button-ghost" href={`/inventory/${session.id}`}>{t('inventory_open')}</a></td>
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
		{/if}
	</div>

	{#if formOpen && isAdmin}
		<div class="modal-backdrop" role="presentation">
			<div class="modal-card glass" role="dialog" aria-modal="true" tabindex="-1" use:trapFocus>
				<button class="modal-close" type="button" aria-label={t('common_cancel')} onclick={() => (formOpen = false)}>
					<svg width="14" height="14" viewBox="0 0 14 14" aria-hidden="true"><path d="M2 2l10 10M12 2L2 12" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" /></svg>
				</button>
				<h2>{t('inventory_add')}</h2>
				<form onsubmit={createSession}>
					<label>{t('inventory_name')}<input type="text" bind:value={form.name} required /></label>
					<label>
						{t('inventory_location')}
						<select bind:value={form.location_id}>
							<option value="">{t('assets_all_locations')}</option>
							{#each locations as loc (loc.id)}
								<option value={loc.id}>{'— '.repeat(loc.depth)}{loc.name}</option>
							{/each}
						</select>
					</label>
					<label>{t('inventory_notes')}<textarea rows="2" bind:value={form.notes}></textarea></label>
					<div class="actions">
						<button type="submit" disabled={saving}>{t('inventory_create')}</button>
						<button class="button-ghost" type="button" onclick={() => (formOpen = false)}>{t('common_cancel')}</button>
					</div>
				</form>
			</div>
		</div>
	{/if}
</main>
