<script>
	import { goto } from '$app/navigation';
	import { api } from '$lib/api.js';
	import { auth } from '$lib/auth.svelte.js';
	import Attachments from '$lib/Attachments.svelte';
	import { trapFocus } from '$lib/a11y.js';
	import { formatAttrs, parseAttrs } from '$lib/attrs.js';
	import { confirmDialog } from '$lib/confirm.svelte.js';
	import { t } from '$lib/i18n.svelte.js';
	import { toast } from '$lib/toast.svelte.js';

	/**
	 * @typedef {{ id: string, parent_id: string | null, type: string, name: string, code: string | null, attrs: unknown, notes: string | null, is_active: boolean, children: LocationNode[] }} LocationNode
	 */

	const TYPE_KEYS = {
		holding: 'loc_type_holding',
		legal_entity: 'loc_type_legal_entity',
		office: 'loc_type_office',
		room: 'loc_type_room',
		department: 'loc_type_department',
		workplace: 'loc_type_workplace',
		warehouse: 'loc_type_warehouse',
		rack: 'loc_type_rack',
		common: 'loc_type_common',
		repair: 'loc_type_repair'
	};

	let tree = $state(/** @type {LocationNode[]} */ ([]));
	let loading = $state(false);
	let started = $state(false);
	let error = $state('');

	let formOpen = $state(false);
	let moveOnly = $state(false);
	let attachmentsNode = $state(/** @type {LocationNode | null} */ (null));
	let editingId = $state(/** @type {string | null} */ (null));
	let saving = $state(false);
	let form = $state({
		type: 'department',
		name: '',
		code: '',
		parent_id: '',
		notes: '',
		attrs: '',
		is_active: true
	});

	const isAdmin = $derived(auth.user?.role === 'admin');

	const flat = $derived.by(() => {
		/** @type {{ node: LocationNode, depth: number }[]} */
		const out = [];
		/** @param {LocationNode[]} nodes @param {number} depth */
		const walk = (nodes, depth) => {
			for (const node of nodes) {
				out.push({ node, depth });
				walk(node.children ?? [], depth + 1);
			}
		};
		walk(tree, 0);
		return out;
	});

	const parentOptions = $derived.by(() => {
		if (!editingId) return flat;
		const excluded = new Set();
		/** @param {LocationNode} node */
		const collect = (node) => {
			excluded.add(node.id);
			for (const child of node.children ?? []) collect(child);
		};
		/** @param {LocationNode[]} nodes */
		const find = (nodes) => {
			for (const node of nodes) {
				if (node.id === editingId) {
					collect(node);
					return true;
				}
				if (find(node.children ?? [])) return true;
			}
			return false;
		};
		find(tree);
		return flat.filter((item) => !excluded.has(item.node.id));
	});

	const editingNode = $derived(
		editingId ? (flat.find((item) => item.node.id === editingId)?.node ?? null) : null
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
			void loadTree();
		}
	});

	async function loadTree() {
		loading = true;
		error = '';
		try {
			const payload = await api('/api/v1/locations/tree');
			tree = payload.data;
		} catch (err) {
			error = err instanceof Error ? err.message : t('common_error');
		} finally {
			loading = false;
		}
	}

	/** @param {string} type */
	function typeLabel(type) {
		// @ts-ignore
		return t(TYPE_KEYS[type] ?? 'locations_type');
	}

	function openCreate() {
		editingId = null;
		moveOnly = false;
		form = {
			type: 'department',
			name: '',
			code: '',
			parent_id: '',
			notes: '',
			attrs: '',
			is_active: true
		};
		error = '';
		formOpen = true;
	}

	/** @param {LocationNode} node */
	function openEdit(node) {
		editingId = node.id;
		moveOnly = false;
		form = {
			type: node.type,
			name: node.name,
			code: node.code ?? '',
			parent_id: node.parent_id ?? '',
			notes: node.notes ?? '',
			attrs: formatAttrs(node.attrs),
			is_active: node.is_active
		};
		error = '';
		formOpen = true;
	}

	/** @param {LocationNode} node */
	function openMove(node) {
		editingId = node.id;
		moveOnly = true;
		form = {
			type: node.type,
			name: node.name,
			code: node.code ?? '',
			parent_id: node.parent_id ?? '',
			notes: node.notes ?? '',
			attrs: formatAttrs(node.attrs),
			is_active: node.is_active
		};
		error = '';
		formOpen = true;
	}

	function closeForm() {
		formOpen = false;
	}

	/** @param {SubmitEvent} event */
	async function saveLocation(event) {
		event.preventDefault();
		error = '';
		saving = true;
		try {
			const attrs = parseAttrs(form.attrs);
			if (attrs === null) {
				error = t('assets_invalid_json');
				saving = false;
				return;
			}
			if (moveOnly && editingId) {
				await api(`/api/v1/locations/${editingId}/move`, {
					method: 'POST',
					body: { parent_id: form.parent_id || null }
				});
				toast(t('locations_moved'));
			} else if (editingId) {
				await api(`/api/v1/locations/${editingId}`, {
					method: 'PATCH',
					body: {
						parent_id: form.parent_id || null,
						type: form.type,
						name: form.name.trim(),
						code: form.code.trim(),
						notes: form.notes.trim(),
						attrs,
						is_active: form.is_active
					}
				});
				toast(t('locations_updated'));
			} else {
				await api('/api/v1/locations', {
					method: 'POST',
					body: {
						parent_id: form.parent_id || null,
						type: form.type,
						name: form.name.trim(),
						code: form.code.trim(),
						notes: form.notes.trim(),
						attrs
					}
				});
				toast(t('locations_created'));
			}
			formOpen = false;
			await loadTree();
		} catch (err) {
			error = err instanceof Error ? err.message : t('common_error');
		} finally {
			saving = false;
		}
	}

	/** @param {LocationNode} node */
	async function deactivate(node) {
		if (!(await confirmDialog(t('locations_confirm_deactivate')))) return;
		error = '';
		try {
			await api(`/api/v1/locations/${node.id}`, { method: 'DELETE' });
			toast(t('locations_deactivated'));
			await loadTree();
		} catch (err) {
			error = err instanceof Error ? err.message : t('common_error');
		}
	}

	/** @param {LocationNode} node */
	async function activate(node) {
		error = '';
		try {
			await api(`/api/v1/locations/${node.id}`, {
				method: 'PATCH',
				body: { is_active: true }
			});
			toast(t('locations_updated'));
			await loadTree();
		} catch (err) {
			error = err instanceof Error ? err.message : t('common_error');
		}
	}
