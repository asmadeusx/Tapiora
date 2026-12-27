<script>
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { api } from '$lib/api.js';
	import { auth } from '$lib/auth.svelte.js';
	import Attachments from '$lib/Attachments.svelte';
	import { trapFocus } from '$lib/a11y.js';
	import { confirmDialog } from '$lib/confirm.svelte.js';
	import { formatDate, formatDateTime } from '$lib/format.js';
	import { t } from '$lib/i18n.svelte.js';
	import { toast } from '$lib/toast.svelte.js';

	/** @typedef {{ id: string, short_code: string, inventory_number: string | null, serial_number: string | null, name: string, type: string, manufacturer: string | null, model: string | null, status: string, location_id: string, location_name: string, employee_id: string | null, employee_name: string | null, department_id: string | null, department_name: string | null, attrs: Record<string, unknown>, purchase_date: string | null, warranty_until: string | null, cost: number | null, cost_currency: string, notes: string | null }} Asset */
	/** @typedef {{ id: string, full_name: string, department_id: string | null }} EmployeeOption */
	/** @typedef {{ id: string, type: string, name: string, is_active: boolean, children: LocationNode[] }} LocationNode */
	/** @typedef {{ id: string, event_type: string, actor_name: string | null, created_at: string }} HistoryEvent */
	/** @typedef {{ id: string, employee_name: string | null, department_name: string | null, location_name: string | null, assigned_at: string, returned_at: string | null, reason: string | null }} Assignment */

	let asset = $state(/** @type {Asset | null} */ (null));
	let events = $state(/** @type {HistoryEvent[]} */ ([]));
	let assignments = $state(/** @type {Assignment[]} */ ([]));
	let locationsTree = $state(/** @type {LocationNode[]} */ ([]));
	let employees = $state(/** @type {EmployeeOption[]} */ ([]));
	let loading = $state(true);
	let error = $state('');
	let started = $state(false);

	let actionOpen = $state(false);
	let actionType = $state('');
	let actionEmployee = $state('');
	let actionDepartment = $state('');
	let actionLocation = $state('');
	let actionReason = $state('');
	let actionError = $state('');
	let actionSubmitting = $state(false);

	const isAdmin = $derived(auth.user?.role === 'admin');
	const locationOptions = $derived.by(() => {
		/** @type {{ id: string, name: string, depth: number }[]} */
		const out = [];
		/** @param {LocationNode[]} nodes @param {number} depth */
		const walk = (nodes, depth) => {
			for (const node of nodes) {
				if (node.is_active) out.push({ id: node.id, name: node.name, depth });
				walk(node.children ?? [], depth + 1);
			}
		};
		walk(locationsTree, 0);
		return out;
	});
	const departmentOptions = $derived(
		locationOptions.length > 0
			? flattenDepartments(locationsTree)
			: []
	);

	/** @param {LocationNode[]} nodes */
	function flattenDepartments(nodes) {
		/** @type {{ id: string, name: string }[]} */
		const out = [];
		for (const node of nodes) {
			if (node.type === 'department' && node.is_active) out.push({ id: node.id, name: node.name });
			out.push(...flattenDepartments(node.children ?? []));
		}
		return out;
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

	/** @param {string} eventType */
	function eventLabel(eventType) {
		// @ts-ignore
		return t(`event_${eventType}`);
	}

	function actionTitle() {
		const map = /** @type {Record<string, string>} */ ({
			assign: 'action_assign',
			'assign-department': 'action_assign_department',
			return: 'action_return',
			repair: 'action_repair',
			'repair-return': 'action_repair_return',
			'write-off': 'action_write_off',
			move: 'action_move'
		});
		// @ts-ignore
		return t(map[actionType] ?? 'action_submit');
	}

	/** @param {KeyboardEvent} event */
	function handleKeydown(event) {
		if (actionOpen && event.key === 'Escape') actionOpen = false;
	}

	$effect(() => {
		if (!auth.loaded) return;
		if (!auth.user) {
			goto(`/login?next=${encodeURIComponent(page.url.pathname)}`, { replaceState: true });
			return;
		}
		if (!started) {
			started = true;
			void loadAll();
		}
	});

	async function loadAll() {
		loading = true;
		error = '';
		try {
			const [assetPayload, historyPayload, treePayload, employeesPayload] = await Promise.all([
				api(`/api/v1/assets/${page.params.id}`),
				api(`/api/v1/assets/${page.params.id}/history`),
				api('/api/v1/locations/tree'),
				api('/api/v1/employees?per_page=100&sort=full_name&order=asc')
			]);
			asset = assetPayload.data;
			events = historyPayload.data.events;
			assignments = historyPayload.data.assignments;
			locationsTree = treePayload.data;
			employees = employeesPayload.data
				.filter((/** @type {any} */ e) => e.is_active)
				.map((/** @type {any} */ e) => ({
					id: e.id,
					full_name: e.full_name,
					department_id: e.department_id
				}));
		} catch (err) {
			error = err instanceof Error ? err.message : t('common_error');
		} finally {
			loading = false;
		}
	}

	async function loadHistory() {
		if (!asset) return;
		try {
			const payload = await api(`/api/v1/assets/${asset.id}/history`);
			events = payload.data.events;
			assignments = payload.data.assignments;
		} catch {
			// keep previous history
		}
	}

	/** @param {string} type */
	function openAction(type) {
		actionType = type;
		actionEmployee = '';
		actionDepartment = '';
		actionLocation = '';
		actionReason = '';
		actionError = '';
		actionOpen = true;
		if (type === 'assign-department' && asset) {
			if (asset.department_id) {
				actionDepartment = asset.department_id;
			} else if (asset.employee_id) {
				const emp = employees.find((item) => item.id === asset?.employee_id);
				actionDepartment = emp?.department_id ?? '';
			}
		}
	}

	/** @param {SubmitEvent} event */
	async function submitAction(event) {
		event.preventDefault();
		if (!asset) return;
		actionError = '';
		if (actionType === 'assign' && !actionEmployee) {
			actionError = t('common_required');
			return;
		}
		if (actionType === 'assign-department' && !actionDepartment) {
			actionError = t('common_required');
			return;
		}
		if (actionType === 'move' && !actionLocation) {
			actionError = t('common_required');
			return;
		}
		if (actionType === 'write-off' && !(await confirmDialog(t('action_write_off'), t('common_confirm')))) {
			return;
		}
		const reason = actionReason.trim();
		/** @type {Record<string, unknown>} */
		const body = { reason };
		if (actionType === 'assign') {
			body.employee_id = actionEmployee;
			body.location_id = actionLocation || null;
		} else if (actionType === 'assign-department') {
			body.department_id = actionDepartment;
			body.location_id = actionLocation || null;
		} else if (actionType === 'return' || actionType === 'repair-return') {
			body.location_id = actionLocation || null;
		} else if (actionType === 'move') {
			body.location_id = actionLocation;
		}
		actionSubmitting = true;
		try {
			const payload = await api(`/api/v1/assets/${asset.id}/actions/${actionType}`, {
				method: 'POST',
				body
			});
			asset = payload.data;
			actionOpen = false;
			toast(t('action_done'));
			await loadHistory();
		} catch (err) {
			actionError = err instanceof Error ? err.message : t('common_error');
		} finally {
			actionSubmitting = false;
		}
	}
</script>

<svelte:head>
	<title>{asset ? asset.name : t('assets_card_title')} — Tapiora</title>
</svelte:head>

<main class="asset-detail-page">
	<div class="card">
		<p class="no-print">
			<a href="/assets">{t('assets_back')}</a>
			{#if asset && auth.user?.role !== 'employee'}
				· <a href={`/labels?asset=${asset.id}`}>{t('nav_labels')}</a>
				· <a href={`/print/asset/${asset.id}`}>{t('print_documents')}</a>
			{/if}
			· <button class="button-ghost print-inline" type="button" onclick={() => window.print()}>
				{t('assets_print')}
			</button>
		</p>
		{#if loading}
			<p class="muted">{t('common_loading')}</p>
		{:else if error || !asset}
			<div class="alert alert-error">{error || t('assets_not_found')}</div>
		{:else}
			<div class="detail-head">
				<div>
					<h1>{asset.name}</h1>
					<div class="selected-card-head">
						<code>{asset.short_code}</code>
						<span class="type-badge">{typeLabel(asset.type)}</span>
						<span class="type-badge">{statusLabel(asset.status)}</span>
					</div>
				</div>
				<div class="asset-card-qr">
					<img src={`/api/v1/assets/${asset.id}/qr.png`} alt={asset.short_code} loading="lazy" />
				</div>
			</div>

			{#if isAdmin}
				{#if asset.status === 'written_off'}
					<div class="alert alert-info">{t('action_written_off_terminal')}</div>
				{:else}
					<div class="actions action-bar">
						<button type="button" onclick={() => openAction('assign')}>{t('action_assign')}</button>
						<button class="button-ghost" type="button" onclick={() => openAction('assign-department')}>
							{t('action_assign_department')}
						</button>
						<button class="button-ghost" type="button" onclick={() => openAction('return')}>
							{t('action_return')}
						</button>
						{#if asset.status === 'repair'}
							<button class="button-ghost" type="button" onclick={() => openAction('repair-return')}>
								{t('action_repair_return')}
							</button>
						{:else}
							<button class="button-ghost" type="button" onclick={() => openAction('repair')}>
								{t('action_repair')}
							</button>
						{/if}
						<button class="button-ghost" type="button" onclick={() => openAction('move')}>
							{t('action_move')}
						</button>
						<button class="button-ghost" type="button" onclick={() => openAction('write-off')}>
							{t('action_write_off')}
						</button>
					</div>
				{/if}
			{/if}

			<div class="detail-grid">
				<div><span class="muted">{t('assets_inventory_number')}:</span> {asset.inventory_number || '—'}</div>
				<div><span class="muted">{t('assets_serial_number')}:</span> {asset.serial_number || '—'}</div>
				<div><span class="muted">{t('assets_location')}:</span> {asset.location_name}</div>
				<div><span class="muted">{t('assets_employee')}:</span> {asset.employee_name || '—'}</div>
				<div><span class="muted">{t('assets_department')}:</span> {asset.department_name || '—'}</div>
				<div><span class="muted">{t('assets_manufacturer')}:</span> {asset.manufacturer || '—'}</div>
				<div><span class="muted">{t('assets_model')}:</span> {asset.model || '—'}</div>
				<div><span class="muted">{t('assets_purchase_date')}:</span> {formatDate(asset.purchase_date)}</div>
				<div><span class="muted">{t('assets_warranty_until')}:</span> {formatDate(asset.warranty_until)}</div>
				<div>
					<span class="muted">{t('assets_cost')}:</span>
					{asset.cost === null ? '—' : asset.cost.toFixed(2)} {asset.cost_currency}
				</div>
			</div>
			{#if asset.notes}
				<p><span class="muted">{t('assets_notes')}:</span> {asset.notes}</p>
			{/if}
			{#if Object.keys(asset.attrs ?? {}).length > 0}
				<pre>{JSON.stringify(asset.attrs, null, 2)}</pre>
			{/if}
		{/if}
	</div>

	{#if asset && !loading}
		<div class="card attachments-card">
			<Attachments kind="asset" entityId={asset.id} canEdit={isAdmin} />
		</div>
	{/if}

	{#if asset && !loading}
		<div class="card">
			<h2>{t('history_title')}</h2>
			{#if events.length === 0 && assignments.length === 0}
				<p class="muted">{t('history_empty')}</p>
			{:else}
				<h3>{t('history_events')}</h3>
				<div class="timeline">
					{#each events as event (event.id)}
						<div class="timeline-item">
							<span class="type-badge">{eventLabel(event.event_type)}</span>
							<span class="muted">{formatDateTime(event.created_at)}</span>
							{#if event.actor_name}
								<span class="muted">· {t('history_actor')}: {event.actor_name}</span>
							{/if}
						</div>
					{/each}
				</div>
				<h3>{t('history_assignments')}</h3>
				<div class="table-wrap">
					<table>
						<thead>
							<tr>
								<th>{t('assets_responsible')}</th>
								<th>{t('assets_location')}</th>
								<th>{t('history_assigned_at')}</th>
								<th>{t('history_returned_at')}</th>
								<th>{t('history_reason')}</th>
							</tr>
						</thead>
						<tbody>
							{#each assignments as item (item.id)}
								<tr>
									<td>{item.employee_name || item.department_name || '—'}</td>
									<td>{item.location_name || '—'}</td>
									<td>{formatDateTime(item.assigned_at)}</td>
									<td>{item.returned_at ? formatDateTime(item.returned_at) : t('history_active')}</td>
									<td>{item.reason || '—'}</td>
								</tr>
							{/each}
						</tbody>
					</table>
				</div>
			{/if}
		</div>
	{/if}

	{#if actionOpen && isAdmin && asset}
		<div class="modal-backdrop" role="presentation">
			<div
				class="modal-card glass"
				role="dialog"
				aria-modal="true"
				tabindex="-1"
				aria-label={actionTitle()}
				use:trapFocus
			>
				<button class="modal-close" type="button" aria-label={t('action_cancel')} onclick={() => (actionOpen = false)}>
					<svg width="14" height="14" viewBox="0 0 14 14" aria-hidden="true">
						<path d="M2 2l10 10M12 2L2 12" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" />
					</svg>
				</button>
				<h2>{actionTitle()}</h2>
				<div class="selected-card">
					<div class="selected-card-head">
						<code>{asset.short_code}</code>
						<strong>{asset.name}</strong>
					</div>
					<div class="muted">{asset.location_name}</div>
				</div>
				{#if actionError}
					<div class="alert alert-error">{actionError}</div>
				{/if}
				<form onsubmit={submitAction}>
					{#if actionType === 'assign'}
						<label>
							{t('assets_employee')}
							<select bind:value={actionEmployee} required>
								<option value="">{t('assets_none')}</option>
								{#each employees as emp (emp.id)}
									<option value={emp.id}>{emp.full_name}</option>
								{/each}
							</select>
						</label>
					{/if}
					{#if actionType === 'assign-department'}
						<label>
							{t('assets_department')}
							<select bind:value={actionDepartment} required>
								<option value="">{t('assets_none')}</option>
								{#each departmentOptions as dept (dept.id)}
									<option value={dept.id}>{dept.name}</option>
								{/each}
							</select>
						</label>
					{/if}
					{#if ['assign', 'assign-department', 'return', 'repair-return', 'move'].includes(actionType)}
						<label>
							{t('assets_location')}
							<select bind:value={actionLocation} required={actionType === 'move'}>
								{#if actionType !== 'move'}
									<option value="">
										{actionType === 'assign'
											? t('action_location_auto')
											: actionType === 'repair-return'
												? t('action_location_previous')
												: t('action_location_optional')}
									</option>
								{:else}
									<option value="">{t('assets_none')}</option>
								{/if}
								{#each locationOptions as loc (loc.id)}
									<option value={loc.id}>{'— '.repeat(loc.depth)}{loc.name}</option>
								{/each}
							</select>
						</label>
					{/if}
					<label>
						{t('action_reason')}
						<textarea rows="2" bind:value={actionReason}></textarea>
					</label>
					<div class="actions">
						<button type="submit" disabled={actionSubmitting}>{t('action_submit')}</button>
						<button class="button-ghost" type="button" onclick={() => (actionOpen = false)}>
							{t('action_cancel')}
						</button>
					</div>
				</form>
			</div>
		</div>
	{/if}
</main>

<svelte:window onkeydown={handleKeydown} />
