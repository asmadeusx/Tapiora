<script>
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { api } from '$lib/api.js';
	import { auth } from '$lib/auth.svelte.js';
	import { ASSET_STATUSES, ASSET_TYPES, formatDate } from '$lib/format.js';
	import { t } from '$lib/i18n.svelte.js';
	import { descendantIds } from '$lib/locations.js';

	/**
	 * @typedef {{ id: string, short_code: string, inventory_number: string | null, serial_number: string | null, name: string, type: string, manufacturer: string | null, model: string | null, status: string, location_id: string, location_name: string, employee_id: string | null, employee_name: string | null, department_id: string | null, department_name: string | null, purchase_date: string | null, warranty_until: string | null, cost: number | null, cost_currency: string, notes: string | null, updated_at: string }} Asset
	 * @typedef {{ id: string, name: string }} Option
	 * @typedef {{ id: string, name: string, department_id: string | null }} EmployeeOption
	 * @typedef {{ id: string, type: string, name: string, is_active: boolean, children: LocationNode[] }} LocationNode
	 */

	let assets = $state(/** @type {Asset[]} */ ([]));
	let meta = $state({ page: 1, per_page: 50, total: 0 });
	let employees = $state(/** @type {EmployeeOption[]} */ ([]));
	let departments = $state(/** @type {Option[]} */ ([]));
	let locationsTree = $state(/** @type {LocationNode[]} */ ([]));
	let loading = $state(false);
	let started = $state(false);
	let error = $state('');
	let info = $state('');

	let query = $state('');
	let appliedQuery = $state('');
	let typeFilter = $state('');
	let statusFilter = $state('');
	let locationFilter = $state('');
	let employeeFilter = $state('');
	let departmentFilter = $state('');
	let warrantyFilter = $state('');
	let pageNum = $state(1);
	let perPage = $state(50);
	let sort = $state('updated_at');
	let order = $state('desc');

	let formOpen = $state(false);
	let editingId = $state(/** @type {string | null} */ (null));
	let saving = $state(false);
	let form = $state({
		name: '',
		type: 'laptop',
		status: 'in_use',
		location_id: '',
		inventory_number: '',
		serial_number: '',
		manufacturer: '',
		model: '',
		employee_id: '',
		department_id: '',
		purchase_date: '',
		warranty_until: '',
		cost: '',
		cost_currency: 'RUB',
		notes: ''
	});

	const isAdmin = $derived(auth.user?.role === 'admin');
	const editingAsset = $derived(
		editingId ? (assets.find((asset) => asset.id === editingId) ?? null) : null
	);
	const selectedLocationScope = $derived(descendantIds(locationsTree, locationFilter));
	const filteredEmployees = $derived(
		employees.filter(
			(emp) =>
				!selectedLocationScope ||
				(emp.department_id !== null && selectedLocationScope.has(emp.department_id))
		)
	);
	const filteredDepartments = $derived(
		departments.filter((dept) => !selectedLocationScope || selectedLocationScope.has(dept.id))
	);

	const locationOptions = $derived.by(() => {
		/** @type {{ id: string, name: string, depth: number, active: boolean }[]} */
		const out = [];
		/** @param {LocationNode[]} nodes @param {number} depth */
		const walk = (nodes, depth) => {
			for (const node of nodes) {
				out.push({ id: node.id, name: node.name, depth, active: node.is_active });
				walk(node.children ?? [], depth + 1);
			}
		};
		walk(locationsTree, 0);
		return out;
	});

	/** @param {KeyboardEvent} event */
	function handleKeydown(event) {
		if (formOpen && event.key === 'Escape') {
			closeForm();
		}
	}

	/** @param {string} type */
	function assetTypeLabel(type) {
		// @ts-ignore
		return t(`asset_type_${type}`);
	}

	/** @param {string} status */
	function assetStatusLabel(status) {
		// @ts-ignore
		return t(`asset_status_${status}`);
	}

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
		try {
			const [emp, dept, tree] = await Promise.all([
				api('/api/v1/employees?per_page=100&sort=full_name&order=asc'),
				api('/api/v1/locations?type=department&per_page=100&is_active=true'),
				api('/api/v1/locations/tree')
			]);
			employees = emp.data
				.filter((/** @type {any} */ e) => e.is_active)
				.map((/** @type {any} */ e) => ({
					id: e.id,
					name: e.full_name,
					department_id: e.department_id ?? null
				}));
			departments = dept.data.map((/** @type {any} */ d) => ({ id: d.id, name: d.name }));
			locationsTree = tree.data;
		} catch {
			// options are optional for rendering the list
		}
		const params = page.url.searchParams;
		if (params.get('location_id')) locationFilter = params.get('location_id') ?? '';
		if (params.get('type')) typeFilter = params.get('type') ?? '';
		if (params.get('status')) statusFilter = params.get('status') ?? '';
		if (params.get('employee_id')) employeeFilter = params.get('employee_id') ?? '';
		if (params.get('department_id')) departmentFilter = params.get('department_id') ?? '';
		if (params.get('q')) {
			query = params.get('q') ?? '';
			appliedQuery = query.trim();
		}
		await loadAssets();
		if (params.get('new') === '1' && isAdmin) {
			openCreate();
		}
	}

	async function loadAssets() {
		loading = true;
		error = '';
		try {
			const params = new URLSearchParams({
				page: String(pageNum),
				per_page: String(perPage),
				sort,
				order,
				q: appliedQuery
			});
			if (typeFilter) params.set('type', typeFilter);
			if (statusFilter) params.set('status', statusFilter);
			if (locationFilter) params.set('location_id', locationFilter);
			if (employeeFilter) params.set('employee_id', employeeFilter);
			if (departmentFilter) params.set('department_id', departmentFilter);
			if (warrantyFilter) params.set('warranty_days', warrantyFilter);
			const payload = await api(`/api/v1/assets?${params.toString()}`);
			assets = payload.data;
			meta = payload.meta;
			if (assets.length === 0 && meta.total > 0 && meta.page > 1) {
				pageNum = Math.max(1, Math.ceil(meta.total / perPage));
				await loadAssets();
			}
		} catch (err) {
			error = err instanceof Error ? err.message : t('common_error');
		} finally {
			loading = false;
		}
	}

	/** @param {Event} [event] */
	async function applyFilters(event) {
		if (event) event.preventDefault();
		appliedQuery = query.trim();
		pageNum = 1;
		await loadAssets();
	}

	async function onLocationFilterChange() {
		const scope = descendantIds(locationsTree, locationFilter);
		if (
			employeeFilter &&
			!employees.some(
				(emp) =>
					emp.id === employeeFilter &&
					(!scope || (emp.department_id !== null && scope.has(emp.department_id)))
			)
		) {
			employeeFilter = '';
		}
		if (
			departmentFilter &&
			!departments.some((dept) => dept.id === departmentFilter && (!scope || scope.has(dept.id)))
		) {
			departmentFilter = '';
		}
		await applyFilters();
	}

	async function resetFilters() {
		query = '';
		appliedQuery = '';
		typeFilter = '';
		statusFilter = '';
		locationFilter = '';
		employeeFilter = '';
		departmentFilter = '';
		warrantyFilter = '';
		sort = 'updated_at';
		order = 'desc';
		pageNum = 1;
		await loadAssets();
	}

	async function changePerPage() {
		pageNum = 1;
		await loadAssets();
	}

	/** @param {string} column */
	async function toggleSort(column) {
		if (sort === column) {
			order = order === 'asc' ? 'desc' : 'asc';
		} else {
			sort = column;
			order = 'asc';
		}
		pageNum = 1;
		await loadAssets();
	}

	/** @param {string} column */
	function arrow(column) {
		if (sort !== column) return '';
		return order === 'asc' ? ' ▲' : ' ▼';
	}

	/** @param {number} next */
	async function goPage(next) {
		if (next < 1) return;
		const maxPage = Math.max(1, Math.ceil(meta.total / perPage));
		if (next > maxPage) return;
		pageNum = next;
		await loadAssets();
	}

	function openCreate() {
		editingId = null;
		form = {
			name: '',
			type: 'laptop',
			status: 'in_use',
			location_id: '',
			inventory_number: '',
			serial_number: '',
			manufacturer: '',
			model: '',
			employee_id: '',
			department_id: '',
			purchase_date: '',
			warranty_until: '',
			cost: '',
			cost_currency: 'RUB',
			notes: ''
		};
		error = '';
		info = '';
		formOpen = true;
	}

	/** @param {Asset} asset */
	function openEdit(asset) {
		editingId = asset.id;
		form = {
			name: asset.name,
			type: asset.type,
			status: asset.status,
			location_id: asset.location_id,
			inventory_number: asset.inventory_number ?? '',
			serial_number: asset.serial_number ?? '',
			manufacturer: asset.manufacturer ?? '',
			model: asset.model ?? '',
			employee_id: asset.employee_id ?? '',
			department_id: asset.department_id ?? '',
			purchase_date: asset.purchase_date ?? '',
			warranty_until: asset.warranty_until ?? '',
			cost: asset.cost === null ? '' : String(asset.cost),
			cost_currency: asset.cost_currency || 'RUB',
			notes: asset.notes ?? ''
		};
		error = '';
		info = '';
		formOpen = true;
	}

	function closeForm() {
		formOpen = false;
	}

	function onEmployeeChange() {
		if (form.employee_id) form.department_id = '';
	}

	function onDepartmentChange() {
		if (form.department_id) form.employee_id = '';
	}

	/** @param {SubmitEvent} event */
	async function saveAsset(event) {
		event.preventDefault();
		error = '';
		info = '';
		if (!form.name.trim() || !form.location_id) {
			error = t('common_required');
			return;
		}
		saving = true;
		const costValue = form.cost.trim() === '' ? null : Number(form.cost);
		if (costValue !== null && (!Number.isFinite(costValue) || costValue < 0)) {
			error = t('common_error');
			saving = false;
			return;
		}
		const body = {
			name: form.name.trim(),
			type: form.type,
			status: form.status,
			location_id: form.location_id,
			inventory_number: form.inventory_number.trim(),
			serial_number: form.serial_number.trim(),
			manufacturer: form.manufacturer.trim(),
			model: form.model.trim(),
			employee_id: form.employee_id || null,
			department_id: form.department_id || null,
			purchase_date: form.purchase_date || null,
			warranty_until: form.warranty_until || null,
			cost: costValue,
			cost_currency: form.cost_currency || 'RUB',
			notes: form.notes.trim()
		};
		try {
			if (editingId) {
				await api(`/api/v1/assets/${editingId}`, { method: 'PATCH', body });
				info = t('assets_updated');
			} else {
				await api('/api/v1/assets', { method: 'POST', body });
				info = t('assets_created');
			}
			formOpen = false;
			await loadAssets();
		} catch (err) {
			error = err instanceof Error ? err.message : t('common_error');
		} finally {
			saving = false;
		}
	}
