<script>
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { api } from '$lib/api.js';
	import { auth } from '$lib/auth.svelte.js';
	import { ASSET_STATUSES, ASSET_TYPES, formatDate } from '$lib/format.js';
	import { formatAttrs, parseAttrs } from '$lib/attrs.js';
	import { trapFocus } from '$lib/a11y.js';
	import { confirmDialog } from '$lib/confirm.svelte.js';
	import { t } from '$lib/i18n.svelte.js';
	import { descendantIds } from '$lib/locations.js';
	import QrScanner from '$lib/QrScanner.svelte';
	import { toast } from '$lib/toast.svelte.js';

	/**
	 * @typedef {{ id: string, short_code: string, inventory_number: string | null, serial_number: string | null, name: string, type: string, manufacturer: string | null, model: string | null, status: string, location_id: string, location_name: string, employee_id: string | null, employee_name: string | null, department_id: string | null, department_name: string | null, attrs?: Record<string, unknown>, purchase_date: string | null, warranty_until: string | null, cost: number | null, cost_currency: string, notes: string | null, updated_at: string }} Asset
	 * @typedef {{ name: string, query: string, type: string, status: string, location_id: string, employee_id: string, department_id: string, warranty: string }} SavedView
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
		notes: '',
		attrs: ''
	});

	let selectedIds = $state(/** @type {string[]} */ ([]));
	let bulkOpen = $state(false);
	let bulkAction = $state('move');
	let bulkTarget = $state('');
	let bulkWorking = $state(false);
	let savedViews = $state(/** @type {SavedView[]} */ ([]));
	let activeView = $state('');
	let viewModalOpen = $state(false);
	let viewName = $state('');

	const isAdmin = $derived(auth.user?.role === 'admin');
	const showMyTab = $derived(Boolean(auth.user?.employee_id) || auth.user?.role === 'employee');
	const allVisibleSelected = $derived(assets.length > 0 && assets.every((asset) => selectedIds.includes(asset.id)));
	const quickActive = $derived.by(() => {
		if (statusFilter === 'repair') return 'repair';
		if (warrantyFilter === '30') return 'warranty';
		const baseEmpty =
			!statusFilter && !warrantyFilter && !typeFilter && !locationFilter && !query && !departmentFilter;
		if (!baseEmpty) return '';
		if (
			showMyTab &&
			((auth.user?.role === 'employee' && !employeeFilter) ||
				(auth.user?.employee_id && employeeFilter === auth.user.employee_id))
		) {
			return 'my';
		}
		return !employeeFilter ? 'all' : '';
	});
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
		loadSavedViews();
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
		const savedScroll = sessionStorage.getItem('tapiora_assets_scroll');
		if (savedScroll && !params.toString()) {
			setTimeout(() => window.scrollTo(0, Number(savedScroll) || 0), 0);
			sessionStorage.removeItem('tapiora_assets_scroll');
		}
	}

	function loadSavedViews() {
		try {
			const raw = localStorage.getItem('tapiora_asset_views');
			const parsed = raw ? JSON.parse(raw) : [];
			savedViews = Array.isArray(parsed)
				? parsed.filter((item) => item && typeof item.name === 'string')
				: [];
		} catch {
			savedViews = [];
		}
	}

	/** @param {Asset} asset */
	function rememberScroll(asset) {
		sessionStorage.setItem('tapiora_assets_scroll', String(window.scrollY));
		return true;
	}

	/**
	 * @param {Asset} asset
	 */
	function toggleSelected(asset) {
		if (selectedIds.includes(asset.id)) {
			selectedIds = selectedIds.filter((id) => id !== asset.id);
		} else {
			selectedIds = [...selectedIds, asset.id];
		}
	}

	function toggleSelectAll() {
		if (allVisibleSelected) {
			selectedIds = selectedIds.filter((id) => !assets.some((asset) => asset.id === id));
		} else {
			selectedIds = Array.from(new Set([...selectedIds, ...assets.map((asset) => asset.id)]));
		}
	}

	function bulkPrintLabels() {
		if (selectedIds.length === 0) return;
		const params = new URLSearchParams({ ids: selectedIds.join(',') });
		goto(`/labels?${params.toString()}`);
	}

	/** @param {string} action */
	function openBulkModal(action) {
		bulkAction = action;
		bulkTarget = '';
		bulkOpen = true;
	}

	async function runBulk() {
		if (selectedIds.length === 0) return;
		if (bulkAction === 'write-off') {
			if (!(await confirmDialog(t('assets_bulk_confirm_write_off')))) return;
		} else if (!bulkTarget) {
			toast(t('common_required'), 'error');
			return;
		}
		bulkWorking = true;
		try {
			for (const id of selectedIds) {
				if (bulkAction === 'move') {
					await api(`/api/v1/assets/${id}/actions/move`, {
						method: 'POST',
						body: { location_id: bulkTarget, reason: t('assets_bulk_reason_move') }
					});
				} else if (bulkAction === 'assign') {
					await api(`/api/v1/assets/${id}/actions/assign`, {
						method: 'POST',
						body: { employee_id: bulkTarget, reason: t('assets_bulk_reason_assign') }
					});
				} else if (bulkAction === 'write-off') {
					await api(`/api/v1/assets/${id}/actions/write-off`, {
						method: 'POST',
						body: { reason: t('assets_bulk_reason_writeoff') }
					});
				}
			}
			toast(t('assets_bulk_done'));
			selectedIds = [];
			bulkOpen = false;
			await loadAssets();
		} catch (err) {
			toast(err instanceof Error ? err.message : t('common_error'), 'error');
		} finally {
			bulkWorking = false;
		}
	}

	/** @param {string} name */
	function applySavedView(name) {
		activeView = name;
		const view = savedViews.find((item) => item.name === name);
		if (!view) return;
		query = view.query;
		appliedQuery = view.query.trim();
		typeFilter = view.type;
		statusFilter = view.status;
		locationFilter = view.location_id;
		employeeFilter = view.employee_id;
		departmentFilter = view.department_id;
		warrantyFilter = view.warranty;
		pageNum = 1;
		void loadAssets();
	}

	function saveCurrentView() {
		const name = viewName.trim();
		if (!name) {
			toast(t('common_required'), 'error');
			return;
		}
		const view = {
			name,
			query,
			type: typeFilter,
			status: statusFilter,
			location_id: locationFilter,
			employee_id: employeeFilter,
			department_id: departmentFilter,
			warranty: warrantyFilter
		};
		savedViews = [...savedViews.filter((item) => item.name !== name), view];
		localStorage.setItem('tapiora_asset_views', JSON.stringify(savedViews));
		activeView = name;
		viewName = '';
		viewModalOpen = false;
		toast(t('assets_view_saved') || t('common_success'));
	}

	function deleteSavedView() {
		if (!activeView) return;
		savedViews = savedViews.filter((item) => item.name !== activeView);
		localStorage.setItem('tapiora_asset_views', JSON.stringify(savedViews));
		activeView = '';
	}

	/** @param {string} tab */
	async function applyQuickTab(tab) {
		statusFilter = tab === 'repair' ? 'repair' : '';
		warrantyFilter = tab === 'warranty' ? '30' : '';
		query = '';
		appliedQuery = '';
		typeFilter = '';
		locationFilter = '';
		employeeFilter = '';
		departmentFilter = '';
		if (tab === 'my') {
			if (auth.user?.role === 'employee') {
				// Employee assets are already scoped by the backend.
			} else if (auth.user?.employee_id) {
				employeeFilter = auth.user.employee_id;
			}
		}
		activeView = '';
		pageNum = 1;
		await loadAssets();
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
		selectedIds = [];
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
		selectedIds = [];
		activeView = '';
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
			notes: '',
			attrs: ''
		};
		error = '';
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
			notes: asset.notes ?? '',
			attrs: formatAttrs(asset.attrs)
		};
		error = '';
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
		if (!form.name.trim() || !form.location_id) {
			error = t('common_required');
			return;
		}
		const attrs = parseAttrs(form.attrs);
		if (attrs === null) {
			error = t('assets_invalid_json');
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
			notes: form.notes.trim(),
			attrs
		};
		try {
			if (editingId) {
				await api(`/api/v1/assets/${editingId}`, { method: 'PATCH', body });
				toast(t('assets_updated'));
			} else {
				await api('/api/v1/assets', { method: 'POST', body });
				toast(t('assets_created'));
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

		<div class="quick-tabs" role="tablist" aria-label={t('assets_title')}>
			<button type="button" class={quickActive === 'all' ? 'quick-tab active' : 'quick-tab'} onclick={() => applyQuickTab('all')}>
				{t('assets_quick_all')}
			</button>
			<button type="button" class={quickActive === 'repair' ? 'quick-tab active' : 'quick-tab'} onclick={() => applyQuickTab('repair')}>
				{t('assets_quick_repair')}
			</button>
			<button type="button" class={quickActive === 'warranty' ? 'quick-tab active' : 'quick-tab'} onclick={() => applyQuickTab('warranty')}>
				{t('assets_quick_warranty')}
			</button>
			{#if showMyTab}
				<button type="button" class={quickActive === 'my' ? 'quick-tab active' : 'quick-tab'} onclick={() => applyQuickTab('my')}>
					{t('assets_quick_my')}
				</button>
			{/if}
		</div>

		<div class="saved-views-bar">
			<label>
				{t('assets_saved_views')}
				<select value={activeView} onchange={(event) => applySavedView(event.currentTarget.value)}>
					<option value="">—</option>
					{#each savedViews as view (view.name)}
						<option value={view.name}>{view.name}</option>
					{/each}
				</select>
			</label>
			<button class="button-ghost" type="button" onclick={() => (viewModalOpen = true)}>
				{t('assets_save_view')}
			</button>
			{#if activeView}
				<button class="button-ghost" type="button" onclick={deleteSavedView}>{t('common_delete')}</button>
			{/if}
		</div>

		{#if selectedIds.length > 0 && isAdmin}
			<div class="bulk-bar glass" role="region" aria-label={t('assets_bulk_actions')}>
				<strong>{t('assets_bulk_selected')}: {selectedIds.length}</strong>
				<div class="actions">
					<button class="button-ghost" type="button" onclick={bulkPrintLabels}>{t('assets_bulk_print')}</button>
					<button class="button-ghost" type="button" onclick={() => openBulkModal('move')}>{t('assets_bulk_move')}</button>
					<button class="button-ghost" type="button" onclick={() => openBulkModal('assign')}>{t('assets_bulk_assign')}</button>
					<button class="button-ghost" type="button" onclick={() => openBulkModal('write-off')}>{t('assets_bulk_write_off')}</button>
					<button class="button-ghost" type="button" onclick={() => (selectedIds = [])}>{t('labels_clear_selection')}</button>
				</div>
			</div>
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
				{#if auth.user?.role !== 'employee'}
					<QrScanner />
					<button class="button-ghost" type="button" onclick={() => window.print()}>{t('reports_print')}</button>
				{/if}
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
							{#if isAdmin}
								<th class="check-cell no-print">
									<input
										type="checkbox"
										checked={allVisibleSelected}
										onchange={toggleSelectAll}
										aria-label={t('assets_bulk_actions')}
									/>
								</th>
							{/if}
							<th><button class="th-btn" type="button" onclick={() => toggleSort('short_code')}>{t('assets_short_code')}{arrow('short_code')}</button></th>
							<th><button class="th-btn" type="button" onclick={() => toggleSort('name')}>{t('assets_name')}{arrow('name')}</button></th>
							<th><button class="th-btn" type="button" onclick={() => toggleSort('type')}>{t('assets_type')}{arrow('type')}</button></th>
							<th><button class="th-btn" type="button" onclick={() => toggleSort('status')}>{t('assets_status')}{arrow('status')}</button></th>
							<th><button class="th-btn" type="button" onclick={() => toggleSort('location')}>{t('assets_location')}{arrow('location')}</button></th>
							<th><button class="th-btn" type="button" onclick={() => toggleSort('employee')}>{t('assets_responsible')}{arrow('employee')}</button></th>
							<th><button class="th-btn" type="button" onclick={() => toggleSort('inventory_number')}>{t('assets_inventory_number')}{arrow('inventory_number')}</button></th>
							<th class="warranty-cell"><button class="th-btn" type="button" onclick={() => toggleSort('warranty_until')}>{t('assets_warranty_until')}{arrow('warranty_until')}</button></th>
							<th class="no-print">{t('assets_actions')}</th>
						</tr>
					</thead>
					<tbody>
						{#each assets as asset (asset.id)}
							<tr class={selectedIds.includes(asset.id) ? 'selected-row' : ''}>
								{#if isAdmin}
									<td class="check-cell no-print">
										<input
											type="checkbox"
											checked={selectedIds.includes(asset.id)}
											onchange={() => toggleSelected(asset)}
											aria-label={asset.short_code}
										/>
									</td>
								{/if}
								<td><code>{asset.short_code}</code></td>
								<td>{asset.name}</td>
								<td><span class="type-badge">{assetTypeLabel(asset.type)}</span></td>
								<td><span class="type-badge">{assetStatusLabel(asset.status)}</span></td>
								<td>{asset.location_name}</td>
								<td>{asset.employee_name || asset.department_name || '—'}</td>
								<td>{asset.inventory_number || '—'}</td>
								<td class="warranty-cell">{formatDate(asset.warranty_until)}</td>
								<td class="no-print">
									<div class="actions">
										<a class="button button-ghost" href={`/assets/${asset.id}`} onclick={() => rememberScroll(asset)}>{t('assets_open')}</a>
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
				use:trapFocus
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
									<option value={loc.id}>{'— '.repeat(loc.depth)}{loc.name}{loc.active ? '' : ` (${t('locations_inactive')})`}</option>
								{/each}
							</select>
						</label>
						<label>
							{t('assets_inventory_number')}
							<input type="text" bind:value={form.inventory_number} placeholder={editingId ? '' : t('common_auto')} />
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
					<label>
						{t('assets_attrs')}
						<textarea rows="3" placeholder={t('assets_attrs_hint')} bind:value={form.attrs}></textarea>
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

	{#if bulkOpen && isAdmin}
		<div class="modal-backdrop" role="presentation">
			<div class="modal-card glass" role="dialog" aria-modal="true" tabindex="-1" aria-label={t('assets_bulk_actions')} use:trapFocus>
				<button class="modal-close" type="button" aria-label={t('common_cancel')} onclick={() => (bulkOpen = false)}>
					<svg width="14" height="14" viewBox="0 0 14 14" aria-hidden="true">
						<path d="M2 2l10 10M12 2L2 12" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" />
					</svg>
				</button>
				<h2>{bulkAction === 'move' ? t('assets_bulk_move') : bulkAction === 'assign' ? t('assets_bulk_assign') : t('assets_bulk_write_off')}</h2>
				<p class="muted">{t('assets_bulk_selected')}: {selectedIds.length}</p>
				{#if bulkAction === 'move'}
					<label>
						{t('assets_location')}
						<select bind:value={bulkTarget} required>
							<option value="">{t('assets_none')}</option>
							{#each locationOptions.filter((loc) => loc.active) as loc (loc.id)}
								<option value={loc.id}>{'— '.repeat(loc.depth)}{loc.name}</option>
							{/each}
						</select>
					</label>
				{:else if bulkAction === 'assign'}
					<label>
						{t('assets_employee')}
						<select bind:value={bulkTarget} required>
							<option value="">{t('assets_none')}</option>
							{#each employees as emp (emp.id)}
								<option value={emp.id}>{emp.name}</option>
							{/each}
						</select>
					</label>
				{:else}
					<p>{t('assets_bulk_confirm_write_off')}</p>
				{/if}
				<div class="actions">
					<button type="button" disabled={bulkWorking} onclick={runBulk}>{t('common_confirm')}</button>
					<button class="button-ghost" type="button" onclick={() => (bulkOpen = false)}>{t('common_cancel')}</button>
				</div>
			</div>
		</div>
	{/if}

	{#if viewModalOpen}
		<div class="modal-backdrop" role="presentation">
			<div class="modal-card glass" role="dialog" aria-modal="true" tabindex="-1" aria-label={t('assets_save_view')} use:trapFocus>
				<button class="modal-close" type="button" aria-label={t('common_cancel')} onclick={() => (viewModalOpen = false)}>
					<svg width="14" height="14" viewBox="0 0 14 14" aria-hidden="true">
						<path d="M2 2l10 10M12 2L2 12" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" />
					</svg>
				</button>
				<h2>{t('assets_save_view')}</h2>
				<label>
					{t('assets_view_name')}
					<input type="text" bind:value={viewName} />
				</label>
				<div class="actions">
					<button type="button" onclick={saveCurrentView}>{t('common_save')}</button>
					<button class="button-ghost" type="button" onclick={() => (viewModalOpen = false)}>{t('common_cancel')}</button>
				</div>
			</div>
		</div>
	{/if}
</main>

<svelte:window onkeydown={handleKeydown} />
