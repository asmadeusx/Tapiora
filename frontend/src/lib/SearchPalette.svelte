<script>
	import { goto } from '$app/navigation';
	import { api } from '$lib/api.js';
	import { trapFocus } from '$lib/a11y.js';
	import { auth } from '$lib/auth.svelte.js';
	import { t } from '$lib/i18n.svelte.js';

	/** @typedef {{ id: string, short_code: string, name: string, inventory_number: string | null, location_name: string }} AssetHit */
	/** @typedef {{ id: string, full_name: string, position: string | null }} EmployeeHit */
	/** @typedef {{ id: string, name: string, type: string }} LocationHit */

	let open = $state(false);
	let query = $state('');
	let loading = $state(false);
	let assets = $state(/** @type {AssetHit[]} */ ([]));
	let employees = $state(/** @type {EmployeeHit[]} */ ([]));
	let locations = $state(/** @type {LocationHit[]} */ ([]));
	/** @type {ReturnType<typeof setTimeout> | null} */
	let timer = null;

	$effect(() => {
		if (!auth.user) open = false;
	});

	/** @param {KeyboardEvent} event */
	function handleShortcut(event) {
		if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'k' && auth.user && auth.user.role !== 'employee') {
			event.preventDefault();
			open = !open;
			if (open) {
				query = '';
				assets = [];
				employees = [];
				locations = [];
			}
		}
		if (open && event.key === 'Escape') open = false;
	}

	/** @param {Event} event */
	function onInput(event) {
		const value = /** @type {HTMLInputElement} */ (event.currentTarget).value;
		query = value;
		if (timer) clearTimeout(timer);
		if (!value.trim()) {
			assets = [];
			employees = [];
			locations = [];
			return;
		}
		timer = setTimeout(() => void search(value.trim()), 180);
	}

	/** @param {string} value */
	async function search(value) {
		loading = true;
		try {
			const payload = await api(`/api/v1/search?q=${encodeURIComponent(value)}`);
			assets = payload.data.assets;
			employees = payload.data.employees;
			locations = payload.data.locations;
		} catch {
			assets = [];
			employees = [];
			locations = [];
		} finally {
			loading = false;
		}
	}

	/** @param {string} href */
	function go(href) {
		open = false;
		goto(href);
	}
</script>

<svelte:window onkeydown={handleShortcut} />

{#if auth.user && auth.user.role !== 'employee'}
	<button class="search-trigger button-ghost" type="button" onclick={() => (open = true)} title={t('search_title')}>
		{t('search_short')} <span>Ctrl+K</span>
	</button>
{/if}

{#if open}
	<div class="modal-backdrop" role="presentation">
		<div class="modal-card glass search-modal" role="dialog" aria-modal="true" tabindex="-1" use:trapFocus>
			<div class="search-head">
				<input
					type="search"
					placeholder={t('search_placeholder')}
					value={query}
					oninput={onInput}
				/>
				<button class="modal-close search-close" type="button" aria-label={t('common_cancel')} onclick={() => (open = false)}>
					<svg width="14" height="14" viewBox="0 0 14 14" aria-hidden="true">
						<path d="M2 2l10 10M12 2L2 12" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" />
					</svg>
				</button>
			</div>
			{#if loading}
				<p class="muted">{t('common_loading')}</p>
			{:else if query.trim() && assets.length === 0 && employees.length === 0 && locations.length === 0}
				<p class="muted">{t('search_empty')}</p>
			{:else}
				{#if assets.length > 0}
					<h3>{t('assets_title')}</h3>
					<div class="search-results">
						{#each assets as item (item.id)}
							<button type="button" class="search-result" onclick={() => go(`/assets/${item.id}`)}>
								<code>{item.short_code}</code>
								<span>{item.name}</span>
								<span class="muted">{item.location_name}</span>
							</button>
						{/each}
					</div>
				{/if}
				{#if employees.length > 0}
					<h3>{t('nav_employees')}</h3>
					<div class="search-results">
						{#each employees as item (item.id)}
							<button type="button" class="search-result" onclick={() => go('/employees')}>
								<span>{item.full_name}</span>
								<span class="muted">{item.position || ''}</span>
							</button>
						{/each}
					</div>
				{/if}
				{#if locations.length > 0}
					<h3>{t('nav_locations')}</h3>
					<div class="search-results">
						{#each locations as item (item.id)}
							<button type="button" class="search-result" onclick={() => go(`/assets?location_id=${item.id}`)}>
								<span>{item.name}</span>
								<span class="muted">{item.type}</span>
							</button>
						{/each}
					</div>
				{/if}
			{/if}
		</div>
	</div>
{/if}
