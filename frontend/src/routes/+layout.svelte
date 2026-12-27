<script>
	import '../app.css';
	import { onMount } from 'svelte';
	import { goto } from '$app/navigation';
	import { auth, initTheme, loadMe, logout } from '$lib/auth.svelte.js';
	import { initLanguage, t } from '$lib/i18n.svelte.js';

	let { children } = $props();
	const isEmployee = $derived(auth.user?.role === 'employee');

	onMount(async () => {
		initTheme();
		initLanguage();
		await loadMe();
	});

	async function handleLogout() {
		await logout();
		await goto('/login');
	}
</script>

<div class="bg-orbs" aria-hidden="true">
	<div class="orb orb-a"></div>
	<div class="orb orb-b"></div>
	<div class="orb orb-c"></div>
</div>

<header class="topbar">
	<div class="topbar-inner">
		<a class="brand" href={isEmployee ? '/assets' : '/'}>
			<img class="brand-icon" src="/icons/tapiora-512.png" alt="" width="28" height="28" />
			<span>{t('app_name')}</span>
		</a>
		{#if auth.user}
			{#if !isEmployee}
				<a class="nav-link" href="/">{t('nav_home')}</a>
				<a class="nav-link" href="/employees">{t('nav_employees')}</a>
				<a class="nav-link" href="/locations">{t('nav_locations')}</a>
			{/if}
			<a class="nav-link" href="/assets">{t('nav_assets')}</a>
			{#if !isEmployee}
				<a class="nav-link" href="/labels">{t('nav_labels')}</a>
				<a class="nav-link" href="/reports">{t('nav_reports')}</a>
			{/if}
			<a class="nav-link" href="/profile">{t('nav_profile')}</a>
			{#if auth.user.role === 'admin'}
				<a class="nav-link" href="/admin/users">{t('nav_users')}</a>
			{/if}
			<button class="button-ghost" type="button" onclick={handleLogout}>{t('nav_logout')}</button>
		{:else}
			<a class="nav-link" href="/login">{t('nav_login')}</a>
		{/if}
	</div>
</header>

{@render children()}
