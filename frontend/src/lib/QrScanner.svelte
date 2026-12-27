<script>
	import { onDestroy } from 'svelte';
	import { goto } from '$app/navigation';
	import { trapFocus } from '$lib/a11y.js';
	import { t } from '$lib/i18n.svelte.js';

	/** @type {{ onDecode?: ((code: string) => void | Promise<void>) | null }} */
	let { onDecode = null } = $props();

	let open = $state(false);
	let error = $state('');
	let manualCode = $state('');
	let starting = $state(false);
	let video = $state(/** @type {HTMLVideoElement | null} */ (null));
	/** @type {any} */
	let controls = null;

	async function startScanner() {
		error = '';
		starting = true;
		try {
			const { BrowserMultiFormatReader } = await import('@zxing/browser');
			const reader = new BrowserMultiFormatReader();
			if (!video) throw new Error('Video element not ready');
			controls = await reader.decodeFromVideoDevice(undefined, video, (result) => {
				if (result) {
					const text = result.getText();
					void handleDecoded(text);
				}
			});
		} catch (err) {
			error = err instanceof Error ? err.message : 'Camera unavailable';
		} finally {
			starting = false;
		}
	}

	function stopScanner() {
		if (controls) {
			try {
				controls.stop();
			} catch {
				// ignore
			}
			controls = null;
		}
	}

	function openScanner() {
		open = true;
		error = '';
		manualCode = '';
		setTimeout(() => void startScanner(), 60);
	}

	function closeScanner() {
		open = false;
		stopScanner();
	}

	/** @param {string} text */
	async function handleDecoded(text) {
		let code = text.trim();
		try {
			const url = new URL(text);
			const match = url.pathname.match(/^\/a\/([^/]+)/);
			if (match) code = decodeURIComponent(match[1]);
		} catch {
			// raw code or path
			const match = text.match(/\/a\/([^/?#]+)/);
			if (match) code = decodeURIComponent(match[1]);
		}
		if (!code) return;
		stopScanner();
		open = false;
		if (onDecode) {
			await onDecode(code);
			return;
		}
		await goto(`/a/${encodeURIComponent(code)}`);
	}

	/** @param {SubmitEvent} event */
	async function submitManual(event) {
		event.preventDefault();
		const code = manualCode.trim();
		if (!code) return;
		stopScanner();
		open = false;
		if (onDecode) {
			await onDecode(code);
			return;
		}
		await goto(`/a/${encodeURIComponent(code)}`);
	}

	onDestroy(stopScanner);
</script>

<button class="button-ghost" type="button" onclick={openScanner}>{t('scan_qr')}</button>

{#if open}
	<div class="modal-backdrop" role="presentation">
		<div class="modal-card glass" role="dialog" aria-modal="true" tabindex="-1" use:trapFocus>
			<button class="modal-close" type="button" aria-label={t('common_cancel')} onclick={closeScanner}>
				<svg width="14" height="14" viewBox="0 0 14 14" aria-hidden="true">
					<path d="M2 2l10 10M12 2L2 12" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" />
				</svg>
			</button>
			<h2>{t('scan_qr')}</h2>
			{#if error}
				<div class="alert alert-error">{error}</div>
			{/if}
			<div class="scanner-video-wrap">
				<video bind:this={video} class="scanner-video" playsinline muted></video>
			</div>
			{#if starting}
				<p class="muted">{t('common_loading')}</p>
			{/if}
			<form onsubmit={submitManual}>
				<label>
					{t('scan_manual')}
					<input type="text" placeholder="A-000001" bind:value={manualCode} />
				</label>
				<div class="actions">
					<button type="submit">{t('scan_open')}</button>
					<button class="button-ghost" type="button" onclick={closeScanner}>{t('common_cancel')}</button>
				</div>
			</form>
		</div>
	</div>
{/if}
