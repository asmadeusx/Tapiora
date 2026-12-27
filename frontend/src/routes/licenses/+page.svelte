<script>
	import { goto } from '$app/navigation';
	import { api } from '$lib/api.js';
	import { auth } from '$lib/auth.svelte.js';
	import { confirmDialog } from '$lib/confirm.svelte.js';
	import { formatDate } from '$lib/format.js';
	import { t } from '$lib/i18n.svelte.js';
	import { toast } from '$lib/toast.svelte.js';
	import { trapFocus } from '$lib/a11y.js';

	/** @typedef {{ id: string, name: string, vendor: string | null, license_key: string | null, license_type: string, seats: number | null, expires_at: string | null, asset_id: string | null, asset_name: string | null, employee_id: string | null, employee_name: string | null, notes: string | null, is_active: boolean }} License */

	let licenses = $state(/** @type {License[]} */ ([]));
	let assets = $state(/** @type {{ id: string, name: string, short_code: string }[]} */ ([]));
	let employees = $state(/** @type {{ id: string, name: string }[]} */ ([]));
	let query = $state('');
	let expiring = $state('');
	let error = $state('');
	let loading = $state(false);
	let started = $state(false);
	let formOpen = $state(false);
	let editingId = $state(/** @type {string | null} */ (null));
	let saving = $state(false);
	let form = $state({
		name: '',
		vendor: '',
		license_key: '',
		license_type: 'subscription',
		seats: '',
		expires_at: '',
		asset_id: '',
		employee_id: '',
		notes: '',
		is_active: true
	});

	const isAdmin = $derived(auth.user?.role === 'admin');

	$effect(() => {
		if (!auth.loaded) return;
		if (!auth.user) {
			goto('/login', { replaceState: true });
			return;
		}
		if (auth.user.role === 'employee') {
			goto('/assets', { replaceState: true });
			return;
		}
		if (!started) {
			started = true;
			void init();
		}
	});

	async function init() {
		try {
			const [assetsPayload, employeesPayload] = await Promise.all([
				api('/api/v1/assets?per_page=100&sort=name&order=asc', { cacheTtl: 30000 }),
				api('/api/v1/employees?per_page=100&sort=full_name&order=asc', { cacheTtl: 30000 })
			]);
			assets = assetsPayload.data;
			employees = employeesPayload.data.map((/** @type {any} */ e) => ({ id: e.id, name: e.full_name }));
		} catch {
			assets = [];
			employees = [];
		}
		await loadLicenses();
	}

	async function loadLicenses() {
		loading = true;
		error = '';
		try {
			const params = new URLSearchParams({ page: '1', per_page: '100' });
			if (query.trim()) params.set('q', query.trim());
			if (expiring) params.set('expiring_days', expiring);
			const payload = await api(`/api/v1/licenses?${params.toString()}`, { cacheTtl: 10000 });
			licenses = payload.data;
		} catch (err) {
			error = err instanceof Error ? err.message : t('common_error');
		} finally {
			loading = false;
		}
	}

	/** @param {Event} [event] */
	async function applyFilters(event) {
		if (event) event.preventDefault();
		await loadLicenses();
	}

	function openCreate() {
		editingId = null;
		form = { name: '', vendor: '', license_key: '', license_type: 'subscription', seats: '', expires_at: '', asset_id: '', employee_id: '', notes: '', is_active: true };
		formOpen = true;
	}

	/** @param {License} license */
	function openEdit(license) {
		editingId = license.id;
		form = {
			name: license.name,
			vendor: license.vendor ?? '',
			license_key: license.license_key ?? '',
			license_type: license.license_type,
			seats: license.seats === null ? '' : String(license.seats),
			expires_at: license.expires_at ?? '',
			asset_id: license.asset_id ?? '',
			employee_id: license.employee_id ?? '',
			notes: license.notes ?? '',
			is_active: license.is_active
		};
		formOpen = true;
	}

	/** @param {SubmitEvent} event */
	async function saveLicense(event) {
		event.preventDefault();
		if (!form.name.trim()) {
			error = t('common_required');
			return;
		}
		saving = true;
		error = '';
		const body = {
			name: form.name.trim(),
			vendor: form.vendor.trim(),
			license_key: form.license_key.trim(),
			license_type: form.license_type,
			seats: form.seats.trim() === '' ? null : Number(form.seats),
			expires_at: form.expires_at || null,
			asset_id: form.asset_id || null,
			employee_id: form.employee_id || null,
			notes: form.notes.trim(),
			is_active: form.is_active
		};
		try {
			if (editingId) {
				await api(`/api/v1/licenses/${editingId}`, { method: 'PATCH', body });
				toast(t('licenses_updated'));
			} else {
				await api('/api/v1/licenses', { method: 'POST', body });
				toast(t('licenses_created'));
			}
			formOpen = false;
			await loadLicenses();
		} catch (err) {
			error = err instanceof Error ? err.message : t('common_error');
		} finally {
			saving = false;
		}
	}

	/** @param {License} license */
	async function deactivate(license) {
		if (!(await confirmDialog(t('licenses_confirm_deactivate')))) return;
		try {
			await api(`/api/v1/licenses/${license.id}`, { method: 'DELETE' });
			toast(t('licenses_deactivated'));
			await loadLicenses();
		} catch (err) {
			toast(err instanceof Error ? err.message : t('common_error'), 'error');
		}
	}
