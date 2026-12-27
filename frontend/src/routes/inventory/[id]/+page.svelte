<script>
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { api } from '$lib/api.js';
	import { auth } from '$lib/auth.svelte.js';
	import { confirmDialog } from '$lib/confirm.svelte.js';
	import { formatDateTime } from '$lib/format.js';
	import { t } from '$lib/i18n.svelte.js';
	import QrScanner from '$lib/QrScanner.svelte';
	import { toast } from '$lib/toast.svelte.js';

	/** @typedef {{ id: string, asset_id: string, short_code: string, inventory_number: string | null, asset_name: string, type: string, status: string, location_name: string | null, expected_location_name: string | null, moved: boolean, employee_name: string | null, found: boolean, scanned_at: string | null }} Item */
	/** @typedef {{ id: string, name: string, location_name: string | null, status: string, notes: string | null, creator_name: string | null, started_at: string, closed_at: string | null, total_items: number, found_items: number, items: Item[] }} Session */

	let session = $state(/** @type {Session | null} */ (null));
	let loading = $state(true);
	let error = $state('');
	let started = $state(false);
	let scanCode = $state('');
	let scanning = $state(false);
	let filter = $state('all');

	const isAdmin = $derived(auth.user?.role === 'admin');
	const visibleItems = $derived.by(() => {
		const items = session?.items ?? [];
		if (filter === 'found') return items.filter((item) => item.found);
		if (filter === 'missing') return items.filter((item) => !item.found);
		return items;
	});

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
			void load();
		}
	});

	async function load() {
		loading = true;
		error = '';
		try {
			const payload = await api(`/api/v1/inventory/${page.params.id}`);
			session = payload.data;
		} catch (err) {
			error = err instanceof Error ? err.message : t('common_error');
		} finally {
			loading = false;
		}
	}

	/** @param {string} code */
	async function markScanned(code) {
		if (!session || !code.trim()) return;
		scanning = true;
		try {
			const payload = await api(`/api/v1/inventory/${session.id}/scan`, {
				method: 'POST',
				body: { short_code: code.trim() }
			});
			scanCode = '';
			toast(`${payload.data.item.short_code} · ${payload.data.item.moved ? t('inventory_moved') : t('inventory_found')}`);
			await load();
		} catch (err) {
			toast(err instanceof Error ? err.message : t('common_error'), 'error');
		} finally {
			scanning = false;
		}
	}

	/** @param {SubmitEvent} event */
	async function scan(event) {
		event.preventDefault();
		await markScanned(scanCode);
	}

	async function closeSession() {
		if (!session) return;
		if (!(await confirmDialog(t('inventory_confirm_close')))) return;
		try {
			await api(`/api/v1/inventory/${session.id}/close`, { method: 'POST' });
			toast(t('inventory_closed_msg'));
			await load();
		} catch (err) {
			toast(err instanceof Error ? err.message : t('common_error'), 'error');
		}
	}
</script>

<svelte:head><title>{session?.name || t('inventory_title')}</title></svelte:head>

<main>
	<div class="card">
		<p><a href="/inventory">← {t('inventory_title')}</a></p>
		{#if loading && !session}
			<p class="muted">{t('common_loading')}</p>
		{:else if error || !session}
			<div class="alert alert-error">{error || t('common_error')}</div>
		{:else}
			<div class="detail-head">
				<div>
					<h1>{session.name}</h1>
					<p class="muted">
						{session.location_name || t('assets_all_locations')} · {session.status === 'active' ? t('inventory_active') : t('inventory_closed')} · {formatDateTime(session.started_at)}
					</p>
				</div>
				<div class="actions">
					<a class="button button-ghost" href={`/print/inventory/${session.id}`} target="_blank" rel="noopener">{t('inventory_print')}</a>
					{#if isAdmin && session.status === 'active'}
						<button type="button" onclick={closeSession}>{t('inventory_close')}</button>
					{/if}
				</div>
			</div>
			<div class="kpi-grid" style="grid-template-columns: repeat(2, minmax(0, 1fr));">
				<div class="card kpi-card"><span class="kpi-label">{t('inventory_found')}</span><strong class="kpi-value">{session.found_items} / {session.total_items}</strong></div>
				<div class="card kpi-card"><span class="kpi-label">{t('inventory_missing')}</span><strong class="kpi-value">{session.total_items - session.found_items}</strong></div>
			</div>

			{#if isAdmin && session.status === 'active'}
				<form class="filter-panel" onsubmit={scan}>
					<label class="filter-search">
						{t('inventory_scan')}
						<input type="text" placeholder={t('inventory_scan_placeholder')} bind:value={scanCode} />
					</label>
					<div class="actions filter-actions">
						<QrScanner onDecode={markScanned} />
						<button type="submit" disabled={scanning}>{t('inventory_scan')}</button>
					</div>
				</form>
			{/if}

			<div class="actions tab-bar">
				<button type="button" class={filter === 'all' ? '' : 'button-ghost'} onclick={() => (filter = 'all')}>{t('inventory_items')} ({session.total_items})</button>
				<button type="button" class={filter === 'found' ? '' : 'button-ghost'} onclick={() => (filter = 'found')}>{t('inventory_found')} ({session.found_items})</button>
				<button type="button" class={filter === 'missing' ? '' : 'button-ghost'} onclick={() => (filter = 'missing')}>{t('inventory_missing')} ({session.total_items - session.found_items})</button>
			</div>

			<div class="table-wrap">
				<table class="assets-table">
					<thead>
						<tr>
							<th>{t('assets_short_code')}</th>
							<th>{t('assets_name')}</th>
							<th>{t('assets_location')}</th>
							<th>{t('assets_responsible')}</th>
							<th>{t('inventory_status')}</th>
						</tr>
					</thead>
					<tbody>
						{#each visibleItems as item (item.id)}
							<tr>
								<td><code>{item.short_code}</code></td>
								<td>{item.asset_name}</td>
								<td>
									{item.location_name || '—'}
									{#if item.moved}
										<div class="muted">→ {item.expected_location_name || t('inventory_moved')}</div>
									{/if}
								</td>
								<td>{item.employee_name || '—'}</td>
								<td>
									<span class={`type-badge ${item.found ? (item.moved ? 'moved-badge' : '') : 'missing-badge'}`}>
										{!item.found ? t('inventory_missing') : item.moved ? t('inventory_moved') : t('inventory_found')}
									</span>
									{#if item.scanned_at}<div class="muted">{formatDateTime(item.scanned_at)}</div>{/if}
								</td>
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
		{/if}
	</div>
</main>
