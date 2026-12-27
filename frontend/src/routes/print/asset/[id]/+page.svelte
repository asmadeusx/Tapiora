<script>
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { api } from '$lib/api.js';
	import { auth } from '$lib/auth.svelte.js';
	import { formatDate } from '$lib/format.js';
	import { t } from '$lib/i18n.svelte.js';

	/** @typedef {{ id: string, short_code: string, inventory_number: string | null, serial_number: string | null, name: string, type: string, manufacturer: string | null, model: string | null, status: string, location_name: string, employee_name: string | null, department_name: string | null, purchase_date: string | null, warranty_until: string | null, cost: number | null, cost_currency: string, notes: string | null, attrs: Record<string, unknown> }} Asset */

	const TEMPLATES = ['acceptance', 'transfer', 'writeoff'];

	let asset = $state(/** @type {Asset | null} */ (null));
	let orgName = $state('Tapiora');
	let template = $state('acceptance');
	let loading = $state(true);
	let error = $state('');
	let started = $state(false);

	$effect(() => {
		if (!auth.loaded) return;
		if (!auth.user) {
			goto('/login', { replaceState: true });
			return;
		}
		if (!started) {
			started = true;
			void load();
		}
	});

	async function load() {
		loading = true;
		try {
			const [assetPayload, basic] = await Promise.all([
				api(`/api/v1/assets/${page.params.id}`),
				api('/api/v1/settings/basic')
			]);
			asset = assetPayload.data;
			orgName = basic.data?.organization_name || 'Tapiora';
			template = page.url.searchParams.get('template') || 'acceptance';
		} catch (err) {
			error = err instanceof Error ? err.message : t('common_error');
		} finally {
			loading = false;
		}
	}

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
</script>

<svelte:head>
	<title>{t('print_title')} — {asset?.name ?? ''}</title>
</svelte:head>

<main class="print-page">
	<div class="card no-print print-toolbar">
		<a href={asset ? `/assets/${asset.id}` : '/assets'}>{t('print_back')}</a>
		<label>
			{t('print_template')}
			<select bind:value={template}>
				{#each TEMPLATES as item}
					<option value={item}>
						{item === 'acceptance'
							? t('print_tpl_acceptance')
							: item === 'transfer'
								? t('print_tpl_transfer')
								: t('print_tpl_writeoff')}
					</option>
				{/each}
			</select>
		</label>
		<button type="button" onclick={() => window.print()}>{t('print_print')}</button>
	</div>

	{#if loading}
		<p class="muted no-print">{t('common_loading')}</p>
	{:else if error || !asset}
		<div class="alert alert-error no-print">{error || t('assets_not_found')}</div>
	{:else}
		<article class="print-document">
			<header class="print-doc-head">
				<div>{orgName}</div>
				<h1>
					{template === 'acceptance'
						? t('print_tpl_acceptance')
						: template === 'transfer'
							? t('print_tpl_transfer')
							: t('print_tpl_writeoff')}
					№ {template === 'acceptance' ? 'П-' : template === 'transfer' ? 'М-' : 'С-'}{asset.short_code}
				</h1>
				<div>{t('print_date')}: {formatDate(new Date().toISOString())}</div>
			</header>

			<table class="print-table">
				<tbody>
					<tr><th>{t('assets_short_code')}</th><td>{asset.short_code}</td></tr>
					<tr><th>{t('assets_name')}</th><td>{asset.name}</td></tr>
					<tr><th>{t('assets_type')}</th><td>{typeLabel(asset.type)}</td></tr>
					<tr><th>{t('assets_status')}</th><td>{statusLabel(asset.status)}</td></tr>
					<tr><th>{t('assets_inventory_number')}</th><td>{asset.inventory_number || '—'}</td></tr>
					<tr><th>{t('assets_serial_number')}</th><td>{asset.serial_number || '—'}</td></tr>
					<tr><th>{t('assets_manufacturer')} / {t('assets_model')}</th><td>{asset.manufacturer || '—'} / {asset.model || '—'}</td></tr>
					<tr><th>{t('assets_location')}</th><td>{asset.location_name}</td></tr>
					<tr><th>{t('assets_responsible')}</th><td>{asset.employee_name || asset.department_name || '—'}</td></tr>
					<tr><th>{t('assets_purchase_date')}</th><td>{formatDate(asset.purchase_date)}</td></tr>
					<tr><th>{t('assets_warranty_until')}</th><td>{formatDate(asset.warranty_until)}</td></tr>
					<tr><th>{t('assets_cost')}</th><td>{asset.cost === null ? '—' : `${asset.cost.toFixed(2)} ${asset.cost_currency}`}</td></tr>
					{#if template === 'writeoff'}
						<tr><th>{t('action_reason')}</th><td>{asset.notes || '—'}</td></tr>
					{/if}
				</tbody>
			</table>

			{#if template === 'acceptance'}
				<p>{t('print_acceptance_text')}</p>
			{:else if template === 'transfer'}
				<p>{t('print_transfer_text')}</p>
			{:else}
				<p>{t('print_writeoff_text')}</p>
			{/if}

			<div class="print-signatures">
				<div>
					<strong>{t('print_admin_sign')}</strong>
					<div class="sign-line">________________ / ________________</div>
				</div>
				<div>
					<strong>{t('print_employee_sign')}</strong>
					<div class="sign-line">________________ / ________________</div>
				</div>
			</div>
		</article>
	{/if}
</main>
