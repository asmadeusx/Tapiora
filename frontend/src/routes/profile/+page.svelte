<script>
	import { goto } from '$app/navigation';
	import { api } from '$lib/api.js';
	import { auth, updateProfile } from '$lib/auth.svelte.js';
	import { setLanguage, t } from '$lib/i18n.svelte.js';

	let email = $state('');
	let fullName = $state('');
	let theme = $state('system');
	let language = $state('ru');
	let dashboardMode = $state('minimal');
	let initialized = $state(false);

	let profileError = $state('');
	let profileInfo = $state('');

	let currentPassword = $state('');
	let newPassword = $state('');
	let confirmPassword = $state('');
	let passwordError = $state('');
	let passwordInfo = $state('');
	let loading = $state(false);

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
		}
	});

	/** @param {SubmitEvent} event */
	async function saveProfile(event) {
		event.preventDefault();
		profileError = '';
		profileInfo = '';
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
			profileInfo = t('profile_saved');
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
		passwordInfo = '';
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
			passwordInfo = t('profile_password_changed');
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
			{#if profileInfo}
				<div class="alert alert-success">{profileInfo}</div>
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
			{#if passwordError}
				<div class="alert alert-error">{passwordError}</div>
			{/if}
			{#if passwordInfo}
				<div class="alert alert-success">{passwordInfo}</div>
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
	{:else}
		<div class="card narrow"><p class="muted">{t('common_loading')}</p></div>
	{/if}
</main>
