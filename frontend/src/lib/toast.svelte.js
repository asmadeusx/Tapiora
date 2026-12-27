/** @typedef {{ id: number, message: string, type: 'success' | 'error' | 'info' }} Toast */

let nextId = 1;
export const toasts = $state(/** @type {Toast[]} */ ([]));

/**
 * @param {string} message
 * @param {'success' | 'error' | 'info'} [type]
 */
export function toast(message, type = 'success') {
	const id = nextId++;
	toasts.push({ id, message, type });
	setTimeout(() => removeToast(id), 4500);
}

/** @param {number} id */
export function removeToast(id) {
	const index = toasts.findIndex((item) => item.id === id);
	if (index >= 0) toasts.splice(index, 1);
}
