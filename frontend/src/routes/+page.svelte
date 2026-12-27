<script>
	import { onDestroy } from 'svelte';
	import { goto } from '$app/navigation';
	import { apiSWR } from '$lib/api.js';
	import { auth } from '$lib/auth.svelte.js';
	import { formatCurrency, formatDate, formatDateTime, formatNumber } from '$lib/format.js';
	import { t, ui } from '$lib/i18n.svelte.js';

	/** @typedef {{ total_assets: number, in_use: number, storage: number, repair: number, written_off: number, unassigned: number, warranty_30: number, warranty_60: number, warranty_90: number, employees: number, locations: number, licenses: number, licenses_expiring_30: number }} Summary */
	/** @typedef {{ id: string, parent_id: string | null, type: string, name: string, code: string | null, asset_count: number, children: LocationNode[] }} LocationNode */
	/** @typedef {{ id: string, short_code: string, name: string, status: string, location_name: string, employee_name: string | null, department_name: string | null, warranty_until: string | null }} Brief */
	/** @typedef {{ id: string, asset_id: string, asset_short_code: string, asset_name: string, event_type: string, actor_name: string | null, created_at: string }} EventItem */
	/** @typedef {{ summary: Summary, by_type: { type: string, count: number }[], costs_by_currency: { currency: string, total: number, count: number }[], top_departments: { department_name: string, count: number }[], warranty_by_month: { month: string, count: number }[], location_tree: LocationNode[], recent_events: EventItem[], attention: { repair: Brief[], unassigned: Brief[], warranty: Brief[] } }} DashboardData */

	let data = $state(/** @type {DashboardData | null} */ (null));
	let loading = $state(true);
	let error = $state('');
	let started = $state(false);
	/** @type {AbortController | null} */
	let loadController = null;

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
			{ key: 'w90', label: 'dashboard_warranty_90', value: summary.warranty_90 },
			{ key: 'licenses', label: 'dashboard_licenses', value: summary.licenses, href: '/licenses' },
			{ key: 'licenses_expiring', label: 'dashboard_licenses_expiring', value: summary.licenses_expiring_30, href: '/licenses' }
		];
	});

	const statusChart = $derived.by(() => {
		if (!summary) return [];
		return [
			{ key: 'in_use', label: 'dashboard_in_use', value: summary.in_use },
			{ key: 'storage', label: 'dashboard_storage', value: summary.storage },
			{ key: 'repair', label: 'dashboard_repair', value: summary.repair },
			{ key: 'written_off', label: 'dashboard_written_off', value: summary.written_off }
		];
	});

	const maxTypeCount = $derived(Math.max(1, ...(data?.by_type ?? []).map((item) => item.count)));
	const maxDepartmentCount = $derived(Math.max(1, ...(data?.top_departments ?? []).map((item) => item.count)));
	const maxWarrantyCount = $derived(Math.max(1, ...(data?.warranty_by_month ?? []).map((item) => item.count)));
	const maxStatusCount = $derived(Math.max(1, ...statusChart.map((item) => item.value)));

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
		loadController?.abort();
		loadController = new AbortController();
		try {
			await apiSWR(
				'/api/v1/dashboard',
				(payload) => {
					data = /** @type {DashboardData} */ (/** @type {any} */ (payload).data);
					loading = false;
				},
				{ cacheTtl: 15000, signal: loadController.signal }
			);
		} catch (err) {
			if (!(err instanceof DOMException && err.name === 'AbortError')) {
				error = err instanceof Error ? err.message : t('common_error');
			}
		} finally {
			loading = false;
		}
	}

	onDestroy(() => loadController?.abort());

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

	/** @param {string} type */
	function assetTypeLabel(type) {
		// @ts-ignore
		return t(`asset_type_${type}`);
	}

	/** @param {string} month */
	function monthLabel(month) {
		const [year, m] = month.split('-').map(Number);
		if (!year || !m) return month;
		return new Intl.DateTimeFormat(ui.language === 'en' ? 'en-US' : 'ru-RU', { month: 'short' }).format(new Date(year, m - 1, 1));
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

			<div class="chart-grid">
				<div class="card chart-card">
					<h2>{t('dashboard_status_breakdown')}</h2>
					<div class="chart-bars">
						{#each statusChart as item (item.key)}
							<div class="chart-row">
								<span class="chart-label">{t(/** @type {any} */ (item.label))}</span>
								<div class="chart-track"><span class={`chart-fill status-${item.key}`} style={`width: ${(item.value / maxStatusCount) * 100}%`}></span></div>
								<strong class="chart-value">{formatNumber(item.value)}</strong>
							</div>
						{/each}
					</div>
				</div>

				<div class="card chart-card">
					<h2>{t('dashboard_by_type')}</h2>
					{#if data.by_type.length === 0}
						<p class="muted">{t('dashboard_empty')}</p>
					{:else}
						<div class="chart-bars">
							{#each data.by_type as item (item.type)}
								<div class="chart-row">
									<span class="chart-label">{assetTypeLabel(item.type)}</span>
									<div class="chart-track"><span class="chart-fill" style={`width: ${(item.count / maxTypeCount) * 100}%`}></span></div>
									<strong class="chart-value">{formatNumber(item.count)}</strong>
								</div>
							{/each}
						</div>
					{/if}
				</div>

				<div class="card chart-card">
					<h2>{t('dashboard_costs')}</h2>
					{#if data.costs_by_currency.length === 0}
						<p class="muted">{t('dashboard_empty')}</p>
					{:else}
						<div class="cost-chips">
							{#each data.costs_by_currency as item (item.currency)}
								<div class="cost-chip">
									<span class="muted">{item.currency} · {formatNumber(item.count)}</span>
									<strong>{formatCurrency(item.total, item.currency)}</strong>
								</div>
							{/each}
						</div>
					{/if}
				</div>

				<div class="card chart-card">
					<h2>{t('dashboard_top_departments')}</h2>
					{#if data.top_departments.length === 0}
						<p class="muted">{t('dashboard_empty')}</p>
					{:else}
						<div class="chart-bars">
							{#each data.top_departments as item (item.department_name)}
								<div class="chart-row">
									<span class="chart-label">{item.department_name}</span>
									<div class="chart-track"><span class="chart-fill alt" style={`width: ${(item.count / maxDepartmentCount) * 100}%`}></span></div>
									<strong class="chart-value">{formatNumber(item.count)}</strong>
								</div>
							{/each}
						</div>
					{/if}
				</div>

				<div class="card chart-card">
					<h2>{t('dashboard_warranty_trend')}</h2>
					<div class="chart-columns">
						{#each data.warranty_by_month as item (item.month)}
							<div class="chart-col">
								<span class="chart-col-value">{formatNumber(item.count)}</span>
								<div class="chart-col-track"><span class="chart-col-fill" style={`height: ${(item.count / maxWarrantyCount) * 100}%`}></span></div>
								<span class="chart-col-label">{monthLabel(item.month)}</span>
							</div>
						{/each}
					</div>
				</div>

				<div class="card chart-card">
					<h2>{t('dashboard_licenses')}</h2>
					<div class="cost-chips">
						<div class="cost-chip">
							<span class="muted">{t('dashboard_licenses')}</span>
							<strong>{formatNumber(data.summary.licenses)}</strong>
						</div>
						<div class="cost-chip warning">
							<span class="muted">{t('dashboard_licenses_expiring')}</span>
							<strong>{formatNumber(data.summary.licenses_expiring_30)}</strong>
						</div>
					</div>
				</div>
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
