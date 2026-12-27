<script>
	import { goto } from '$app/navigation';
	import { api } from '$lib/api.js';
	import { auth } from '$lib/auth.svelte.js';
	import { formatDateTime, formatNumber } from '$lib/format.js';
	import { t } from '$lib/i18n.svelte.js';

	/** @typedef {{ version: string, uptime_seconds: number, started_at: number, database: Record<string, any>, backup: Record<string, any>, sentry_configured: boolean, http: Record<string, any>, recent_errors: { id: string, request_id: string, method: string, path: string, status: number, created_at: string }[] }} Health */

	let health = $state(/** @type {Health | null} */ (null));
	let loading = $state(true);
	let error = $state('');
	let started = $state(false);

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
		if (!started) {
			started = true;
			void load();
		}
	});

	async function load() {
		loading = true;
		error = '';
		try {
			const payload = await api('/api/v1/system/health', { force: true });
			health = payload.data;
		} catch (err) {
			error = err instanceof Error ? err.message : t('common_error');
		} finally {
			loading = false;
		}
	}

	/** @param {number} seconds */
	function formatUptime(seconds) {
		const days = Math.floor(seconds / 86400);
		const hours = Math.floor((seconds % 86400) / 3600);
		const minutes = Math.floor((seconds % 3600) / 60);
		return `${days}${t('health_days_short')} ${hours}${t('health_hours_short')} ${minutes}${t('health_minutes_short')}`;
	}

	/** @param {number} bytes */
	function formatBytes(bytes) {
		if (!Number.isFinite(bytes)) return '—';
		if (bytes < 1024) return `${bytes} B`;
		if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
		if (bytes < 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
		return `${(bytes / (1024 * 1024 * 1024)).toFixed(2)} GB`;
	}

	/** @param {number | null | undefined} age */
	function formatAge(age) {
		if (age === null || age === undefined) return '—';
		return formatUptime(Math.max(0, age));
	}
</script>

<svelte:head>
	<title>{t('nav_health')}</title>
</svelte:head>

<main>
	<div class="card">
		<div class="detail-head">
			<div>
				<h1>{t('health_title')}</h1>
				<p class="muted">{t('health_hint')}</p>
			</div>
			<div class="actions">
				<button class="button-ghost" type="button" onclick={load} disabled={loading}>{t('health_refresh')}</button>
				<a class="button button-ghost" href="/metrics" target="_blank" rel="noopener">Prometheus /metrics</a>
			</div>
		</div>

		{#if error}<div class="alert alert-error">{error}</div>{/if}

		{#if loading && !health}
			<p class="muted">{t('common_loading')}</p>
		{:else if health}
			<div class="kpi-grid health-kpis">
				<div class="card kpi-card">
					<span class="kpi-label">{t('health_version')}</span>
					<strong class="kpi-value">v{health.version}</strong>
				</div>
				<div class="card kpi-card">
					<span class="kpi-label">{t('health_uptime')}</span>
					<strong class="health-value">{formatUptime(health.uptime_seconds)}</strong>
				</div>
				<div class="card kpi-card">
					<span class="kpi-label">{t('health_db_size')}</span>
					<strong class="health-value">{formatBytes(health.database.size_bytes)}</strong>
				</div>
				<div class="card kpi-card">
					<span class="kpi-label">{t('health_requests')}</span>
					<strong class="health-value">{formatNumber(health.http.requests_total ?? 0)}</strong>
				</div>
				<div class="card kpi-card">
					<span class="kpi-label">{t('health_errors_24h')}</span>
					<strong class="health-value">{formatNumber(health.database.errors_24h ?? 0)}</strong>
				</div>
				<div class="card kpi-card">
					<span class="kpi-label">Sentry</span>
					<strong class="health-value">{health.sentry_configured ? '✓' : '—'}</strong>
				</div>
			</div>

			<div class="dashboard-columns">
				<div class="card">
					<h2>{t('health_database')}</h2>
					<div class="detail-grid">
						<div><span class="muted">{t('health_db_name')}:</span> {health.database.name}</div>
						<div><span class="muted">{t('dashboard_assets')}:</span> {formatNumber(health.database.assets)}</div>
						<div><span class="muted">{t('nav_users')}:</span> {formatNumber(health.database.users)}</div>
						<div><span class="muted">{t('nav_employees')}:</span> {formatNumber(health.database.employees)}</div>
						<div><span class="muted">{t('nav_locations')}:</span> {formatNumber(health.database.locations)}</div>
						<div><span class="muted">{t('nav_licenses')}:</span> {formatNumber(health.database.licenses)}</div>
						<div><span class="muted">{t('sessions_title')}:</span> {formatNumber(health.database.active_sessions)}</div>
						<div><span class="muted">{t('settings_tokens')}:</span> {formatNumber(health.database.active_tokens)}</div>
					</div>
				</div>

				<div class="card">
					<h2>{t('health_backup')}</h2>
					<div class="health-status-row">
						<span class="muted">{t('health_backup_status')}:</span>
						{#if health.backup.is_stale || health.backup.last_error}
							<span class="type-badge health-bad">{t('health_status_problem')}</span>
						{:else}
							<span class="type-badge health-ok">{t('health_status_ok')}</span>
						{/if}
					</div>
					<div class="detail-grid">
						<div><span class="muted">{t('health_backup_last_success')}:</span> {health.backup.last_success_at ? formatDateTime(health.backup.last_success_at) : '—'}</div>
						<div><span class="muted">{t('health_backup_age')}:</span> {formatAge(health.backup.last_success_age_seconds)}</div>
						<div><span class="muted">{t('health_backup_restore_drill')}:</span> {health.backup.last_restore_drill_at ? formatDateTime(health.backup.last_restore_drill_at) : '—'}</div>
						<div><span class="muted">{t('health_backup_drill_age')}:</span> {formatAge(health.backup.last_restore_drill_age_seconds)}</div>
						<div><span class="muted">{t('health_backup_stale_after')}:</span> {health.backup.stale_after_hours} {t('health_hours_short')}</div>
						<div><span class="muted">{t('health_backup_files')}:</span> {health.backup.latest_dump_exists ? '✓' : '—'}</div>
					</div>
					{#if health.backup.last_error}
						<div class="alert alert-error">{t('health_backup_error')}: {health.backup.last_error}</div>
					{/if}
					{#if health.backup.drill_stale}
						<div class="alert alert-info">{t('health_backup_drill_stale')}</div>
					{/if}
				</div>
			</div>

			<div class="card" style="margin-top: 1.1rem;">
				<h2>{t('health_recent_errors')}</h2>
				{#if health.recent_errors.length === 0}
					<p class="muted">{t('health_no_errors')}</p>
				{:else}
					<div class="table-wrap">
						<table class="assets-table">
							<thead>
								<tr>
									<th>{t('audit_date')}</th>
									<th>Request ID</th>
									<th>{t('health_method')}</th>
									<th>{t('health_path')}</th>
									<th>{t('reports_status')}</th>
								</tr>
							</thead>
							<tbody>
								{#each health.recent_errors as item (item.id)}
									<tr>
										<td>{formatDateTime(item.created_at)}</td>
										<td><code>{item.request_id}</code></td>
										<td>{item.method}</td>
										<td><code>{item.path}</code></td>
										<td>{item.status}</td>
									</tr>
								{/each}
							</tbody>
						</table>
					</div>
				{/if}
			</div>
		{/if}
	</div>
</main>
