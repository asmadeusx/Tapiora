<script>
	import { goto } from '$app/navigation';
	import { auth } from '$lib/auth.svelte.js';
	import { t } from '$lib/i18n.svelte.js';

	$effect(() => {
		if (auth.loaded && !auth.user) {
			goto('/login', { replaceState: true });
		}
	});
</script>

<svelte:head>
	<title>Tapiora</title>
</svelte:head>

<main>
	{#if auth.user}
		<div class="card narrow">
			<h1>{t('home_title')}</h1>
			<p>{t('home_greeting')}: <strong>{auth.user.full_name || auth.user.email}</strong> ({auth.user.email})</p>
			<p class="muted">{t('home_version')}</p>
			<div class="alert alert-info">{t('home_setup_done')}</div>
			<div class="actions">
				<a class="button" href="/profile">{t('home_profile_link')}</a>
				{#if auth.user.role === 'admin'}
					<a class="button button-ghost" href="/admin/users">{t('home_users_link')}</a>
				{/if}
			</div>
		</div>
	{:else}
		<div class="card narrow">
			<p class="muted">{t('common_loading')}</p>
		</div>
	{/if}
</main>
