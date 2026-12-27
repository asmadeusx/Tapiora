<script>
	import { goto } from '$app/navigation';
	import { api } from '$lib/api.js';
	import { auth } from '$lib/auth.svelte.js';
	import { formatDateTime } from '$lib/format.js';
	import { t } from '$lib/i18n.svelte.js';

	/** @typedef {{ id: string, entity_type: string, entity_id: string, event_type: string, actor_id: string | null, actor_name: string | null, payload: unknown, created_at: string }} AuditEvent */

	let events = $state(/** @type {AuditEvent[]} */ ([]));
	let meta = $state({ page: 1, per_page: 50, total: 0 });
	let loading = $state(false);
	let started = $state(false);
	let error = $state('');
	let q = $state('');
	let entityType = $state('');
	let eventType = $state('');
	let dateFrom = $state('');
	let dateTo = $state('');
	let pageNum = $state(1);

	$effect(() => {
		if (!auth.loaded) return;
		if (!auth.user) {
			goto('/login', { replaceState: true });
			return;
		}
		if (auth.user.role !== 'admin') {
			goto('/', { replaceState: true });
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
			const params = new URLSearchParams({ page: String(pageNum), per_page: '50' });
			if (q.trim()) params.set('q', q.trim());
			if (entityType.trim()) params.set('entity_type', entityType.trim());
			if (eventType.trim()) params.set('event_type', eventType.trim());
			if (dateFrom) params.set('date_from', dateFrom);
			if (dateTo) params.set('date_to', dateTo);
			const payload = await api(`/api/v1/audit?${params.toString()}`);
			events = payload.data;
			meta = payload.meta;
		} catch (err) {
			error = err instanceof Error ? err.message : t('common_error');
		} finally {
			loading = false;
		}
	}

	/** @param {Event} [event] */
	async function applyFilters(event) {
		if (event) event.preventDefault();
		pageNum = 1;
		await load();
	}

	/** @param {number} next */
	async function goPage(next) {
		const maxPage = Math.max(1, Math.ceil(meta.total / meta.per_page));
		if (next < 1 || next > maxPage) return;
		pageNum = next;
		await load();
	}
</script>

<svelte:head>
	<title>{t('audit_title')}</title>
</svelte:head>

<main>
	<div class="card">
		<h1>{t('audit_title')}</h1>
		{#if error}<div class="alert alert-error">{error}</div>{/if}
		<form class="filter-panel" onsubmit={applyFilters}>
			<label class="filter-search">
				{t('audit_actor')}
				<input type="search" bind:value={q} placeholder={t('audit_search')} />
			</label>
			<label>{t('audit_entity')}<input type="text" bind:value={entityType} placeholder="asset, license, user…" /></label>
			<label>{t('audit_event')}<input type="text" bind:value={eventType} placeholder="created, moved, written_off…" /></label>
			<label>{t('audit_from')}<input type="date" bind:value={dateFrom} /></label>
			<label>{t('audit_to')}<input type="date" bind:value={dateTo} /></label>
			<div class="actions filter-actions">
				<button type="submit">{t('audit_search')}</button>
			</div>
		</form>
		<p class="muted">{t('audit_total')}: {meta.total}</p>
		{#if loading && events.length === 0}
			<p class="muted">{t('common_loading')}</p>
		{:else if events.length === 0}
			<p class="muted">{t('audit_empty')}</p>
		{:else}
			<div class="table-wrap">
				<table class="assets-table">
					<thead>
						<tr>
							<th>{t('audit_date')}</th>
							<th>{t('audit_actor')}</th>
							<th>{t('audit_entity')}</th>
							<th>{t('audit_event')}</th>
							<th>{t('audit_details')}</th>
						</tr>
					</thead>
					<tbody>
						{#each events as event (event.id)}
							<tr>
								<td>{formatDateTime(event.created_at)}</td>
								<td>{event.actor_name || '—'}</td>
								<td><code>{event.entity_type}</code><div class="muted"><small>{event.entity_id}</small></div></td>
								<td><span class="type-badge">{event.event_type}</span></td>
								<td><code class="audit-payload">{JSON.stringify(event.payload)}</code></td>
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
			<div class="pager">
				<button class="button-ghost" type="button" onclick={() => goPage(meta.page - 1)} disabled={meta.page <= 1}>{t('assets_prev')}</button>
				<span class="muted">{meta.page} / {Math.max(1, Math.ceil(meta.total / meta.per_page))}</span>
				<button class="button-ghost" type="button" onclick={() => goPage(meta.page + 1)} disabled={meta.page >= Math.ceil(meta.total / meta.per_page)}>{t('assets_next')}</button>
			</div>
		{/if}
	</div>
</main>
