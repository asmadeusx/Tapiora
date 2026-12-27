<script>
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { api } from '$lib/api.js';
	import { auth } from '$lib/auth.svelte.js';
	import { formatDate } from '$lib/format.js';
	import { t } from '$lib/i18n.svelte.js';

	/** @typedef {{ id: string, short_code: string, inventory_number: string | null, asset_name: string, location_name: string | null, expected_location_name: string | null, employee_name: string | null, found: boolean, moved: boolean, scanned_at: string | null }} Item */
	/** @typedef {{ id: string, name: string, location_name: string | null, status: string, status_label: string, creator_name: string | null, started_at: string, closed_at: string | null, total_items: number, found_items: number, items: Item[] }} Session */

	let session = $state(/** @type {Session | null} */ (null));
	let orgName = $state('Tapiora');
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
			const [sessionPayload, basic] = await Promise.all([
				api(`/api/v1/inventory/${page.params.id}`),
				api('/api/v1/settings/basic')
			]);
			session = sessionPayload.data;
			orgName = basic.data?.organization_name || 'Tapiora';
		} catch (err) {
			error = err instanceof Error ? err.message : t('common_error');
		} finally {
			loading = false;
		}
	}

	/** @param {Item} item */
	function itemState(item) {
		if (!item.found) return t('inventory_missing');
		if (item.moved) return t('inventory_moved');
		return t('inventory_found');
	}
</script>

<svelte:head>
	<title>{t('print_tpl_inventory')} — {session?.name ?? ''}</title>
</svelte:head>

<main class="print-page">
	<div class="card no-print print-toolbar">
		<a href={session ? `/inventory/${session.id}` : '/inventory'}>{t('print_back')}</a>
		<button type="button" onclick={() => window.print()}>{t('print_print')}</button>
	</div>

	{#if loading}
		<p class="muted no-print">{t('common_loading')}</p>
	{:else if error || !session}
		<div class="alert alert-error no-print">{error || t('common_error')}</div>
	{:else}
		<article class="print-document">
			<header class="print-doc-head">
				<div>{orgName}</div>
				<h1>{t('print_tpl_inventory')} № И-{session.id.slice(0, 8)}</h1>
				<div>{t('print_date')}: {formatDate(session.started_at)}</div>
			</header>
			<p>
				<strong>{session.name}</strong>
				· {t('assets_location')}: {session.location_name || t('assets_all_locations')}
				· {t('inventory_progress')}: {session.found_items} / {session.total_items}
			</p>
			<table class="print-table print-inventory-table">
				<thead>
					<tr>
						<th>№</th>
						<th>{t('assets_short_code')}</th>
						<th>{t('assets_name')}</th>
						<th>{t('assets_inventory_number')}</th>
						<th>{t('assets_location')}</th>
						<th>{t('print_responsible')}</th>
						<th>{t('inventory_status')}</th>
					</tr>
				</thead>
				<tbody>
					{#each session.items as item, index (item.id)}
						<tr>
							<td>{index + 1}</td>
							<td>{item.short_code}</td>
							<td>{item.asset_name}</td>
							<td>{item.inventory_number || '—'}</td>
							<td>{item.location_name || '—'}</td>
							<td>{item.employee_name || '—'}</td>
							<td>{itemState(item)}</td>
						</tr>
					{/each}
				</tbody>
			</table>
			<div class="print-signatures">
				<div>
					<strong>{t('print_admin_sign')}</strong>
					<div class="sign-line">________________ / ________________</div>
				</div>
				<div>
					<strong>{t('print_responsible')}</strong>
					<div class="sign-line">________________ / ________________</div>
				</div>
			</div>
		</article>
	{/if}
</main>
