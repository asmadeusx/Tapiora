<script>
	import { api } from '$lib/api.js';
	import { confirmDialog } from '$lib/confirm.svelte.js';
	import { t } from '$lib/i18n.svelte.js';
	import { toast } from '$lib/toast.svelte.js';

	/** @typedef {{ id: string, filename: string, content_type: string | null, size_bytes: number, created_at: string }} Attachment */

	let { kind = 'asset', entityId = '', canEdit = false } = $props();

	const base = $derived(kind === 'location' ? `/api/v1/locations/${entityId}/attachments` : `/api/v1/assets/${entityId}/attachments`);

	let items = $state(/** @type {Attachment[]} */ ([]));
	let loading = $state(false);
	let uploading = $state(false);
	let uploadError = $state('');
	let loadedFor = '';

	$effect(() => {
		if (entityId && loadedFor !== entityId) {
			loadedFor = entityId;
			void load();
		}
	});

	async function load() {
		loading = true;
		uploadError = '';
		try {
			const payload = await api(base);
			items = payload.data;
		} catch {
			items = [];
		} finally {
			loading = false;
		}
	}

	/** @param {number} bytes */
	function formatSize(bytes) {
		if (bytes < 1024) return `${bytes} B`;
		if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
		return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
	}

	/** @param {Event} event */
	async function onUpload(event) {
		const input = /** @type {HTMLInputElement} */ (event.currentTarget);
		const file = input.files?.[0];
		if (!file) return;
		uploadError = '';
		if (file.size > 10 * 1024 * 1024) {
			uploadError = t('attachments_limit');
			input.value = '';
			return;
		}
		uploading = true;
		try {
			const response = await fetch(`${base}?filename=${encodeURIComponent(file.name)}`, {
				method: 'POST',
				credentials: 'same-origin',
				headers: { 'Content-Type': file.type || 'application/octet-stream' },
				body: file
			});
			const payload = await response.json().catch(() => null);
			if (!response.ok) {
				throw new Error(payload?.error?.message ?? `HTTP ${response.status}`);
			}
			toast(t('attachments_uploaded'));
			input.value = '';
			await load();
		} catch (err) {
			uploadError = err instanceof Error ? err.message : t('common_error');
			toast(uploadError, 'error');
		} finally {
			uploading = false;
		}
	}

	/** @param {Attachment} item */
	async function remove(item) {
		if (!(await confirmDialog(t('attachments_delete_confirm')))) return;
		try {
			await api(`${base}/${item.id}`, { method: 'DELETE' });
			toast(t('attachments_deleted'));
			await load();
		} catch (err) {
			toast(err instanceof Error ? err.message : t('common_error'), 'error');
		}
	}
</script>

<div class="attachments-block">
	<h3>{t('attachments_title')}</h3>
	{#if canEdit}
		<div class="actions attachments-upload">
			<label class="file-button">
				<span>{uploading ? t('common_loading') : t('attachments_upload')}</span>
				<input type="file" disabled={uploading} onchange={onUpload} accept=".pdf,.png,.jpg,.jpeg,.webp,.txt,.csv,.doc,.docx,.xlsx" />
			</label>
			<span class="muted">{t('attachments_limit')}</span>
		</div>
	{/if}
	{#if uploadError}
		<div class="alert alert-error">{uploadError}</div>
	{/if}
	{#if loading && items.length === 0}
		<p class="muted">{t('common_loading')}</p>
	{:else if items.length === 0}
		<p class="muted">{t('attachments_empty')}</p>
	{:else}
		<ul class="attachments-list">
			{#each items as item (item.id)}
				<li>
					<a href={`${base}/${item.id}?inline=true`} target="_blank" rel="noopener" class="attachment-name">
						<span class="attachment-icon" aria-hidden="true">▤</span>
						<span>{item.filename}</span>
					</a>
					<span class="muted">{formatSize(item.size_bytes)}</span>
					<a class="button button-ghost attachment-btn" href={`${base}/${item.id}`}>{t('attachments_download')}</a>
					{#if canEdit}
						<button class="button-ghost attachment-btn" type="button" onclick={() => remove(item)}>
							{t('attachments_delete')}
						</button>
					{/if}
				</li>
			{/each}
		</ul>
	{/if}
</div>
