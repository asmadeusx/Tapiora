<script>
	import { onMount } from 'svelte';
	import { goto } from '$app/navigation';
	import { api } from '$lib/api.js';
	import { auth } from '$lib/auth.svelte.js';
	import { t } from '$lib/i18n.svelte.js';

	/** @typedef {{ key: string, type: string, severity: string, title: string, subtitle: string, link: string }} Alert */

	let alerts = $state(/** @type {Alert[]} */ ([]));
	let open = $state(false);
	let readKeys = $state(/** @type {string[]} */ ([]));
	let panelTop = $state(72);
	let panelRight = $state(16);
	/** @type {HTMLButtonElement | null} */
	let buttonEl = $state(null);

	function updatePosition() {
		if (!buttonEl || typeof window === 'undefined') return;
		const rect = buttonEl.getBoundingClientRect();
		panelTop = Math.max(12, Math.round(rect.bottom + 10));
		panelRight = Math.max(12, Math.round(window.innerWidth - rect.right));
	}

	/** @param {KeyboardEvent} event */
	function handleKeydown(event) {
		if (open && event.key === 'Escape') open = false;
	}

	const isAvailable = $derived(auth.user && auth.user.role !== 'employee');
	const unread = $derived(alerts.filter((alert) => !readKeys.includes(alert.key)));

	function loadRead() {
		try {
			const raw = localStorage.getItem('tapiora_read_notifications');
			readKeys = raw ? JSON.parse(raw) : [];
		} catch {
			readKeys = [];
		}
	}

	async function loadAlerts() {
		if (!auth.user || auth.user.role === 'employee') return;
		try {
			const payload = await api('/api/v1/notifications');
			alerts = payload.data;
		} catch {
			alerts = [];
		}
	}

	onMount(() => {
		loadRead();
		void loadAlerts();
		const timer = setInterval(() => void loadAlerts(), 60000);
		return () => clearInterval(timer);
	});

	function toggle() {
		open = !open;
		if (open) {
			updatePosition();
			loadRead();
			void loadAlerts();
		}
	}

	/** @param {Alert} alert */
	function openAlert(alert) {
		const next = Array.from(new Set([...readKeys, alert.key]));
		readKeys = next;
		localStorage.setItem('tapiora_read_notifications', JSON.stringify(next));
		open = false;
		goto(alert.link);
	}

	function markAllRead() {
		const next = Array.from(new Set([...readKeys, ...alerts.map((alert) => alert.key)]));
		readKeys = next;
		localStorage.setItem('tapiora_read_notifications', JSON.stringify(next));
	}
</script>

<svelte:window onkeydown={handleKeydown} onresize={updatePosition} />

{#if isAvailable}
	<div class="notif-wrap">
		<button
			bind:this={buttonEl}
			class="notif-button button-ghost"
			type="button"
			aria-label={t('notifications_title')}
			aria-expanded={open}
			onclick={toggle}
		>
			<svg width="17" height="17" viewBox="0 0 24 24" fill="none" aria-hidden="true">
				<path d="M18 8a6 6 0 1 0-12 0c0 7-3 7-3 9h18c0-2-3-2-3-9Z" stroke="currentColor" stroke-width="1.8" stroke-linejoin="round" />
				<path d="M10 21h4" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" />
			</svg>
			{#if unread.length > 0}
				<span class="notif-badge">{unread.length}</span>
			{/if}
		</button>
		{#if open}
			<div class="notif-panel glass" style={`top: ${panelTop}px; right: ${panelRight}px;`}>
				<div class="notif-head">
					<strong>{t('notifications_title')}</strong>
					<button class="button-ghost notif-read-all" type="button" onclick={markAllRead}>
						{t('notifications_read_all')}
					</button>
				</div>
				{#if alerts.length === 0}
					<p class="muted">{t('notifications_empty')}</p>
				{:else}
					<div class="notif-list">
						{#each alerts as alert (alert.key)}
							<button
								type="button"
								class={`notif-item ${alert.severity === 'warning' ? 'warning' : ''}`}
								onclick={() => openAlert(alert)}
							>
								<strong>{alert.title}</strong>
								<span class="muted">{alert.subtitle}</span>
							</button>
						{/each}
					</div>
				{/if}
			</div>
		{/if}
	</div>
{/if}
