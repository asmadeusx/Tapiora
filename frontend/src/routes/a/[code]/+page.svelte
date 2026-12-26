<script>
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { api } from '$lib/api.js';
	import { auth } from '$lib/auth.svelte.js';
	import { t } from '$lib/i18n.svelte.js';

	let error = $state('');
	let started = $state(false);

	$effect(() => {
		if (!auth.loaded) return;
		const code = String(page.params.code ?? '');
		if (!auth.user) {
			goto(`/login?next=${encodeURIComponent(`/a/${code}`)}`, { replaceState: true });
			return;
		}
		if (!started) {
			started = true;
			void resolve(code);
		}
	});

	/** @param {string} code */
	async function resolve(code) {
		try {
			const payload = await api(`/api/v1/assets/by-code/${encodeURIComponent(code)}`);
			await goto(`/assets/${payload.data.id}`, { replaceState: true });
		} catch (err) {
			error = err instanceof Error ? err.message : t('assets_not_found');
		}
	}
</script>

<svelte:head>
	<title>{t('assets_card_title')} — Tapiora</title>
</svelte:head>

<main>
	<div class="card narrow">
		{#if error}
			<div class="alert alert-error">{error}</div>
			<p><a href="/assets">{t('assets_back')}</a></p>
		{:else}
			<p class="muted">{t('common_loading')}</p>
		{/if}
	</div>
</main>