</script>

<svelte:head><title>{t('licenses_title')}</title></svelte:head>

<main>
	<div class="card">
		<h1>{t('licenses_title')}</h1>
		{#if error}<div class="alert alert-error">{error}</div>{/if}
		<form class="filter-panel" onsubmit={applyFilters}>
			<label class="filter-search">
				{t('assets_search')}
				<input type="search" bind:value={query} />
			</label>
			<label>
				{t('licenses_type')}
				<select bind:value={expiring} onchange={applyFilters}>
					<option value="">{t('licenses_all')}</option>
					<option value="30">{t('licenses_days_30')}</option>
					<option value="60">{t('licenses_days_60')}</option>
					<option value="90">{t('licenses_days_90')}</option>
				</select>
			</label>
			<div class="actions filter-actions">
				<button type="submit">{t('assets_search')}</button>
				{#if isAdmin}
					<button class="button-ghost" type="button" onclick={openCreate}>{t('licenses_add')}</button>
				{/if}
			</div>
		</form>
		{#if loading && licenses.length === 0}
			<p class="muted">{t('common_loading')}</p>
		{:else if licenses.length === 0}
			<p class="muted">{t('licenses_empty')}</p>
		{:else}
			<div class="table-wrap">
				<table class="assets-table">
					<thead>
						<tr>
							<th>{t('licenses_name')}</th>
							<th>{t('licenses_vendor')}</th>
							<th>{t('licenses_type')}</th>
							<th>{t('licenses_seats')}</th>
							<th>{t('licenses_expires')}</th>
							<th>{t('assets_responsible')}</th>
							<th>{t('licenses_active')}</th>
							{#if isAdmin}<th>{t('licenses_actions')}</th>{/if}
						</tr>
					</thead>
					<tbody>
						{#each licenses as license (license.id)}
							<tr>
								<td>{license.name}</td>
								<td>{license.vendor || '—'}</td>
								<td>{license.license_type}</td>
								<td>{license.seats ?? '—'}</td>
								<td>{formatDate(license.expires_at)}</td>
								<td>{license.employee_name || license.asset_name || '—'}</td>
								<td>{license.is_active ? '✓' : '—'}</td>
								{#if isAdmin}
									<td>
										<div class="actions">
											<button class="button-ghost" type="button" onclick={() => openEdit(license)}>{t('assets_edit')}</button>
											{#if license.is_active}
												<button class="button-ghost" type="button" onclick={() => deactivate(license)}>{t('users_deactivate')}</button>
											{/if}
										</div>
									</td>
								{/if}
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
		{/if}
	</div>

	{#if formOpen && isAdmin}
		<div class="modal-backdrop" role="presentation">
			<div class="modal-card glass" role="dialog" aria-modal="true" tabindex="-1" use:trapFocus>
				<button class="modal-close" type="button" aria-label={t('common_cancel')} onclick={() => (formOpen = false)}>
					<svg width="14" height="14" viewBox="0 0 14 14" aria-hidden="true"><path d="M2 2l10 10M12 2L2 12" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" /></svg>
				</button>
				<h2>{editingId ? t('licenses_edit_title') : t('licenses_create_title')}</h2>
				<form onsubmit={saveLicense}>
					<div class="form-grid">
						<label>{t('licenses_name')}<input type="text" bind:value={form.name} required /></label>
						<label>{t('licenses_vendor')}<input type="text" bind:value={form.vendor} /></label>
						<label>{t('licenses_key')}<input type="text" bind:value={form.license_key} /></label>
						<label>
							{t('licenses_type')}
							<select bind:value={form.license_type}>
								<option value="subscription">{t('licenses_type_subscription')}</option>
								<option value="perpetual">{t('licenses_type_perpetual')}</option>
								<option value="other">{t('licenses_type_other')}</option>
							</select>
						</label>
						<label>{t('licenses_seats')}<input type="number" min="0" bind:value={form.seats} /></label>
						<label>{t('licenses_expires')}<input type="date" bind:value={form.expires_at} /></label>
						<label>
							{t('licenses_asset')}
							<select bind:value={form.asset_id}>
								<option value="">{t('assets_none')}</option>
								{#each assets as asset (asset.id)}
									<option value={asset.id}>{asset.short_code} — {asset.name}</option>
								{/each}
							</select>
						</label>
						<label>
							{t('licenses_employee')}
							<select bind:value={form.employee_id}>
								<option value="">{t('assets_none')}</option>
								{#each employees as emp (emp.id)}
									<option value={emp.id}>{emp.name}</option>
								{/each}
							</select>
						</label>
					</div>
					<label>{t('licenses_notes')}<textarea rows="2" bind:value={form.notes}></textarea></label>
					<div class="actions">
						<button type="submit" disabled={saving}>{t('common_save')}</button>
						<button class="button-ghost" type="button" onclick={() => (formOpen = false)}>{t('common_cancel')}</button>
					</div>
				</form>
			</div>
		</div>
	{/if}
</main>
