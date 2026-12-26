<script>
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { api } from '$lib/api.js';
	import { auth } from '$lib/auth.svelte.js';
	import { formatDate } from '$lib/format.js';
	import { t } from '$lib/i18n.svelte.js';

	/** @typedef {{ id: string, short_code: string, inventory_number: string | null, serial_number: string | null, name: string, type: string, manufacturer: string | null, model: string | null, status: string, location_id: string, location_name: string, employee_id: string | null, employee_name: string | null, department_id: string | null, department_name: string | null, attrs: Record<string, unknown>, purchase_date: string | null, warranty_until: string | null, cost: number | null, cost_currency: string, notes: string | null }} Asset */

	let asset = $state(/** @type {Asset | null} */ (null));
	let loading = $state(true);
	let error = $state('');
	let started = $state(false);

	/** @param {string} type */
	function typeLabel(type) {
		// @ts-ignore
		return t(`asset_type_${type}`);
	}

	/** @param {string} status */
	function statusLabel(status) {
		// @ts-ignore
		return t(`asset_status_${status}`);
	}

	$effect(() => {
		if (!auth.loaded) return;
		if (!auth.user) {
			goto(`/login?next=${encodeURIComponent(page.url.pathname)}`, { replaceState: true });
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
			const payload = await api(`/api/v1/assets/${page.params.id}`);
			asset = payload.data;
		} catch (err) {
			error = err instanceof Error ? err.message : t('common_error');
		} finally {
			loading = false;
		}
	}
</script>

<svelte:head>
	<title>{asset ? asset.name : t('assets_card_title')} — Tapiora</title>
</svelte:head>

<main>
	<div class="card narrow">
		<p><a href="/assets">{t('assets_back')}</a></p>
		{#if loading}
			<p class="muted">{t('common_loading')}</p>
		{:else if error || !asset}
			<div class="alert alert-error">{error || t('assets_not_found')}</div>
		{:else}
			<h1>{asset.name}</h1>
			<div class="selected-card">
				<div class="selected-card-head">
					<code>{asset.short_code}</code>
					<span class="type-badge">{typeLabel(asset.type)}</span>
					<span class="type-badge">{statusLabel(asset.status)}</span>
				</div>
			</div>
			<div class="detail-grid">
				<div><span class="muted">{t('assets_inventory_number')}:</span> {asset.inventory_number || '—'}</div>
				<div><span class="muted">{t('assets_serial_number')}:</span> {asset.serial_number || '—'}</div>
				<div><span class="muted">{t('assets_location')}:</span> {asset.location_name}</div>
				<div><span class="muted">{t('assets_employee')}:</span> {asset.employee_name || '—'}</div>
				<div><span class="muted">{t('assets_department')}:</span> {asset.department_name || '—'}</div>
				<div><span class="muted">{t('assets_manufacturer')}:</span> {asset.manufacturer || '—'}</div>
				<div><span class="muted">{t('assets_model')}:</span> {asset.model || '—'}</div>
				<div><span class="muted">{t('assets_purchase_date')}:</span> {formatDate(asset.purchase_date)}</div>
				<div><span class="muted">{t('assets_warranty_until')}:</span> {formatDate(asset.warranty_until)}</div>
				<div>
					<span class="muted">{t('assets_cost')}:</span>
					{asset.cost === null ? '—' : asset.cost.toFixed(2)} {asset.cost_currency}
				</div>
			</div>
			{#if asset.notes}
				<p><span class="muted">{t('assets_notes')}:</span> {asset.notes}</p>
			{/if}
			{#if Object.keys(asset.attrs ?? {}).length > 0}
				<pre>{JSON.stringify(asset.attrs, null, 2)}</pre>
			{/if}
		{/if}
	</div>
</main>
