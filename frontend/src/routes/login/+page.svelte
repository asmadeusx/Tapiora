<script>
	import { onMount } from 'svelte';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { api } from '$lib/api.js';
	import { auth, login } from '$lib/auth.svelte.js';
	import { t } from '$lib/i18n.svelte.js';

	let email = $state('');
	let password = $state('');
	let error = $state('');
	let info = $state('');
	let loading = $state(false);
	let checking = $state(true);
	let showReset = $state(false);
	let resetEmail = $state('');
	let oidcEnabled = $state(false);
	let ldapEnabled = $state(false);

	onMount(async () => {
		const next = page.url.searchParams.get('next') || '/';
		if (auth.user) {
			await goto(next.startsWith('/') ? next : '/', { replaceState: true });
			return;
		}
		try {
			const status = await api('/api/setup/status');
			if (status.needs_setup) {
				await goto('/setup', { replaceState: true });
				return;
			}
		} catch {
			// ignore status check errors and show login form
		}
		try {
			const providers = await api('/api/v1/auth/sso/status');
			oidcEnabled = Boolean(providers.oidc_enabled);
			ldapEnabled = Boolean(providers.ldap_enabled);
		} catch {
			// SSO status is optional
		}
		checking = false;
	});

	/** @param {SubmitEvent} event */
	async function submitLogin(event) {
		event.preventDefault();
		error = '';
		info = '';
		if (!email.trim() || !password) {
			error = t('common_required');
			return;
		}
		loading = true;
		try {
			await login(email.trim(), password);
			const next = page.url.searchParams.get('next');
			await goto(next && next.startsWith('/') ? next : '/', { replaceState: true });
		} catch (err) {
			error = err instanceof Error ? err.message : t('common_error');
		} finally {
			loading = false;
		}
	}

	/** @param {SubmitEvent} event */
	async function submitReset(event) {
		event.preventDefault();
		error = '';
		info = '';
		if (!resetEmail.trim()) {
			error = t('common_required');
			return;
		}
		loading = true;
		try {
			await api('/api/v1/auth/password/reset-request', {
				method: 'POST',
				body: { email: resetEmail.trim() }
			});
			info = t('login_reset_sent');
			showReset = false;
		} catch (err) {
			error = err instanceof Error ? err.message : t('common_error');
		} finally {
			loading = false;
		}
	}
</script>

<svelte:head>
	<title>{t('login_title')}</title>
</svelte:head>

<main>
	<div class="card narrow">
		<h1>{t('login_title')}</h1>

		{#if checking}
			<p class="muted">{t('common_loading')}</p>
		{:else if showReset}
			<h2>{t('login_reset_title')}</h2>
			<form onsubmit={submitReset}>
				<label>
					{t('common_email')}
					<input type="email" autocomplete="email" bind:value={resetEmail} required />
				</label>
				<div class="actions">
					<button type="submit" disabled={loading}>{t('login_reset_send')}</button>
					<button class="button-ghost" type="button" onclick={() => (showReset = false)}>
						{t('login_back')}
					</button>
				</div>
			</form>
		{:else}
			{#if error}
				<div class="alert alert-error">{error}</div>
			{/if}
			{#if info}
				<div class="alert alert-success">{info}</div>
			{/if}
			<form onsubmit={submitLogin}>
				<label>
					{t('common_email')}
					<input type="email" autocomplete="username" bind:value={email} required />
				</label>
				<label>
					{t('common_password')}
					<input type="password" autocomplete="current-password" bind:value={password} required />
				</label>
				<div class="actions">
					<button type="submit" disabled={loading}>{t('login_submit')}</button>
					<button class="button-ghost" type="button" onclick={() => (showReset = true)}>
						{t('login_forgot')}
					</button>
				</div>
				{#if ldapEnabled}
					<p class="muted">{t('login_ldap_hint')}</p>
				{/if}
				{#if oidcEnabled}
					<div class="actions">
						<a
							class="button button-ghost"
							href={`/api/v1/auth/oidc/start?next=${encodeURIComponent(page.url.searchParams.get('next') || '/')}`}
						>
							{t('login_sso')}
						</a>
					</div>
				{/if}
			</form>
		{/if}
	</div>
</main>
