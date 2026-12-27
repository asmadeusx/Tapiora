<script>
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { api } from '$lib/api.js';
	import { auth } from '$lib/auth.svelte.js';
	import { t } from '$lib/i18n.svelte.js';

	/** @typedef {{ id: string, short_code: string, inventory_number: string | null, name: string, type: string, status: string, location_name: string }} Asset */

	const FORMATS = [
		'thermal_58x40',
		'thermal_70x40',
		'a4_3x8',
		'a4_4x6'
	];

	let assets = $state(/** @type {Asset[]} */ ([]));
	let selectedAssets = $state(/** @type {Asset[]} */ ([]));
	let total = $state(0);
	let query = $state('');
	let appliedQuery = $state('');
	let loading = $state(false);
	let error = $state('');
	let started = $state(false);
	let labelFormat = $state('a4_3x8');

	const selectedIds = $derived(selectedAssets.map((asset) => asset.id));

	$effect(() => {
		if (!auth.loaded) return;
		if (!auth.user) {
			goto('/login', { replaceState: true });
			return;
		}
		if (!started) {
			started = true;
			void init();
		}
	});

	async function init() {
		await loadAssets();
		const requested = page.url.searchParams.get('asset');
		if (requested && !selectedIds.includes(requested)) {
			const fromList = assets.find((asset) => asset.id === requested);
			if (fromList) {
				selectedAssets = [fromList];
			} else {
				try {
					const payload = await api(`/api/v1/assets/${requested}`);
					selectedAssets = [payload.data];
				} catch {
					// ignore unknown asset
				}
			}
		}
		const idsParam = page.url.searchParams.get('ids');
		if (idsParam) {
			const wanted = idsParam.split(',').map((value) => value.trim()).filter(Boolean);
			const selected = [];
			for (const id of wanted) {
				const existing = assets.find((asset) => asset.id === id) ?? selectedAssets.find((asset) => asset.id === id);
				if (existing) {
					selected.push(existing);
				} else {
					try {
						const payload = await api(`/api/v1/assets/${id}`);
						selected.push(payload.data);
					} catch {
						// ignore unknown asset
					}
				}
			}
			if (selected.length > 0) selectedAssets = selected;
		}
	}

	async function loadAssets() {
		loading = true;
		error = '';
		try {
			const params = new URLSearchParams({
				page: '1',
				per_page: '100',
				sort: 'name',
				order: 'asc',
				q: appliedQuery
			});
			const payload = await api(`/api/v1/assets?${params.toString()}`);
			assets = payload.data;
			total = payload.meta.total;
		} catch (err) {
			error = err instanceof Error ? err.message : t('common_error');
		} finally {
			loading = false;
		}
	}

	/** @param {Event} [event] */
	async function applySearch(event) {
		if (event) event.preventDefault();
		appliedQuery = query.trim();
		await loadAssets();
	}

	/** @param {Asset} asset */
	function toggleAsset(asset) {
		if (selectedIds.includes(asset.id)) {
			selectedAssets = selectedAssets.filter((item) => item.id !== asset.id);
		} else {
			selectedAssets = [...selectedAssets, asset];
		}
	}

	function selectAll() {
		const existing = new Set(selectedIds);
		selectedAssets = [
			...selectedAssets,
			...assets.filter((asset) => !existing.has(asset.id))
		];
	}

	function clearSelection() {
		selectedAssets = [];
	}

	function doPrint() {
		window.print();
	}

	/** @param {string} format */
	function formatLabel(format) {
		// @ts-ignore
		return t(`labels_${format}`);
	}
</script>

<svelte:head>
	<title>{t('labels_title')}</title>
</svelte:head>

<div class={`labels-page format-${labelFormat}`}>
	<main>
		<div class="card no-print">
			<h1>{t('labels_title')}</h1>
			<p class="muted">{t('labels_hint')}</p>

			{#if error}
				<div class="alert alert-error">{error}</div>
			{/if}

			<form class="filter-panel labels-filter" onsubmit={applySearch}>
				<label class="filter-search">
					{t('assets_search')}
					<input
						type="search"
						placeholder={t('labels_search_placeholder')}
						bind:value={query}
					/>
				</label>
				<label>
					{t('labels_format')}
					<select bind:value={labelFormat}>
						{#each FORMATS as format}
							<option value={format}>{formatLabel(format)}</option>
						{/each}
					</select>
				</label>
				<div class="actions filter-actions">
					<button type="submit">{t('assets_search')}</button>
					<button class="button-ghost" type="button" onclick={selectAll}>{t('labels_select_all')}</button>
					<button class="button-ghost" type="button" onclick={clearSelection}>{t('labels_clear_selection')}</button>
					<button type="button" onclick={doPrint} disabled={selectedAssets.length === 0}>
						{t('labels_print')}
					</button>
				</div>
			</form>

			<p class="muted">
				{t('labels_total')}: {total} · {t('labels_selected')}: {selectedAssets.length}
			</p>

			{#if loading && assets.length === 0}
				<p class="muted">{t('common_loading')}</p>
			{:else if assets.length === 0}
				<p class="muted">{t('labels_none_found')}</p>
			{:else}
				<div class="table-wrap">
					<table class="labels-assets-table">
						<thead>
							<tr>
								<th class="check-cell"></th>
								<th>{t('assets_short_code')}</th>
								<th>{t('assets_name')}</th>
								<th>{t('assets_inventory_number')}</th>
								<th>{t('assets_location')}</th>
							</tr>
						</thead>
						<tbody>
							{#each assets as asset (asset.id)}
								<tr>
									<td class="check-cell">
										<input
											type="checkbox"
											checked={selectedIds.includes(asset.id)}
											onchange={() => toggleAsset(asset)}
											aria-label={asset.short_code}
										/>
									</td>
									<td><code>{asset.short_code}</code></td>
									<td>{asset.name}</td>
									<td>{asset.inventory_number || '—'}</td>
									<td>{asset.location_name || '—'}</td>
								</tr>
							{/each}
						</tbody>
					</table>
				</div>
			{/if}
		</div>

		<div class="labels-preview-block">
			<h2 class="no-print">{t('labels_preview')}</h2>
			{#if selectedAssets.length === 0}
				<p class="muted no-print">{t('labels_empty')}</p>
			{:else}
				<div class="label-sheet">
					{#each selectedAssets as asset (asset.id)}
						<div class="label">
							<img
								class="label-qr"
								src={`/api/v1/assets/${asset.id}/qr.png`}
								alt={asset.short_code}
								loading="lazy"
							/>
							<div class="label-inventory">
								{asset.inventory_number ? `#${asset.inventory_number}` : asset.short_code}
							</div>
							<div class="label-name">{asset.name}</div>
						</div>
					{/each}
				</div>
			{/if}
		</div>
	</main>
</div>
