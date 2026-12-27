const FOCUSABLE =
	'a[href], button:not([disabled]), input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])';

/**
 * Svelte action: moves focus to the first focusable element and traps Tab inside node.
 * @param {HTMLElement} node
 */
export function trapFocus(node) {
	const previous = document.activeElement;
	const focusables = () => Array.from(node.querySelectorAll(FOCUSABLE)).filter((el) => el instanceof HTMLElement && el.offsetParent !== null);
	const first = focusables()[0];
	if (first instanceof HTMLElement) first.focus();

	/** @param {KeyboardEvent} event */
	function handleKeydown(event) {
		if (event.key !== 'Tab') return;
		const items = focusables();
		if (items.length === 0) return;
		const firstItem = items[0];
		const lastItem = items[items.length - 1];
		if (event.shiftKey && document.activeElement === firstItem) {
			event.preventDefault();
			/** @type {HTMLElement} */ (lastItem).focus();
		} else if (!event.shiftKey && document.activeElement === lastItem) {
			event.preventDefault();
			/** @type {HTMLElement} */ (firstItem).focus();
		}
	}

	node.addEventListener('keydown', handleKeydown);
	return {
		destroy() {
			node.removeEventListener('keydown', handleKeydown);
			if (previous instanceof HTMLElement && previous.isConnected) previous.focus();
		}
	};
}
