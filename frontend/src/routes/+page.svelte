<script>
	import { goto } from '$app/navigation';
	import { api } from '$lib/api.js';
	import { auth } from '$lib/auth.svelte.js';
	import { formatDate, formatDateTime } from '$lib/format.js';
	import { t } from '$lib/i18n.svelte.js';

	/** @typedef {{ total_assets: number, in_use: number, storage: number, repair: number, written_off: number, unassigned: number, warranty_30: number, warranty_60: number, warranty_90: number, employees: number, locations: number }} Summary */
	/** @typedef {{ id: string, parent_id: string | null, type: string, name: string, code: string | null, asset_count: number, children: LocationNode[] }} LocationNode */
	/** @typedef {{ id: string, short_code: string, name: string, status: string, location_name: string, employee_name: string | null, department_name: string | null, warranty_until: string | null }} Brief */
	/** @typedef {{ id: string, asset_id: string, asset_short_code: string, asset_name: string, event_type: string, actor_name: string | null, created_at: string }} EventItem */
	/** @typedef {{ summary: Summary, location_tree: LocationNode[], recent_events: EventItem[], attention: { repair: Brief[], unassigned: Brief[], warranty: Brief[] } }} DashboardData */

	let data = $state(/** @type {DashboardData | null} */ (null));
	let loading = $state(true);
	let error = $state('');
	let started = $state(false);

	const isAdmin = $derived(auth.user?.role === 'admin');
	const isDetailed = $derived((auth.user?.dashboard_mode ?? 'minimal') === 'detailed');
	const summary = $derived(data?.summary ?? null);

	const locationRows = $derived.by(() => {
		/** @type {{ node: LocationNode, depth: number }[]} */
		const out = [];
		/** @param {LocationNode[]} nodes @param {number} depth */
		const walk = (nodes, depth) => {
			for (const node of nodes) {
				out.push({ node, depth });
				walk(node.children ?? [], depth + 1);
			}
		};
		walk(data?.location_tree ?? [], 0);
		return out;
	});

	const kpiCards = $derived.by(() => {
		if (!summary) return [];
		const base = [
			{ key: 'total', label: 'dashboard_total_assets', value: summary.total_assets },
			{ key: 'in_use', label: 'dashboard_in_use', value: summary.in_use },
			{ key: 'storage', label: 'dashboard_storage', value: summary.storage },
			{ key: 'repair', label: 'dashboard_repair', value: summary.repair },
			{ key: 'written_off', label: 'dashboard_written_off', value: summary.written_off },
			{ key: 'unassigned', label: 'dashboard_unassigned', value: summary.unassigned, href: '/assets' }
		];
		if (!isDetailed) return base;
		return [
			...base,
			{ key: 'w30', label: 'dashboard_warranty_30', value: summary.warranty_30 },
			{ key: 'w60', label: 'dashboard_warranty_60', value: summary.warranty_60 },
			{ key: 'w90', label: 'dashboard_warranty_90', value: summary.warranty_90 }
		];
	});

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
			void loadDashboard();
		}
	});

	async function loadDashboard() {
		loading = true;
		error = '';
		try {
			const payload = await api('/api/v1/dashboard');
			data = payload.data;
		} catch (err) {
			error = err instanceof Error ? err.message : t('common_error');
		} finally {
			loading = false;
		}
	}

	/** @param {string} eventType */
	function eventLabel(eventType) {
		// @ts-ignore
		return t(`event_${eventType}`);
	}

	/** @param {string} type */
	function locTypeLabel(type) {
		// @ts-ignore
		return t(`loc_type_${type}`);
	}
</script>

<svelte:head>
	<title>Tapiora</title>
</svelte:head>

