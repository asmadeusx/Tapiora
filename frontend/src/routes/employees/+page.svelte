<script>
	import { goto } from '$app/navigation';
	import { api } from '$lib/api.js';
	import { auth } from '$lib/auth.svelte.js';
	import { trapFocus } from '$lib/a11y.js';
	import { confirmDialog } from '$lib/confirm.svelte.js';
	import { t } from '$lib/i18n.svelte.js';
	import { toast } from '$lib/toast.svelte.js';

	/** @typedef {{ id: string, full_name: string, position: string | null, department_id: string | null, department_name: string | null, tab_number: string | null, email: string | null, phone: string | null, is_active: boolean, updated_at: string }} Employee */
	/** @typedef {{ id: string, name: string }} Department */

	let employees = $state(/** @type {Employee[]} */ ([]));
	let departments = $state(/** @type {Department[]} */ ([]));
	let meta = $state({ page: 1, per_page: 50, total: 0 });
	let loading = $state(false);
	let error = $state('');
	let started = $state(false);

	let query = $state('');
	let appliedQuery = $state('');
	let pageNum = $state(1);
	let perPage = $state(50);
	let sort = $state('full_name');
	let order = $state('asc');

	let formOpen = $state(false);
	let editingId = $state(/** @type {string | null} */ (null));
	let saving = $state(false);
	let form = $state({
		full_name: '',
		position: '',
		department_id: '',
		tab_number: '',
		email: '',
		phone: '',
		is_active: true
	});

	const isAdmin = $derived(auth.user?.role === 'admin');
	const editingEmployee = $derived(
		editingId ? (employees.find((employee) => employee.id === editingId) ?? null) : null
	);

	/** @param {KeyboardEvent} event */
	function handleKeydown(event) {
		if (formOpen && event.key === 'Escape') {
			closeForm();
		}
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
			const payload = await api('/api/v1/locations?type=department&per_page=100&is_active=true');
			departments = payload.data;
		} catch {
			departments = [];
		}
		await loadEmployees();
	}

	async function loadEmployees() {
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
			const payload = await api(`/api/v1/employees?${params.toString()}`);
			employees = payload.data;
			meta = payload.meta;
			if (employees.length === 0 && meta.total > 0 && meta.page > 1) {
				pageNum = Math.max(1, Math.ceil(meta.total / perPage));
				await loadEmployees();
			}
		} catch (err) {
			error = err instanceof Error ? err.message : t('common_error');
		} finally {
			loading = false;
		}
	}

	/** @param {SubmitEvent} event */
	async function applySearch(event) {
		event.preventDefault();
		appliedQuery = query.trim();
		pageNum = 1;
		await loadEmployees();
	}

	async function changePerPage() {
		pageNum = 1;
		await loadEmployees();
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
		await loadEmployees();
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
		await loadEmployees();
	}

	function openCreate() {
		editingId = null;
		form = {
			full_name: '',
			position: '',
			department_id: '',
			tab_number: '',
			email: '',
			phone: '',
			is_active: true
		};
		error = '';
		formOpen = true;
	}

	/** @param {Employee} employee */
	function openEdit(employee) {
		editingId = employee.id;
		form = {
			full_name: employee.full_name,
			position: employee.position ?? '',
			department_id: employee.department_id ?? '',
			tab_number: employee.tab_number ?? '',
			email: employee.email ?? '',
			phone: employee.phone ?? '',
			is_active: employee.is_active
		};
		error = '';
		formOpen = true;
	}

	function closeForm() {
		formOpen = false;
	}

	/** @param {SubmitEvent} event */
	async function saveEmployee(event) {
		event.preventDefault();
		error = '';
		if (!form.full_name.trim()) {
			error = t('common_required');
			return;
		}
		saving = true;
		const body = {
			full_name: form.full_name.trim(),
			position: form.position.trim(),
			department_id: form.department_id || null,
			tab_number: form.tab_number.trim(),
			email: form.email.trim(),
			phone: form.phone.trim(),
			is_active: form.is_active
		};
		try {
			if (editingId) {
				await api(`/api/v1/employees/${editingId}`, { method: 'PATCH', body });
				toast(t('employees_updated'));
			} else {
				await api('/api/v1/employees', { method: 'POST', body });
				toast(t('employees_created'));
			}
			formOpen = false;
			await loadEmployees();
		} catch (err) {
			error = err instanceof Error ? err.message : t('common_error');
		} finally {
			saving = false;
		}
	}

	/** @param {Employee} employee */
	async function deactivate(employee) {
		if (!(await confirmDialog(t('employees_confirm_deactivate')))) return;
		error = '';
		try {
			await api(`/api/v1/employees/${employee.id}`, { method: 'DELETE' });
			toast(t('employees_deactivated'));
			await loadEmployees();
		} catch (err) {
			error = err instanceof Error ? err.message : t('common_error');
		}
	}

	/** @param {Employee} employee */
	async function activate(employee) {
		error = '';
		try {
			await api(`/api/v1/employees/${employee.id}`, {
				method: 'PATCH',
				body: { is_active: true }
			});
			toast(t('employees_updated'));
			await loadEmployees();
		} catch (err) {
			error = err instanceof Error ? err.message : t('common_error');
		}
	}
