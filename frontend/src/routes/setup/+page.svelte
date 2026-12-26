<script>
	import { onMount } from 'svelte';

	let phase = $state(/** @type {'loading' | 'needs_setup' | 'ready' | 'error'} */ ('loading'));
	let errorMessage = $state('');

	onMount(async () => {
		try {
			const response = await fetch('/api/setup/status');
			if (!response.ok) {
				throw new Error(`HTTP ${response.status}`);
			}
			const data = await response.json();
			phase = data.needs_setup ? 'needs_setup' : 'ready';
		} catch (err) {
			errorMessage = err instanceof Error ? err.message : String(err);
			phase = 'error';
		}
	});
</script>

<svelte:head>
	<title>Tapiora — настройка</title>
</svelte:head>

<main>
	<div class="card">
		<h1>Первоначальная настройка</h1>

		{#if phase === 'loading'}
			<p class="muted">Проверяем состояние системы…</p>
		{:else if phase === 'needs_setup'}
			<p>Система не инициализирована. Мастер настройки будет доступен в следующем срезе.</p>
		{:else if phase === 'ready'}
			<p>Система уже настроена. Перейдите на <a href="/">главную страницу</a>.</p>
		{:else}
			<p>Не удалось получить статус настройки: <code>{errorMessage}</code></p>
		{/if}

		<p><a href="/">← На главную</a></p>
	</div>
</main>