</script>

<svelte:head>
	<title>{t('locations_title')}</title>
</svelte:head>

<main>
	<div class="card">
		<h1>{t('locations_title')}</h1>

		{#if error}
			<div class="alert alert-error">{error}</div>
		{/if}

		<div class="actions no-print">
			{#if auth.user?.role !== 'employee'}
				<button class="button-ghost" type="button" onclick={() => window.print()}>{t('reports_print')}</button>
			{/if}
			{#if isAdmin}
				<button type="button" onclick={openCreate}>{t('locations_add')}</button>
			{/if}
		</div>

		{#if loading && tree.length === 0}
			<p class="muted">{t('common_loading')}</p>
		{:else if flat.length === 0}
			<p class="muted">{t('locations_empty')}</p>
		{:else}
			<div class="table-wrap">
				<table>
					<thead>
						<tr>
							<th>{t('locations_name')}</th>
							<th>{t('locations_type')}</th>
							<th>{t('locations_code')}</th>
							<th>{t('locations_notes')}</th>
							<th>{t('locations_attrs')}</th>
							<th>{t('locations_active')}</th>
							<th>{t('locations_actions')}</th>
						</tr>
					</thead>
					<tbody>
						{#each flat as item (item.node.id)}
							<tr class={item.node.is_active ? '' : 'inactive-row'}>
								<td style="padding-left: {0.45 + item.depth * 1.25}rem">
									<span class="tree-branch">{item.depth > 0 ? '└ ' : ''}</span>{item.node.name}
								</td>
								<td>
									<span class="type-badge type-{item.node.type}">{typeLabel(item.node.type)}</span>
								</td>
								<td>{item.node.code || '—'}</td>
								<td>{item.node.notes || '—'}</td>
								<td>{#if formatAttrs(item.node.attrs)}<code class="attrs-cell">{formatAttrs(item.node.attrs)}</code>{:else}—{/if}</td>
								<td>{item.node.is_active ? '✓' : '—'}</td>
								<td>
									<div class="actions">
										<button class="button-ghost" type="button" onclick={() => (attachmentsNode = item.node)}>
											{t('attachments_title')}
										</button>
										{#if isAdmin}
											<button class="button-ghost" type="button" onclick={() => openEdit(item.node)}>
												{t('employees_edit')}
											</button>
											<button class="button-ghost" type="button" onclick={() => openMove(item.node)}>
												{t('locations_move')}
											</button>
											{#if item.node.is_active}
												<button class="button-ghost" type="button" onclick={() => deactivate(item.node)}>
													{t('locations_deactivate')}
												</button>
											{:else}
												<button class="button-ghost" type="button" onclick={() => activate(item.node)}>
													{t('locations_activate')}
												</button>
											{/if}
										{/if}
									</div>
								</td>
							</tr>
						{/each}
					</tbody>
				</table>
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
				aria-label={moveOnly ? t('locations_move_title') : editingId ? t('locations_edit_title') : t('locations_create_title')}
				use:trapFocus
			>
				<button class="modal-close" type="button" aria-label={t('common_cancel')} onclick={closeForm}>
					<svg width="14" height="14" viewBox="0 0 14 14" aria-hidden="true">
						<path d="M2 2l10 10M12 2L2 12" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" />
					</svg>
				</button>
				<h2>{moveOnly ? t('locations_move_title') : editingId ? t('locations_edit_title') : t('locations_create_title')}</h2>

				{#if editingNode}
					<div class="selected-card">
						<div class="selected-card-head">
							<span class="type-badge type-{editingNode.type}">{typeLabel(editingNode.type)}</span>
							<strong>{editingNode.name}</strong>
							{#if !editingNode.is_active}
								<span class="muted">· {t('locations_inactive')}</span>
							{/if}
						</div>
						{#if editingNode.code}
							<div class="muted">{t('locations_code')}: {editingNode.code}</div>
						{/if}
						{#if editingNode.notes}
							<div class="muted">{t('locations_notes')}: {editingNode.notes}</div>
						{/if}
					</div>
				{/if}

				{#if moveOnly}
					<p class="muted">{t('locations_move_hint')}</p>
				{/if}

				{#if error}
					<div class="alert alert-error">{error}</div>
				{/if}

				<form onsubmit={saveLocation}>
					{#if !moveOnly}
						<div class="form-grid">
							<label>
								{t('locations_type')}
								<select bind:value={form.type}>
									{#each Object.keys(TYPE_KEYS) as type}
										<option value={type}>{typeLabel(type)}</option>
									{/each}
								</select>
							</label>
							<label>
								{t('locations_name')}
								<input type="text" bind:value={form.name} required />
							</label>
							<label>
								{t('locations_code')}
								<input type="text" bind:value={form.code} />
							</label>
							<label>
								{t('locations_notes')}
								<input type="text" bind:value={form.notes} />
							</label>
						</div>
						<label>
							{t('locations_attrs')}
							<textarea rows="3" placeholder={t('assets_attrs_hint')} bind:value={form.attrs}></textarea>
						</label>
					{/if}
					<label>
						{t('locations_parent')}
						<select bind:value={form.parent_id}>
							<option value="">{t('locations_root')}</option>
							{#each parentOptions as item (item.node.id)}
								<option value={item.node.id}>
									{'— '.repeat(item.depth)}{item.node.name}
								</option>
							{/each}
						</select>
					</label>
					{#if editingId && !moveOnly}
						<label class="checkbox-row">
							<input type="checkbox" bind:checked={form.is_active} />
							{t('locations_active')}
						</label>
					{/if}
					<div class="actions">
						<button type="submit" disabled={saving}>{t('locations_save')}</button>
						<button class="button-ghost" type="button" onclick={closeForm}>
							{t('locations_cancel')}
						</button>
					</div>
				</form>
			</div>
		</div>
	{/if}

	{#if attachmentsNode}
		<div class="modal-backdrop" role="presentation">
			<div class="modal-card glass" role="dialog" aria-modal="true" tabindex="-1" aria-label={t('attachments_title')} use:trapFocus>
				<button class="modal-close" type="button" aria-label={t('common_cancel')} onclick={() => (attachmentsNode = null)}>
					<svg width="14" height="14" viewBox="0 0 14 14" aria-hidden="true">
						<path d="M2 2l10 10M12 2L2 12" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" />
					</svg>
				</button>
				<h2>{attachmentsNode.name}</h2>
				<Attachments kind="location" entityId={attachmentsNode.id} canEdit={isAdmin} />
			</div>
		</div>
	{/if}
</main>

<svelte:window onkeydown={handleKeydown} />
