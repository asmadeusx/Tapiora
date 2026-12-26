<script>
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import { api } from '$lib/api.js';
	import { t } from '$lib/i18n.svelte.js';

	let token = $state('');
	let password = $state('');
	let confirm = $state('');
	let error = $state('');
	let success = $state(false);
	let loading = $state(false);

	onMount(() => {
		token = page.url.searchParams.get('token') ?? '';
		if (!token) {
			error = t('reset_missing_token');
		}
	});

	/** @param {SubmitEvent} event */
	async function submit(event) {
		event.preventDefault();
		error = '';
		if (!token) {
			error = t('reset_missing_token');
			return;
		}
		if (password !== confirm) {
			error = t('profile_passwords_mismatch');
			return;
		}
		loading = true;
		try {
			await api('/api/v1/auth/password/reset', {
				method: 'POST',
				body: { token, new_password: password }
			});
			success = true;
		} catch (err) {
			const code = /** @type {any} */ (err)?.code;
			error = code === 'INVALID_RESET_TOKEN' ? t('reset_invalid') : err instanceof Error ? err.message : t('common_error');
		} finally {
			loading = false;
		}
	}
</script>

<svelte:head>
	<title>{t('reset_title')}</title>
</svelte:head>

<main>
	<div class="card narrow">
		<h1>{t('reset_title')}</h1>
		{#if success}
			<div class="alert alert-success">{t('reset_success')}</div>
			<a class="button" href="/login">{t('setup_go_login')}</a>
		{:else}
			{#if error}
				<div class="alert alert-error">{error}</div>
			{/if}
			<form onsubmit={submit}>
				<label>
					{t('reset_new_password')}
					<input type="password" autocomplete="new-password" bind:value={password} required />
				</label>
				<label>
					{t('reset_confirm')}
					<input type="password" autocomplete="new-password" bind:value={confirm} required />
				</label>
				<p class="muted">{t('profile_password_hint')}</p>
				<div class="actions">
					<button type="submit" disabled={loading}>{t('reset_submit')}</button>
					<a class="button button-ghost" href="/login">{t('login_back')}</a>
				</div>
			</form>
		{/if}
	</div>
</main>
