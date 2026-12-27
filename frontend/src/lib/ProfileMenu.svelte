<script>
	import { goto } from '$app/navigation';
	import { auth, logout } from '$lib/auth.svelte.js';
	import { t } from '$lib/i18n.svelte.js';

	let open = $state(false);
	let panelTop = $state(72);
	let panelRight = $state(16);
	/** @type {HTMLDivElement | null} */
	let wrapEl = $state(null);
	/** @type {HTMLButtonElement | null} */
	let buttonEl = $state(null);

	const displayName = $derived(auth.user?.full_name?.trim() || auth.user?.email || '');
	const initials = $derived.by(() => {
		const name = displayName.trim();
		if (!name) return '?';
		const parts = name.split(/\s+/).filter(Boolean);
		if (parts.length >= 2) {
			return `${parts[0][0] ?? ''}${parts[1][0] ?? ''}`.toUpperCase();
		}
		return name.slice(0, 2).toUpperCase();
	});

	/** @param {string} role */
	function roleLabel(role) {
		if (role === 'admin') return t('role_admin');
		if (role === 'employee') return t('role_employee');
		return t('role_readonly');
	}

	function updatePosition() {
		if (!buttonEl || typeof window === 'undefined') return;
		const rect = buttonEl.getBoundingClientRect();
		panelTop = Math.max(12, Math.round(rect.bottom + 10));
		panelRight = Math.max(12, Math.round(window.innerWidth - rect.right));
	}

	function toggle() {
		open = !open;
		if (open) updatePosition();
	}

	/** @param {KeyboardEvent} event */
	function handleKeydown(event) {
		if (open && event.key === 'Escape') open = false;
	}

	/** @param {MouseEvent} event */
	function handleWindowClick(event) {
		if (!open || !wrapEl) return;
		const target = event.target;
		if (target instanceof Node && wrapEl.contains(target)) return;
		open = false;
	}

	async function handleLogout() {
		open = false;
		await logout();
		await goto('/login');
	}
</script>

<svelte:window onkeydown={handleKeydown} onclick={handleWindowClick} onresize={updatePosition} />

{#if auth.user}
	<div class="profile-zone" bind:this={wrapEl}>
		<button
			bind:this={buttonEl}
			class="profile-zone-button button-ghost"
			type="button"
			aria-label={t('profile_zone_title')}
			aria-expanded={open}
			onclick={toggle}
		>
			<span class="profile-avatar" aria-hidden="true">{initials}</span>
			<span class="profile-zone-text">
				<span class="profile-zone-caption">{t('dashboard_greeting')}</span>
				<strong class="profile-zone-name">{displayName}</strong>
			</span>
			<span class="profile-zone-caret" aria-hidden="true">▾</span>
		</button>

		{#if open}
			<div class="profile-menu-panel" style={`top: ${panelTop}px; right: ${panelRight}px;`}>
				<div class="profile-menu-head">
					<span class="profile-avatar large" aria-hidden="true">{initials}</span>
					<div class="profile-menu-identity">
						<strong>{displayName}</strong>
						<span class="muted">{auth.user.email}</span>
						<span class="type-badge">{roleLabel(auth.user.role)}</span>
					</div>
				</div>
				<div class="profile-menu-actions">
					<a class="profile-menu-link" href="/profile" onclick={() => (open = false)}>
						{t('profile_menu_profile')}
					</a>
					<button class="profile-menu-link danger" type="button" onclick={handleLogout}>
						{t('nav_logout')}
					</button>
				</div>
			</div>
		{/if}
	</div>
{/if}
