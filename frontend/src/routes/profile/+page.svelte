<script>
	import { goto } from '$app/navigation';
	import { api } from '$lib/api.js';
	import { auth, loadMe, updateProfile } from '$lib/auth.svelte.js';
	import { confirmDialog } from '$lib/confirm.svelte.js';
	import { formatDateTime } from '$lib/format.js';
	import { setLanguage, t } from '$lib/i18n.svelte.js';
	import { toast } from '$lib/toast.svelte.js';

	/** @typedef {{ id: string, created_at: string, last_seen_at: string, expires_at: string, ip_address: string | null, user_agent: string | null, is_current: boolean }} SessionInfo */

	let email = $state('');
	let fullName = $state('');
	let theme = $state('system');
	let language = $state('ru');
	let dashboardMode = $state('minimal');
	let initialized = $state(false);

	let profileError = $state('');

	let currentPassword = $state('');
	let newPassword = $state('');
	let confirmPassword = $state('');
	let passwordError = $state('');
	let loading = $state(false);
	let sessions = $state(/** @type {SessionInfo[]} */ ([]));
	let sessionsLoading = $state(false);

	$effect(() => {
		if (auth.loaded && !auth.user) {
			goto('/login', { replaceState: true });
			return;
		}
		if (auth.user && !initialized) {
			email = auth.user.email;
			fullName = auth.user.full_name ?? '';
			theme = auth.user.theme;
			language = auth.user.language;
			dashboardMode = auth.user.dashboard_mode ?? 'minimal';
			initialized = true;
			void loadSessions();
		}
	});

	async function loadSessions() {
		sessionsLoading = true;
		try {
			const payload = await api('/api/v1/auth/sessions');
			sessions = payload.data ?? [];
		} catch {
			sessions = [];
		} finally {
			sessionsLoading = false;
		}
	}

	/** @param {SessionInfo} session */
	async function revokeSession(session) {
		if (!(await confirmDialog(t('sessions_confirm_revoke')))) return;
		try {
			const payload = await api(`/api/v1/auth/sessions/${session.id}`, { method: 'DELETE' });
			toast(t('sessions_revoked'));
			if (payload.data?.revoked_current) {
				await goto('/login', { replaceState: true });
				return;
			}
			await loadSessions();
		} catch (err) {
			toast(err instanceof Error ? err.message : t('common_error'), 'error');
		}
	}

	async function revokeOtherSessions() {
		if (!(await confirmDialog(t('sessions_confirm_revoke_others')))) return;
		try {
			const payload = await api('/api/v1/auth/sessions/revoke-others', { method: 'POST' });
			toast(`${t('sessions_revoked_others')}: ${payload.data?.revoked ?? 0}`);
			await loadSessions();
		} catch (err) {
			toast(err instanceof Error ? err.message : t('common_error'), 'error');
		}
	}

	/** @param {SubmitEvent} event */
	async function saveProfile(event) {
		event.preventDefault();
		profileError = '';
		loading = true;
		try {
			await updateProfile({
				email: email.trim(),
				full_name: fullName,
				theme,
				language,
				dashboard_mode: dashboardMode
			});
			setLanguage(/** @type {'ru' | 'en'} */ (language));
			toast(t('profile_saved'));
		} catch (err) {
			profileError = err instanceof Error ? err.message : t('common_error');
		} finally {
			loading = false;
		}
	}

	/** @param {SubmitEvent} event */
	async function changePassword(event) {
		event.preventDefault();
		passwordError = '';
		if (newPassword !== confirmPassword) {
			passwordError = t('profile_passwords_mismatch');
			return;
		}
		loading = true;
		try {
			await api('/api/v1/auth/password', {
				method: 'POST',
				body: { current_password: currentPassword, new_password: newPassword }
			});
			currentPassword = '';
			newPassword = '';
			confirmPassword = '';
			toast(t('profile_password_changed'));
			await loadMe();
			await loadSessions();
		} catch (err) {
			passwordError = err instanceof Error ? err.message : t('common_error');
		} finally {
			loading = false;
		}
	}

	/** @param {string} role */
	function roleLabel(role) {
		if (role === 'admin') return t('role_admin');
		if (role === 'employee') return t('role_employee');
		return t('role_readonly');
	}
