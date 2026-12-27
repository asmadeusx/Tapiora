<script>
	import '../app.css';
	import { onMount } from 'svelte';
	import { goto } from '$app/navigation';
	import { auth, initTheme, loadMe, logout } from '$lib/auth.svelte.js';
	import { initLanguage, t } from '$lib/i18n.svelte.js';
	import ConfirmHost from '$lib/ConfirmHost.svelte';
	import NotificationsBell from '$lib/NotificationsBell.svelte';
	import SearchPalette from '$lib/SearchPalette.svelte';
	import Toasts from '$lib/Toasts.svelte';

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

<a class="skip-link" href="#main-content">{t('skip_to_content')}</a>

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
				<a class="nav-link" href="/licenses">{t('nav_licenses')}</a>
				<a class="nav-link" href="/inventory">{t('nav_inventory')}</a>
				<a class="nav-link" href="/labels">{t('nav_labels')}</a>
				<a class="nav-link" href="/reports">{t('nav_reports')}</a>
			{/if}
			<a class="nav-link" href="/profile">{t('nav_profile')}</a>
			{#if auth.user.role === 'admin'}
				<a class="nav-link" href="/admin/users">{t('nav_users')}</a>
				<a class="nav-link" href="/admin/settings">{t('nav_settings')}</a>
				<a class="nav-link" href="/admin/audit">{t('nav_audit')}</a>
				<a class="nav-link" href="/admin/health">{t('nav_health')}</a>
			{/if}
			{#if !isEmployee}
				<SearchPalette />
				<NotificationsBell />
			{/if}
			<button class="button-ghost" type="button" onclick={handleLogout}>{t('nav_logout')}</button>
		{:else}
			<a class="nav-link" href="/login">{t('nav_login')}</a>
		{/if}
	</div>
</header>

{#if auth.user?.password_expired}
	<div class="password-expired-banner" role="alert">
		<span>{t('password_expired_banner')}</span>
		<a class="button button-ghost" href="/profile">{t('nav_profile')}</a>
	</div>
{/if}

<div id="main-content">{@render children()}</div>
<Toasts />
<ConfirmHost />