</script>

<svelte:head>
	<title>{t('assets_title')}</title>
</svelte:head>

<main>
	<div class="card">
		<h1>{t('assets_title')}</h1>

		{#if error}
			<div class="alert alert-error">{error}</div>
		{/if}
		{#if info}
			<div class="alert alert-success">{info}</div>
		{/if}

		<form class="filter-panel" onsubmit={applyFilters}>
			<label class="filter-search">
				{t('assets_search')}
				<input type="search" placeholder={t('assets_search_placeholder')} bind:value={query} />
			</label>
			<label>
				{t('assets_type')}
				<select bind:value={typeFilter} onchange={applyFilters}>
					<option value="">{t('assets_all_types')}</option>
					{#each ASSET_TYPES as type}
						<option value={type}>{assetTypeLabel(type)}</option>
					{/each}
				</select>
			</label>
			<label>
				{t('assets_status')}
				<select bind:value={statusFilter} onchange={applyFilters}>
					<option value="">{t('assets_all_statuses')}</option>
					{#each ASSET_STATUSES as status}
						<option value={status}>{assetStatusLabel(status)}</option>
					{/each}
				</select>
			</label>
			{#if auth.user?.role !== 'employee'}
				<label>
					{t('assets_location')}
					<select bind:value={locationFilter} onchange={onLocationFilterChange}>
						<option value="">{t('assets_all_locations')}</option>
						{#each locationOptions as loc (loc.id)}
							<option value={loc.id}>{'— '.repeat(loc.depth)}{loc.name}</option>
						{/each}
					</select>
				</label>
				<label>
					{t('assets_employee')}
					<select bind:value={employeeFilter} onchange={applyFilters}>
						<option value="">{t('assets_all_employees')}</option>
						{#each filteredEmployees as emp (emp.id)}
							<option value={emp.id}>{emp.name}</option>
						{/each}
					</select>
				</label>
				<label>
					{t('assets_department')}
					<select bind:value={departmentFilter} onchange={applyFilters}>
						<option value="">{t('assets_all_departments')}</option>
						{#each filteredDepartments as dept (dept.id)}
							<option value={dept.id}>{dept.name}</option>
						{/each}
					</select>
				</label>
			{/if}
			<label>
				{t('assets_warranty_until')}
				<select bind:value={warrantyFilter} onchange={applyFilters}>
					<option value="">{t('assets_any_warranty')}</option>
					<option value="30">{t('assets_warranty_30')}</option>
					<option value="60">{t('assets_warranty_60')}</option>
					<option value="90">{t('assets_warranty_90')}</option>
				</select>
			</label>
			<label>
				{t('assets_total')}: {meta.total}
				<select bind:value={perPage} onchange={changePerPage} aria-label="per page">
					<option value={25}>25</option>
					<option value={50}>50</option>
					<option value={100}>100</option>
				</select>
			</label>
			<div class="actions filter-actions">
				<button type="submit">{t('assets_search')}</button>
				<button class="button-ghost" type="button" onclick={resetFilters}>{t('assets_reset')}</button>
				{#if isAdmin}
					<button class="button-ghost" type="button" onclick={openCreate}>{t('assets_add')}</button>
				{/if}
			</div>
		</form>

		{#if loading && assets.length === 0}
			<p class="muted">{t('common_loading')}</p>
		{:else if assets.length === 0}
			<p class="muted">{t('assets_empty')}</p>
		{:else}
			<div class="table-wrap">
				<table class="assets-table">
					<thead>
						<tr>
							<th><button class="th-btn" type="button" onclick={() => toggleSort('short_code')}>{t('assets_short_code')}{arrow('short_code')}</button></th>
							<th><button class="th-btn" type="button" onclick={() => toggleSort('name')}>{t('assets_name')}{arrow('name')}</button></th>
							<th><button class="th-btn" type="button" onclick={() => toggleSort('type')}>{t('assets_type')}{arrow('type')}</button></th>
							<th><button class="th-btn" type="button" onclick={() => toggleSort('status')}>{t('assets_status')}{arrow('status')}</button></th>
							<th><button class="th-btn" type="button" onclick={() => toggleSort('location')}>{t('assets_location')}{arrow('location')}</button></th>
							<th><button class="th-btn" type="button" onclick={() => toggleSort('employee')}>{t('assets_responsible')}{arrow('employee')}</button></th>
							<th><button class="th-btn" type="button" onclick={() => toggleSort('inventory_number')}>{t('assets_inventory_number')}{arrow('inventory_number')}</button></th>
							<th><button class="th-btn" type="button" onclick={() => toggleSort('warranty_until')}>{t('assets_warranty_until')}{arrow('warranty_until')}</button></th>
							<th>{t('assets_actions')}</th>
						</tr>
					</thead>
					<tbody>
						{#each assets as asset (asset.id)}
							<tr>
								<td><code>{asset.short_code}</code></td>
								<td>{asset.name}</td>
								<td><span class="type-badge">{assetTypeLabel(asset.type)}</span></td>
								<td><span class="type-badge">{assetStatusLabel(asset.status)}</span></td>
								<td>{asset.location_name}</td>
								<td>{asset.employee_name || asset.department_name || '—'}</td>
								<td>{asset.inventory_number || '—'}</td>
								<td>{formatDate(asset.warranty_until)}</td>
								<td>
									<div class="actions">
										<a class="button button-ghost" href={`/assets/${asset.id}`}>{t('assets_open')}</a>
										{#if isAdmin}
											<button
												class="button-ghost"
												type="button"
												disabled={asset.status === 'written_off'}
												onclick={() => openEdit(asset)}
											>
												{t('assets_edit')}
											</button>
										{/if}
									</div>
								</td>
							</tr>
						{/each}
					</tbody>
				</table>
			</div>

			<div class="pager">
				<button class="button-ghost" type="button" onclick={() => goPage(meta.page - 1)} disabled={meta.page <= 1}>
					{t('assets_prev')}
				</button>
				<span class="muted">{meta.page} / {Math.max(1, Math.ceil(meta.total / perPage))}</span>
				<button
					class="button-ghost"
					type="button"
					onclick={() => goPage(meta.page + 1)}
					disabled={meta.page >= Math.max(1, Math.ceil(meta.total / perPage))}
				>
					{t('assets_next')}
				</button>
			</div>
		{/if}
	</div>

	{#if formOpen && isAdmin}
		<div class="modal-backdrop" role="presentation">
			<div
				class="modal-card glass"
				role="dialog"
				aria-modal="true"
				tabindex="-1"
				aria-label={editingId ? t('assets_edit_title') : t('assets_create_title')}
			>
				<button class="modal-close" type="button" aria-label={t('common_cancel')} onclick={closeForm}>
					<svg width="14" height="14" viewBox="0 0 14 14" aria-hidden="true">
						<path d="M2 2l10 10M12 2L2 12" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" />
					</svg>
				</button>
				<h2>{editingId ? t('assets_edit_title') : t('assets_create_title')}</h2>

				{#if editingAsset}
					<div class="selected-card">
						<div class="selected-card-head">
							<code>{editingAsset.short_code}</code>
							<strong>{editingAsset.name}</strong>
						</div>
						<div class="muted">{assetTypeLabel(editingAsset.type)} · {assetStatusLabel(editingAsset.status)}</div>
						<div class="muted">{t('assets_location')}: {editingAsset.location_name}</div>
						<div class="muted">{t('assets_responsible')}: {editingAsset.employee_name || editingAsset.department_name || '—'}</div>
					</div>
				{/if}

				{#if error}
					<div class="alert alert-error">{error}</div>
				{/if}

				<form onsubmit={saveAsset}>
					<div class="form-grid">
						<label>
							{t('assets_name')}
							<input type="text" bind:value={form.name} required />
						</label>
						<label>
							{t('assets_type')}
							<select bind:value={form.type}>
								{#each ASSET_TYPES as type}
									<option value={type}>{assetTypeLabel(type)}</option>
								{/each}
							</select>
						</label>
						<label>
							{t('assets_status')}
							<select bind:value={form.status}>
								{#each ASSET_STATUSES as status}
									<option value={status}>{assetStatusLabel(status)}</option>
								{/each}
							</select>
						</label>
						<label>
							{t('assets_location')}
							<select bind:value={form.location_id} required>
								<option value="">{t('assets_none')}</option>
								{#each locationOptions as loc (loc.id)}
									<option value={loc.id}>{'— '.repeat(loc.depth)}{loc.name}{loc.active ? '' : ' (неактивна)'}</option>
								{/each}
							</select>
						</label>
						<label>
							{t('assets_inventory_number')}
							<input type="text" bind:value={form.inventory_number} placeholder={editingId ? '' : 'авто'} />
						</label>
						<label>
							{t('assets_serial_number')}
							<input type="text" bind:value={form.serial_number} />
						</label>
						<label>
							{t('assets_manufacturer')}
							<input type="text" bind:value={form.manufacturer} />
						</label>
						<label>
							{t('assets_model')}
							<input type="text" bind:value={form.model} />
						</label>
						<label>
							{t('assets_employee')}
							<select bind:value={form.employee_id} onchange={onEmployeeChange}>
								<option value="">{t('assets_none')}</option>
								{#each employees as emp (emp.id)}
									<option value={emp.id}>{emp.name}</option>
								{/each}
							</select>
						</label>
						<label>
							{t('assets_department')}
							<select bind:value={form.department_id} onchange={onDepartmentChange}>
								<option value="">{t('assets_none')}</option>
								{#each departments as dept (dept.id)}
									<option value={dept.id}>{dept.name}</option>
								{/each}
							</select>
						</label>
						<label>
							{t('assets_purchase_date')}
							<input type="date" bind:value={form.purchase_date} />
						</label>
						<label>
							{t('assets_warranty_until')}
							<input type="date" bind:value={form.warranty_until} />
						</label>
						<label>
							{t('assets_cost')}
							<input type="text" inputmode="decimal" bind:value={form.cost} />
						</label>
						<label>
							{t('assets_currency')}
							<select bind:value={form.cost_currency}>
								<option value="RUB">RUB</option>
								<option value="USD">USD</option>
								<option value="EUR">EUR</option>
								<option value="CNY">CNY</option>
							</select>
						</label>
					</div>
					<p class="muted">{t('assets_responsible_hint')}</p>
					{#if !editingId}
						<p class="muted">{t('assets_auto_inventory')}</p>
					{/if}
					<label>
						{t('assets_notes')}
						<textarea rows="2" bind:value={form.notes}></textarea>
					</label>
					<div class="actions">
						<button type="submit" disabled={saving}>{t('assets_save')}</button>
						<button class="button-ghost" type="button" onclick={closeForm}>
							{t('assets_cancel')}
						</button>
					</div>
				</form>
			</div>
		</div>
	{/if}
</main>

<svelte:window onkeydown={handleKeydown} />
