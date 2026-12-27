<script>
	import { goto } from '$app/navigation';
	import { api } from '$lib/api.js';
	import { auth } from '$lib/auth.svelte.js';
	import { t } from '$lib/i18n.svelte.js';

	/** @typedef {{ id: string, email: string, full_name: string | null, role: string, employee_id?: string | null, employee_name?: string | null, is_active: boolean }} UserRow */
	/** @typedef {{ id: string, name: string }} EmployeeOption */

	let users = $state(/** @type {UserRow[]} */ ([]));
	let employees = $state(/** @type {EmployeeOption[]} */ ([]));
	let loadError = $state('');
	let actionInfo = $state('');
	let actionError = $state('');
	let tempPassword = $state('');
	let requested = $state(false);

	let newEmail = $state('');
	let newPassword = $state('');
	let newFullName = $state('');
	let newRole = $state('readonly');
	let newEmployeeId = $state('');
	let creating = $state(false);

	$effect(() => {
		if (!auth.loaded) return;
		if (!auth.user) {
			goto('/login', { replaceState: true });
			return;
		}
		if (auth.user.role !== 'admin') {
			goto('/', { replaceState: true });
			return;
		}
		if (!requested) {
			requested = true;
			void loadUsers();
		}
	});

	async function loadUsers() {
		loadError = '';
		try {
			const [payload, employeesPayload] = await Promise.all([
				api('/api/v1/users'),
				api('/api/v1/employees?per_page=100&sort=full_name&order=asc')
			]);
			users = payload.data;
			employees = employeesPayload.data
				.filter((/** @type {any} */ emp) => emp.is_active)
				.map((/** @type {any} */ emp) => ({ id: emp.id, name: emp.full_name }));
		} catch (err) {
			loadError = err instanceof Error ? err.message : t('common_error');
		}
	}

	/** @param {string} role */
	function roleLabel(role) {
		if (role === 'admin') return t('role_admin');
		if (role === 'employee') return t('role_employee');
		return t('role_readonly');
	}

	/** @param {SubmitEvent} event */
	async function createUser(event) {
		event.preventDefault();
		actionError = '';
		actionInfo = '';
		if (newRole === 'employee' && !newEmployeeId) {
			actionError = t('common_required');
			return;
		}
		creating = true;
		try {
			await api('/api/v1/users', {
				method: 'POST',
				body: {
					email: newEmail.trim(),
					password: newPassword,
					full_name: newFullName.trim(),
					role: newRole,
					employee_id: newRole === 'employee' ? newEmployeeId : null
				}
			});
			newEmail = '';
			newPassword = '';
			newFullName = '';
			newRole = 'readonly';
			newEmployeeId = '';
			actionInfo = t('users_created');
			await loadUsers();
		} catch (err) {
			actionError = err instanceof Error ? err.message : t('common_error');
		} finally {
			creating = false;
		}
	}

	/** @param {UserRow} user */
	async function resetTemp(user) {
		actionError = '';
		actionInfo = '';
		tempPassword = '';
		try {
			const payload = await api(`/api/v1/users/${user.id}/reset-password`, { method: 'POST' });
			tempPassword = payload.data.temporary_password;
		} catch (err) {
			actionError = err instanceof Error ? err.message : t('common_error');
		}
	}

	/** @param {UserRow} user */
	async function toggleActive(user) {
		actionError = '';
		actionInfo = '';
		try {
			await api(`/api/v1/users/${user.id}`, {
				method: 'PATCH',
				body: { is_active: !user.is_active }
			});
			await loadUsers();
		} catch (err) {
			actionError = err instanceof Error ? err.message : t('common_error');
		}
	}
</script>

<svelte:head>
	<title>{t('users_title')}</title>
</svelte:head>

<main>
	<div class="card">
		<h1>{t('users_title')}</h1>
		{#if loadError}
			<div class="alert alert-error">{loadError}</div>
		{/if}
		{#if actionError}
			<div class="alert alert-error">{actionError}</div>
		{/if}
		{#if actionInfo}
			<div class="alert alert-success">{actionInfo}</div>
		{/if}
		{#if tempPassword}
			<div class="alert alert-info">
				{t('users_temp_password')} <code>{tempPassword}</code>
			</div>
		{/if}

		<div class="table-wrap">
			<table>
				<thead>
					<tr>
						<th>{t('common_email')}</th>
						<th>{t('common_full_name')}</th>
						<th>{t('users_role')}</th>
						<th>{t('users_active')}</th>
						<th></th>
					</tr>
				</thead>
				<tbody>
					{#each users as user (user.id)}
						<tr>
							<td>{user.email}</td>
							<td>{user.full_name || '—'}</td>
							<td>
								{roleLabel(user.role)}
								{#if user.role === 'employee' && user.employee_name}
									<div class="muted">{user.employee_name}</div>
								{/if}
							</td>
							<td>{user.is_active ? '✓' : '—'}</td>
							<td>
								<div class="actions">
									<button class="button-ghost" type="button" onclick={() => resetTemp(user)}>
										{t('users_reset_temp')}
									</button>
									{#if user.id !== auth.user?.id}
										<button class="button-ghost" type="button" onclick={() => toggleActive(user)}>
											{user.is_active ? t('users_deactivate') : t('users_activate')}
										</button>
									{/if}
								</div>
							</td>
						</tr>
					{/each}
				</tbody>
			</table>
		</div>
	</div>

	<div class="card">
		<h2>{t('users_create')}</h2>
		<form onsubmit={createUser}>
			<label>
				{t('common_email')}
				<input type="email" bind:value={newEmail} required />
			</label>
			<label>
				{t('common_full_name')}
				<input type="text" bind:value={newFullName} />
			</label>
			<label>
				{t('common_password')}
				<input type="password" autocomplete="new-password" bind:value={newPassword} required />
			</label>
			<label>
				{t('users_role')}
				<select bind:value={newRole}>
					<option value="readonly">{t('role_readonly')}</option>
					<option value="employee">{t('role_employee')}</option>
					<option value="admin">{t('role_admin')}</option>
				</select>
			</label>
			{#if newRole === 'employee'}
				<label>
					{t('users_employee')}
					<select bind:value={newEmployeeId} required>
						<option value="">{t('assets_none')}</option>
						{#each employees as emp (emp.id)}
							<option value={emp.id}>{emp.name}</option>
						{/each}
					</select>
				</label>
			{/if}
			<div class="actions">
				<button type="submit" disabled={creating}>{t('users_create')}</button>
			</div>
		</form>
	</div>
</main>
