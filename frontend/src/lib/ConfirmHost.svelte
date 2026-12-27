<script>
	import { trapFocus } from './a11y.js';
	import { confirmState, resolveConfirm } from './confirm.svelte.js';
	import { t } from './i18n.svelte.js';

	/** @param {KeyboardEvent} event */
	function handleKeydown(event) {
		if (confirmState.open && event.key === 'Escape') resolveConfirm(false);
	}
</script>

<svelte:window onkeydown={handleKeydown} />

{#if confirmState.open}
	<div class="modal-backdrop" role="presentation">
		<div class="modal-card glass confirm-card" role="dialog" aria-modal="true" tabindex="-1" use:trapFocus>
			<h2>{confirmState.title || t('common_confirm')}</h2>
			<p>{confirmState.message}</p>
			<div class="actions">
				<button type="button" onclick={() => resolveConfirm(true)}>{t('common_yes')}</button>
				<button class="button-ghost" type="button" onclick={() => resolveConfirm(false)}>
					{t('common_cancel')}
				</button>
			</div>
		</div>
	</div>
{/if}