</script>

<svelte:head>
	<title>{t('profile_title')}</title>
</svelte:head>

<main>
	{#if auth.user}
		<div class="card narrow">
			<h1>{t('profile_title')}</h1>
			<p class="muted">{auth.user.email} · {roleLabel(auth.user.role)}</p>

			<h2>{t('profile_settings')}</h2>
			{#if profileError}
				<div class="alert alert-error">{profileError}</div>
			{/if}
			<form onsubmit={saveProfile}>
				<label>
					{t('common_email')}
					<input type="email" autocomplete="email" bind:value={email} required />
				</label>
				<label>
					{t('common_full_name')}
					<input type="text" bind:value={fullName} />
				</label>
				<label>
					{t('profile_theme')}
					<select bind:value={theme}>
						<option value="system">{t('theme_system')}</option>
						<option value="light">{t('theme_light')}</option>
						<option value="dark">{t('theme_dark')}</option>
					</select>
				</label>
				<label>
					{t('profile_language')}
					<select bind:value={language}>
						<option value="ru">Русский</option>
						<option value="en">English</option>
					</select>
				</label>
				<label>
					{t('profile_dashboard_mode')}
					<select bind:value={dashboardMode}>
						<option value="minimal">{t('dashboard_minimal')}</option>
						<option value="detailed">{t('dashboard_detailed')}</option>
					</select>
				</label>
				<div class="actions">
					<button type="submit" disabled={loading}>{t('common_save')}</button>
				</div>
			</form>
		</div>

		<div class="card narrow">
			<h2>{t('profile_change_password')}</h2>
			{#if auth.user.password_expired}
				<div class="alert alert-error">{t('password_expired_hint')}</div>
			{/if}
			{#if passwordError}
				<div class="alert alert-error">{passwordError}</div>
			{/if}
			<form onsubmit={changePassword}>
				<label>
					{t('profile_current_password')}
					<input type="password" autocomplete="current-password" bind:value={currentPassword} required />
				</label>
				<label>
					{t('profile_new_password')}
					<input type="password" autocomplete="new-password" bind:value={newPassword} required />
				</label>
				<label>
					{t('profile_new_password_confirm')}
					<input type="password" autocomplete="new-password" bind:value={confirmPassword} required />
				</label>
				<p class="muted">{t('profile_password_hint')}</p>
				<div class="actions">
					<button type="submit" disabled={loading}>{t('profile_change_password')}</button>
				</div>
			</form>
		</div>
		<div class="card narrow">
			<div class="detail-head sessions-head">
				<h2>{t('sessions_title')}</h2>
				<button class="button-ghost" type="button" onclick={revokeOtherSessions} disabled={sessions.length <= 1}>
					{t('sessions_revoke_others')}
				</button>
			</div>
			{#if sessionsLoading && sessions.length === 0}
				<p class="muted">{t('common_loading')}</p>
			{:else if sessions.length === 0}
				<p class="muted">{t('sessions_empty')}</p>
			{:else}
				<div class="sessions-list">
					{#each sessions as session (session.id)}
						<div class={`session-item ${session.is_current ? 'current' : ''}`}>
							<div class="session-main">
								<strong>{session.ip_address || t('sessions_unknown_ip')}</strong>
								{#if session.is_current}
									<span class="type-badge">{t('sessions_current')}</span>
								{/if}
								<div class="muted session-agent">{session.user_agent || '—'}</div>
							</div>
							<div class="session-meta muted">
								<span>{t('sessions_created')}: {formatDateTime(session.created_at)}</span>
								<span>{t('sessions_last_seen')}: {formatDateTime(session.last_seen_at)}</span>
							</div>
							<button class="button-ghost" type="button" onclick={() => revokeSession(session)}>
								{t('sessions_revoke')}
							</button>
						</div>
					{/each}
				</div>
			{/if}
		</div>
	{:else}
		<div class="card narrow"><p class="muted">{t('common_loading')}</p></div>
	{/if}
</main>
