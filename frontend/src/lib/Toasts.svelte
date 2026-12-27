<script>
	import { removeToast, toasts } from './toast.svelte.js';
	import { t } from './i18n.svelte.js';
</script>

{#if toasts.length > 0}
	<div class="toast-stack" aria-live="polite">
		{#each toasts as item (item.id)}
			<div class={`toast toast-${item.type}`}>
				<span>{item.message}</span>
				<button type="button" class="toast-close" aria-label={t('common_close')} onclick={() => removeToast(item.id)}>
					×
				</button>
			</div>
		{/each}
	</div>
{/if}