</script>

<svelte:head>
	<title>{t('employees_title')}</title>
</svelte:head>

<main>
	<div class="card">
		<h1>{t('employees_title')}</h1>

		{#if error}
			<div class="alert alert-error">{error}</div>
		{/if}

		<form onsubmit={applySearch}>
			<div class="toolbar">
				<label class="toolbar-search">
					{t('employees_search')}
					<input type="search" placeholder={t('employees_search_placeholder')} bind:value={query} />
				</label>
				<label class="toolbar-perpage">
					{t('employees_total')}: {meta.total}
					<select bind:value={perPage} onchange={changePerPage} aria-label="per page">
						<option value={25}>25</option>
						<option value={50}>50</option>
						<option value={100}>100</option>
					</select>
				</label>
				<div class="actions toolbar-actions">
					<button type="submit">{t('employees_search')}</button>
					{#if isAdmin}
						<button class="button-ghost" type="button" onclick={openCreate}>
							{t('employees_add')}
						</button>
					{/if}
				</div>
			</div>
		</form>

		{#if loading && employees.length === 0}
			<p class="muted">{t('common_loading')}</p>
		{:else if employees.length === 0}
			<p class="muted">{t('employees_empty')}</p>
		{:else}
			<div class="table-wrap">
				<table class="employees-table">
					<thead>
						<tr>
							<th><button class="th-btn" type="button" onclick={() => toggleSort('full_name')}>{t('common_full_name')}{arrow('full_name')}</button></th>
							<th><button class="th-btn" type="button" onclick={() => toggleSort('position')}>{t('employees_position')}{arrow('position')}</button></th>
							<th><button class="th-btn" type="button" onclick={() => toggleSort('department')}>{t('employees_department')}{arrow('department')}</button></th>
							<th><button class="th-btn" type="button" onclick={() => toggleSort('tab_number')}>{t('employees_tab_number')}{arrow('tab_number')}</button></th>
							<th><button class="th-btn" type="button" onclick={() => toggleSort('email')}>{t('common_email')}{arrow('email')}</button></th>
							<th><button class="th-btn" type="button" onclick={() => toggleSort('phone')}>{t('employees_phone')}{arrow('phone')}</button></th>
							<th><button class="th-btn" type="button" onclick={() => toggleSort('is_active')}>{t('employees_active')}{arrow('is_active')}</button></th>
							{#if isAdmin}
								<th>{t('employees_actions')}</th>
							{/if}
						</tr>
					</thead>
					<tbody>
						{#each employees as employee (employee.id)}
							<tr>
								<td>{employee.full_name}</td>
								<td>{employee.position || '—'}</td>
								<td>{employee.department_name || '—'}</td>
								<td>{employee.tab_number || '—'}</td>
								<td>{employee.email || '—'}</td>
								<td>{employee.phone || '—'}</td>
								<td>{employee.is_active ? '✓' : '—'}</td>
								{#if isAdmin}
									<td>
										<div class="actions">
											<button class="button-ghost" type="button" onclick={() => openEdit(employee)}>
												{t('employees_edit')}
											</button>
											{#if employee.is_active}
												<button class="button-ghost" type="button" onclick={() => deactivate(employee)}>
													{t('employees_deactivate')}
												</button>
											{:else}
												<button class="button-ghost" type="button" onclick={() => activate(employee)}>
													{t('employees_activate')}
												</button>
											{/if}
										</div>
									</td>
								{/if}
							</tr>
						{/each}
					</tbody>
				</table>
			</div>

			<div class="pager">
				<button class="button-ghost" type="button" onclick={() => goPage(meta.page - 1)} disabled={meta.page <= 1}>
					{t('employees_prev')}
				</button>
				<span class="muted">{meta.page} / {Math.max(1, Math.ceil(meta.total / perPage))}</span>
				<button
					class="button-ghost"
					type="button"
					onclick={() => goPage(meta.page + 1)}
					disabled={meta.page >= Math.max(1, Math.ceil(meta.total / perPage))}
				>
					{t('employees_next')}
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
				aria-label={editingId ? t('employees_edit_title') : t('employees_create_title')}
				use:trapFocus
			>
				<button class="modal-close" type="button" aria-label={t('common_cancel')} onclick={closeForm}>
					<svg width="14" height="14" viewBox="0 0 14 14" aria-hidden="true">
						<path d="M2 2l10 10M12 2L2 12" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" />
					</svg>
				</button>
				<h2>{editingId ? t('employees_edit_title') : t('employees_create_title')}</h2>

				{#if editingEmployee}
					<div class="selected-card">
						<div class="selected-card-head">
							<strong>{editingEmployee.full_name}</strong>
							<span class="muted">· {editingEmployee.is_active ? t('employees_active') : t('locations_inactive')}</span>
						</div>
						<div class="muted">{t('employees_position')}: {editingEmployee.position || '—'}</div>
						<div class="muted">{t('employees_department')}: {editingEmployee.department_name || '—'}</div>
						{#if editingEmployee.tab_number}
							<div class="muted">{t('employees_tab_number')}: {editingEmployee.tab_number}</div>
						{/if}
						{#if editingEmployee.email}
							<div class="muted">{t('common_email')}: {editingEmployee.email}</div>
						{/if}
						{#if editingEmployee.phone}
							<div class="muted">{t('employees_phone')}: {editingEmployee.phone}</div>
						{/if}
					</div>
				{/if}

				{#if error}
					<div class="alert alert-error">{error}</div>
				{/if}

				<form onsubmit={saveEmployee}>
					<div class="form-grid">
						<label>
							{t('common_full_name')}
							<input type="text" bind:value={form.full_name} required />
						</label>
						<label>
							{t('employees_position')}
							<input type="text" bind:value={form.position} />
						</label>
						<label>
							{t('employees_department')}
							<select bind:value={form.department_id}>
								<option value="">{t('employees_none')}</option>
								{#each departments as department (department.id)}
									<option value={department.id}>{department.name}</option>
								{/each}
							</select>
						</label>
						<label>
							{t('employees_tab_number')}
							<input type="text" bind:value={form.tab_number} />
						</label>
						<label>
							{t('common_email')}
							<input type="email" bind:value={form.email} />
						</label>
						<label>
							{t('employees_phone')}
							<input type="tel" bind:value={form.phone} />
						</label>
					</div>
					{#if editingId}
						<label class="checkbox-row">
							<input type="checkbox" bind:checked={form.is_active} />
							{t('employees_active')}
						</label>
					{/if}
					<div class="actions">
						<button type="submit" disabled={saving}>{t('employees_save')}</button>
						<button class="button-ghost" type="button" onclick={closeForm}>
							{t('employees_cancel')}
						</button>
					</div>
				</form>
			</div>
		</div>
	{/if}
</main>

<svelte:window onkeydown={handleKeydown} />