<main>
	{#if auth.user}
		<div class="card dashboard-hero">
			<div class="detail-head">
				<div>
					<h1>{t('home_title')}</h1>
					<p>
						{t('dashboard_greeting')}:
						<strong>{auth.user.full_name || auth.user.email}</strong>
						<span class="muted">({auth.user.email})</span>
					</p>
				</div>
				<div class="actions">
					{#if isAdmin}
						<a class="button" href="/assets?new=1">{t('dashboard_add_asset')}</a>
					{/if}
					<a class="button button-ghost" href="/labels">{t('nav_labels')}</a>
					<a class="button button-ghost" href="/reports">{t('nav_reports')}</a>
				</div>
			</div>
		</div>

		{#if error}
			<div class="alert alert-error">{error}</div>
		{/if}

		{#if loading && !data}
			<div class="card"><p class="muted">{t('common_loading')}</p></div>
		{:else if data && summary}
			<div class={isDetailed ? 'kpi-grid detailed' : 'kpi-grid'}>
				{#each kpiCards as card (card.key)}
					<div class="card kpi-card">
						<span class="kpi-label">{t(/** @type {any} */ (card.label))}</span>
						<strong class="kpi-value">{card.value}</strong>
					</div>
				{/each}
			</div>

			<div class="dashboard-tiles">
				<a class="card tile" href="/assets">
					<span class="tile-icon">▣</span>
					<span class="tile-title">{t('dashboard_assets')}</span>
					<span class="tile-hint">{t('dashboard_assets_hint')} · {summary.total_assets}</span>
				</a>
				<a class="card tile" href="/employees">
					<span class="tile-icon">◉</span>
					<span class="tile-title">{t('nav_employees')}</span>
					<span class="tile-hint">{t('dashboard_employees_hint')} · {summary.employees}</span>
				</a>
				<a class="card tile" href="/locations">
					<span class="tile-icon">⌂</span>
					<span class="tile-title">{t('nav_locations')}</span>
					<span class="tile-hint">{t('dashboard_locations_hint')} · {summary.locations}</span>
				</a>
				<a class="card tile" href="/labels">
					<span class="tile-icon">▦</span>
					<span class="tile-title">{t('nav_labels')}</span>
					<span class="tile-hint">{t('dashboard_labels_hint')}</span>
				</a>
				<a class="card tile" href="/reports">
					<span class="tile-icon">◫</span>
					<span class="tile-title">{t('nav_reports')}</span>
					<span class="tile-hint">{t('dashboard_reports_hint')}</span>
				</a>
				<a class="card tile" href="/profile">
					<span class="tile-icon">⚙</span>
					<span class="tile-title">{t('nav_profile')}</span>
					<span class="tile-hint">{t('dashboard_profile_hint')}</span>
				</a>
				{#if isAdmin}
					<a class="card tile" href="/admin/users">
						<span class="tile-icon">☰</span>
						<span class="tile-title">{t('nav_users')}</span>
						<span class="tile-hint">{t('dashboard_users_hint')}</span>
					</a>
				{/if}
			</div>

			{#if isDetailed}
				<div class="dashboard-columns">
					<div class="card dashboard-tree-card">
						<h2>{t('dashboard_location_tree')}</h2>
						{#if locationRows.length === 0}
							<p class="muted">{t('dashboard_empty')}</p>
						{:else}
							<div class="location-overview">
								{#each locationRows as item (item.node.id)}
									<a
										class="location-row"
										style="padding-left: {0.55 + item.depth * 1.1}rem"
										href={`/assets?location_id=${item.node.id}`}
									>
										<span class="tree-branch">{item.depth > 0 ? '└ ' : ''}</span>
										<span class="location-name">{item.node.name}</span>
										<span class="type-badge type-{item.node.type}">{locTypeLabel(item.node.type)}</span>
										<span class="location-count">{item.node.asset_count}</span>
									</a>
								{/each}
							</div>
						{/if}
					</div>

					<div class="card dashboard-attention-card">
						<h2>{t('dashboard_attention')}</h2>

						<div class="attention-section">
							<h3>{t('dashboard_repair')} · {data.attention.repair.length}</h3>
							{#if data.attention.repair.length === 0}
								<p class="muted">{t('dashboard_empty')}</p>
							{:else}
								<div class="attention-list">
									{#each data.attention.repair as item (item.id)}
										<a class="attention-item" href={`/assets/${item.id}`}>
											<code>{item.short_code}</code>
											<span>{item.name}</span>
											<span class="muted">· {item.location_name}</span>
										</a>
									{/each}
								</div>
							{/if}
						</div>

						<div class="attention-section">
							<h3>{t('dashboard_unassigned')} · {data.attention.unassigned.length}</h3>
							{#if data.attention.unassigned.length === 0}
								<p class="muted">{t('dashboard_empty')}</p>
							{:else}
								<div class="attention-list">
									{#each data.attention.unassigned as item (item.id)}
										<a class="attention-item" href={`/assets/${item.id}`}>
											<code>{item.short_code}</code>
											<span>{item.name}</span>
											<span class="muted">· {item.location_name}</span>
										</a>
									{/each}
								</div>
							{/if}
						</div>

						<div class="attention-section">
							<h3>{t('reports_warranty')} · {data.attention.warranty.length}</h3>
							{#if data.attention.warranty.length === 0}
								<p class="muted">{t('dashboard_empty')}</p>
							{:else}
								<div class="attention-list">
									{#each data.attention.warranty as item (item.id)}
										<a class="attention-item" href={`/assets/${item.id}`}>
											<code>{item.short_code}</code>
											<span>{item.name}</span>
											<span class="muted">· {formatDate(item.warranty_until)}</span>
										</a>
									{/each}
								</div>
							{/if}
						</div>
					</div>
				</div>

				<div class="card dashboard-events-card">
					<h2>{t('dashboard_recent_events')}</h2>
					{#if data.recent_events.length === 0}
						<p class="muted">{t('dashboard_empty')}</p>
					{:else}
						<div class="timeline">
							{#each data.recent_events as event (event.id)}
								<div class="timeline-item">
									<span class="type-badge">{eventLabel(event.event_type)}</span>
									<a href={`/assets/${event.asset_id}`}>
										<code>{event.asset_short_code}</code> {event.asset_name}
									</a>
									<span class="muted">{formatDateTime(event.created_at)}</span>
									{#if event.actor_name}
										<span class="muted">· {event.actor_name}</span>
									{/if}
								</div>
							{/each}
						</div>
					{/if}
				</div>
			{/if}
		{/if}
	{:else}
		<div class="card narrow"><p class="muted">{t('common_loading')}</p></div>
	{/if}
</main>
