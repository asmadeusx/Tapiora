/** @typedef {(value: boolean) => void} ConfirmResolver */

export const confirmState = $state(
	/** @type {{ open: boolean, title: string, message: string, resolve: ConfirmResolver | null }} */ ({
		open: false,
		title: '',
		message: '',
		resolve: null
	})
);

/**
 * @param {string} message
 * @param {string} [title]
 */
export function confirmDialog(message, title = 'Подтвердите действие') {
	return new Promise((resolve) => {
		confirmState.open = true;
		confirmState.title = title;
		confirmState.message = message;
		confirmState.resolve = resolve;
	});
}

/** @param {boolean} value */
export function resolveConfirm(value) {
	const resolve = confirmState.resolve;
	confirmState.open = false;
	confirmState.resolve = null;
	if (resolve) resolve(value);
}
