<script>
	import { goto } from '$app/navigation';
	import { api } from '$lib/api.js';
	import { auth } from '$lib/auth.svelte.js';
	import { formatDate } from '$lib/format.js';
	import { t } from '$lib/i18n.svelte.js';
	import { descendantIds } from '$lib/locations.js';
	import { trapFocus } from '$lib/a11y.js';

	/** @typedef {{ id: string, name: string, type: string, is_active: boolean, children: LocationNode[] }} LocationNode */
	/** @typedef {{ id: string, name: string }} Option */
	/** @typedef {{ id: string, name: string, department_id: string | null }} EmployeeOption */
	/** @typedef {{ id: string, name: string, depth: number }} LocationOption */
	/** @typedef {{ dry_run: boolean, total: number, ok: number, errors: number, rows: { line: number, status: string, name?: string, message: string }[] }} ImportResult */
	/** @typedef {{ name: string, report: string, query: string, location_id: string, employee_id: string, department_id: string, days: number }} ReportView */

	const REPORTS = ['what-who', 'what-departments', 'warranty'];

	const COLUMNS = {
		'what-who': [
			['employee_name', 'assets_employee'],
			['employee_position', 'employees_position'],
			['short_code', 'assets_short_code'],
			['inventory_number', 'assets_inventory_number'],
			['name', 'assets_name'],
			['type', 'assets_type'],
			['status', 'assets_status'],
			['location_name', 'assets_location'],
			['serial_number', 'assets_serial_number'],
			['notes', 'assets_notes']
		],
		'what-departments': [
			['department_name', 'assets_department'],
			['short_code', 'assets_short_code'],
			['inventory_number', 'assets_inventory_number'],
			['name', 'assets_name'],
			['type', 'assets_type'],
			['status', 'assets_status'],
			['location_name', 'assets_location'],
			['employee_name', 'assets_employee'],
			['serial_number', 'assets_serial_number'],
			['notes', 'assets_notes']
		],
		warranty: [
			['short_code', 'assets_short_code'],
			['inventory_number', 'assets_inventory_number'],
			['name', 'assets_name'],
			['type', 'assets_type'],
			['status', 'assets_status'],
			['location_name', 'assets_location'],
			['employee_name', 'assets_employee'],
			['department_name', 'assets_department'],
			['warranty_until', 'assets_warranty_until'],
			['notes', 'assets_notes']
		]
	};

	let activeReport = $state('what-who');
	let rows = $state(/** @type {Record<string, unknown>[]} */ ([]));
	let total = $state(0);
	let loading = $state(false);
	let started = $state(false);
	let error = $state('');

	let locations = $state(/** @type {LocationOption[]} */ ([]));
	let locationsTree = $state(/** @type {LocationNode[]} */ ([]));
	let employees = $state(/** @type {EmployeeOption[]} */ ([]));
	let departments = $state(/** @type {Option[]} */ ([]));
	let selectedCodes = $state(/** @type {string[]} */ ([]));

	let query = $state('');
	let locationId = $state('');
	let employeeId = $state('');
	let departmentId = $state('');
	let days = $state(30);

	let importType = $state('assets');
	let selectedFile = $state(/** @type {File | null} */ (null));
	let importResult = $state(/** @type {ImportResult | null} */ (null));
	let importError = $state('');
	let importLoading = $state(false);
	let savedViews = $state(/** @type {ReportView[]} */ ([]));
	let activeView = $state('');
	let viewModalOpen = $state(false);
	let viewName = $state('');

	const isAdmin = $derived(auth.user?.role === 'admin');
	const selectedLocationScope = $derived(descendantIds(locationsTree, locationId));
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
	const allSelected = $derived(
		rows.length > 0 && selectedCodes.length === rows.length
	);

	const exportParams = $derived.by(() => {
		const params = new URLSearchParams();
		params.set('report', activeReport);
		if (query.trim()) params.set('q', query.trim());
		if (locationId) params.set('location_id', locationId);
		if (employeeId && activeReport === 'what-who') params.set('employee_id', employeeId);
		if (departmentId && activeReport === 'what-who') params.set('department_id', departmentId);
		if (activeReport === 'warranty') params.set('days', String(days));
		if (selectedCodes.length > 0) params.set('short_code', selectedCodes.join(','));
		return params.toString();
	});
	const exportUrl = $derived(`/api/v1/reports/export.xlsx?${exportParams}`);
	const exportCsvUrl = $derived(`/api/v1/reports/export.csv?${exportParams}`);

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
			const [tree, emp, dept] = await Promise.all([
				api('/api/v1/locations/tree'),
				api('/api/v1/employees?per_page=100&sort=full_name&order=asc'),
				api('/api/v1/locations?type=department&per_page=100&is_active=true')
			]);
			/** @type {{ id: string, name: string, depth: number }[]} */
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
			locationsTree = tree.data;
			employees = emp.data
				.filter((/** @type {any} */ e) => e.is_active)
				.map((/** @type {any} */ e) => ({
					id: e.id,
					name: e.full_name,
					department_id: e.department_id ?? null
				}));
			departments = dept.data.map((/** @type {any} */ d) => ({ id: d.id, name: d.name }));
		} catch {
			// options are optional
		}
		await loadReport();
	}

	function loadSavedViews() {
		try {
			const raw = localStorage.getItem('tapiora_report_views');
			const parsed = raw ? JSON.parse(raw) : [];
			savedViews = Array.isArray(parsed) ? parsed.filter((item) => item && typeof item.name === 'string') : [];
		} catch {
			savedViews = [];
		}
	}

	/** @param {string} name */
	async function applySavedView(name) {
		activeView = name;
		const view = savedViews.find((item) => item.name === name);
		if (!view) return;
		activeReport = REPORTS.includes(view.report) ? view.report : 'what-who';
		query = view.query;
		locationId = view.location_id;
		employeeId = view.employee_id;
		departmentId = view.department_id;
		days = view.days || 30;
		await loadReport();
	}

	function saveCurrentView() {
		const name = viewName.trim();
		if (!name) return;
		const view = {
			name,
			report: activeReport,
			query,
			location_id: locationId,
			employee_id: employeeId,
			department_id: departmentId,
			days
		};
		savedViews = [...savedViews.filter((item) => item.name !== name), view];
		localStorage.setItem('tapiora_report_views', JSON.stringify(savedViews));
		activeView = name;
		viewName = '';
		viewModalOpen = false;
	}

	function deleteSavedView() {
		if (!activeView) return;
		savedViews = savedViews.filter((item) => item.name !== activeView);
		localStorage.setItem('tapiora_report_views', JSON.stringify(savedViews));
		activeView = '';
	}

	async function loadReport() {
		loading = true;
		error = '';
		try {
			const params = new URLSearchParams();
			if (query.trim()) params.set('q', query.trim());
			if (locationId) params.set('location_id', locationId);
			if (employeeId && activeReport === 'what-who') params.set('employee_id', employeeId);
			if (departmentId && activeReport === 'what-who') params.set('department_id', departmentId);
			if (activeReport === 'warranty') params.set('days', String(days));
			const payload = await api(`/api/v1/reports/${activeReport}?${params.toString()}`);
			rows = payload.data;
			total = payload.meta.total;
			selectedCodes = [];
		} catch (err) {
			error = err instanceof Error ? err.message : t('common_error');
		} finally {
			loading = false;
		}
	}

	/** @param {Event} [event] */
	async function applyFilters(event) {
		if (event) event.preventDefault();
		await loadReport();
	}

	/** @param {string} report */
	async function selectReport(report) {
		activeReport = report;
		await loadReport();
	}

	async function onLocationChange() {
		const scope = descendantIds(locationsTree, locationId);
		if (
			employeeId &&
			!employees.some(
				(emp) =>
					emp.id === employeeId &&
					(!scope || (emp.department_id !== null && scope.has(emp.department_id)))
			)
		) {
			employeeId = '';
		}
		if (departmentId && !departments.some((dept) => dept.id === departmentId && (!scope || scope.has(dept.id)))) {
			departmentId = '';
		}
		await applyFilters();
	}

	/** @param {string} code */
	function toggleCode(code) {
		if (selectedCodes.includes(code)) {
			selectedCodes = selectedCodes.filter((item) => item !== code);
		} else {
			selectedCodes = [...selectedCodes, code];
		}
	}

	function toggleAll() {
		if (allSelected) {
			selectedCodes = [];
		} else {
			selectedCodes = rows
				.map((row) => String(row.short_code ?? ''))
				.filter((code) => code !== '');
		}
	}

	/** @param {string} report */
	function reportTabLabel(report) {
		const keys = /** @type {Record<string, string>} */ ({
			'what-who': 'reports_what_who',
			'what-departments': 'reports_what_departments',
			warranty: 'reports_warranty'
		});
		// @ts-ignore
		return t(keys[report] ?? 'reports_title');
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

	/**
	 * @param {Record<string, unknown>} row
	 * @param {string} key
	 */
	function displayValue(row, key) {
		const value = row[key];
		if (value === null || value === undefined || value === '') return '—';
		if (key === 'type') return typeLabel(String(value));
		if (key === 'status') return statusLabel(String(value));
		if (key === 'warranty_until') return formatDate(String(value));
		return String(value);
	}

	/** @param {Event} event */
	function onFileChange(event) {
		const input = /** @type {HTMLInputElement} */ (event.currentTarget);
		selectedFile = input.files && input.files[0] ? input.files[0] : null;
		importResult = null;
		importError = '';
	}

	/** @param {boolean} dryRun */
	async function runImport(dryRun) {
		importError = '';
		importResult = null;
		if (!selectedFile) {
			importError = t('reports_file_required');
			return;
		}
		importLoading = true;
		try {
			const text = await selectedFile.text();
			const response = await fetch(`/api/v1/import/${importType}?dry_run=${dryRun}`, {
				method: 'POST',
				credentials: 'same-origin',
				headers: { 'Content-Type': 'text/csv' },
				body: text
			});
			const payload = await response.json();
			if (!response.ok) {
				throw new Error(payload?.error?.message ?? `HTTP ${response.status}`);
			}
			importResult = payload.data;
		} catch (err) {
			importError = err instanceof Error ? err.message : t('common_error');
		} finally {
			importLoading = false;
		}
	}
</script>

<svelte:head>
	<title>{t('reports_title')}</title>
</svelte:head>

<main>
	<div class="card">
		<h1>{t('reports_title')}</h1>

		<div class="actions tab-bar no-print">
			{#each REPORTS as report}
				<button
					class={activeReport === report ? '' : 'button-ghost'}
					type="button"
					onclick={() => selectReport(report)}
				>
					{reportTabLabel(report)}
				</button>
			{/each}
		</div>

		<div class="saved-views-bar no-print">
			<label>
				{t('reports_saved_views')}
				<select value={activeView} onchange={(event) => applySavedView(event.currentTarget.value)}>
					<option value="">—</option>
					{#each savedViews as view (view.name)}
						<option value={view.name}>{view.name}</option>
					{/each}
				</select>
			</label>
			<button class="button-ghost" type="button" onclick={() => (viewModalOpen = true)}>{t('assets_save_view')}</button>
			{#if activeView}
				<button class="button-ghost" type="button" onclick={deleteSavedView}>{t('common_delete')}</button>
			{/if}
		</div>

		<form class="filter-panel no-print" onsubmit={applyFilters}>
			<label class="filter-search">
				{t('assets_search')}
				<input type="search" placeholder={t('assets_search_placeholder')} bind:value={query} />
			</label>
			<label>
				{t('assets_location')}
				<select bind:value={locationId} onchange={onLocationChange}>
					<option value="">{t('assets_all_locations')}</option>
					{#each locations as loc (loc.id)}
						<option value={loc.id}>{'— '.repeat(loc.depth)}{loc.name}</option>
					{/each}
				</select>
			</label>
			{#if activeReport === 'what-who'}
				<label>
					{t('assets_employee')}
					<select bind:value={employeeId} onchange={applyFilters}>
						<option value="">{t('assets_all_employees')}</option>
						{#each filteredEmployees as emp (emp.id)}
							<option value={emp.id}>{emp.name}</option>
						{/each}
					</select>
				</label>
				<label>
					{t('assets_department')}
					<select bind:value={departmentId} onchange={applyFilters}>
						<option value="">{t('assets_all_departments')}</option>
						{#each filteredDepartments as dept (dept.id)}
							<option value={dept.id}>{dept.name}</option>
						{/each}
					</select>
				</label>
			{/if}
			{#if activeReport === 'warranty'}
				<label>
					{t('assets_warranty_until')}
					<select bind:value={days} onchange={applyFilters}>
						<option value={30}>{t('reports_days_30')}</option>
						<option value={60}>{t('reports_days_60')}</option>
						<option value={90}>{t('reports_days_90')}</option>
					</select>
				</label>
			{/if}
			<div class="actions filter-actions">
				<button type="submit">{t('assets_search')}</button>
				<a class="button" href={exportUrl} download>
					{selectedCodes.length > 0
						? `${t('reports_export')} (${selectedCodes.length})`
						: t('reports_export')}
				</a>
				<a class="button button-ghost" href={exportCsvUrl} download>{t('reports_export_csv')}</a>
				<button class="button-ghost" type="button" onclick={() => window.print()}>{t('reports_print')}</button>
			</div>
		</form>

		{#if error}
			<div class="alert alert-error">{error}</div>
		{/if}

		<p class="muted">
			{t('reports_total')}: {total}
			{#if selectedCodes.length > 0}
				· {t('reports_selected')}: {selectedCodes.length}
			{/if}
		</p>

		{#if loading}
			<p class="muted">{t('common_loading')}</p>
		{:else if rows.length === 0}
			<p class="muted">{t('reports_empty')}</p>
		{:else}
			<div class="table-wrap">
				<table class="assets-table reports-table">
					<thead>
						<tr>
							<th class="check-cell">
								<input
									type="checkbox"
									checked={allSelected}
									onchange={toggleAll}
									aria-label={t('reports_selected')}
								/>
							</th>
							{#each COLUMNS[/** @type {keyof typeof COLUMNS} */ (activeReport)] as column}
								<th>{t(/** @type {any} */ (column[1]))}</th>
							{/each}
						</tr>
					</thead>
					<tbody>
						{#each rows as row, index (index)}
							<tr>
								<td class="check-cell">
									<input
										type="checkbox"
										checked={selectedCodes.includes(String(row.short_code ?? ''))}
										onchange={() => toggleCode(String(row.short_code ?? ''))}
										aria-label={String(row.short_code ?? '')}
									/>
								</td>
								{#each COLUMNS[/** @type {keyof typeof COLUMNS} */ (activeReport)] as column}
									<td>
										{#if column[0] === 'short_code'}
											<code>{displayValue(row, column[0])}</code>
										{:else if column[0] === 'type' || column[0] === 'status'}
											<span class="type-badge">{displayValue(row, column[0])}</span>
										{:else}
											{displayValue(row, column[0])}
										{/if}
									</td>
								{/each}
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
		{/if}
	</div>

	{#if isAdmin}
		<div class="card">
			<h2>{t('reports_import_title')}</h2>
			<p class="muted">{t('reports_import_hint')}</p>
			{#if importError}
				<div class="alert alert-error">{importError}</div>
			{/if}
			<div class="filter-panel">
				<label>
					{t('reports_import_type')}
					<select bind:value={importType}>
						<option value="assets">{t('reports_import_assets')}</option>
						<option value="locations">{t('reports_import_locations')}</option>
					</select>
				</label>
				<label class="span-2">
					{t('reports_choose_file')}
					<input type="file" accept=".csv,text/csv" onchange={onFileChange} />
				</label>
				<div class="actions filter-actions">
					<a class="button button-ghost" href={`/api/v1/import/templates/${importType}`} download>{t('reports_import_template')}</a>
					<button type="button" class="button-ghost" disabled={importLoading} onclick={() => runImport(true)}>
						{t('reports_dry_run')}
					</button>
					<button type="button" disabled={importLoading} onclick={() => runImport(false)}>
						{t('reports_import')}
					</button>
				</div>
			</div>
			<p class="muted">{t('reports_import_path_hint')}</p>
			{#if isAdmin}
				<div class="actions">
					<a class="button button-ghost" href="/api/v1/integrations/1c/assets.csv" download>{t('integrations_1c_export')}</a>
				</div>
			{/if}

			{#if importResult}
				<h3>
					{importResult.dry_run ? t('reports_dry_run_result') : t('reports_import_result')}
				</h3>
				<div class="alert alert-info">
					{t('reports_total_rows')}: {importResult.total} · {t('reports_ok')}: {importResult.ok} · {t('reports_errors')}: {importResult.errors}
				</div>
				<div class="table-wrap">
					<table>
						<thead>
							<tr>
								<th>{t('reports_line')}</th>
								<th>{t('reports_status')}</th>
								<th>{t('assets_name')}</th>
								<th>{t('reports_message')}</th>
							</tr>
						</thead>
						<tbody>
							{#each importResult.rows as row (row.line)}
								<tr>
									<td>{row.line}</td>
									<td>{row.status}</td>
									<td>{row.name || '—'}</td>
									<td>{row.message}</td>
								</tr>
							{/each}
						</tbody>
					</table>
				</div>
			{/if}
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
