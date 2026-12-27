<script>
	import { goto } from '$app/navigation';
	import { api } from '$lib/api.js';
	import { auth } from '$lib/auth.svelte.js';
	import { formatDate } from '$lib/format.js';
	import { t } from '$lib/i18n.svelte.js';
	import { descendantIds } from '$lib/locations.js';

	/** @typedef {{ id: string, name: string, type: string, is_active: boolean, children: LocationNode[] }} LocationNode */
	/** @typedef {{ id: string, name: string }} Option */
	/** @typedef {{ id: string, name: string, department_id: string | null }} EmployeeOption */
	/** @typedef {{ id: string, name: string, depth: number }} LocationOption */
	/** @typedef {{ dry_run: boolean, total: number, ok: number, errors: number, rows: { line: number, status: string, name?: string, message: string }[] }} ImportResult */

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

	const exportUrl = $derived.by(() => {
		const params = new URLSearchParams();
		params.set('report', activeReport);
		if (query.trim()) params.set('q', query.trim());
		if (locationId) params.set('location_id', locationId);
		if (employeeId && activeReport === 'what-who') params.set('employee_id', employeeId);
		if (departmentId && activeReport === 'what-who') params.set('department_id', departmentId);
		if (activeReport === 'warranty') params.set('days', String(days));
		if (selectedCodes.length > 0) params.set('short_code', selectedCodes.join(','));
		return `/api/v1/reports/export.xlsx?${params.toString()}`;
	});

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

		<div class="actions tab-bar">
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

		<form class="filter-panel" onsubmit={applyFilters}>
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
					<button type="button" class="button-ghost" disabled={importLoading} onclick={() => runImport(true)}>
						{t('reports_dry_run')}
					</button>
					<button type="button" disabled={importLoading} onclick={() => runImport(false)}>
						{t('reports_import')}
					</button>
				</div>
			</div>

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
</main>
