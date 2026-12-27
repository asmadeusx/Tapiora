/**
 * Serialize attrs object for a JSON textarea.
 * @param {unknown} value
 */
export function formatAttrs(value) {
	if (!value || typeof value !== 'object' || Array.isArray(value)) return '';
	if (Object.keys(value).length === 0) return '';
	return JSON.stringify(value, null, 2);
}

/**
 * Parse attrs JSON textarea. Empty text means `{}`; invalid JSON or non-object returns null.
 * @param {string} text
 * @returns {Record<string, unknown> | null}
 */
export function parseAttrs(text) {
	const trimmed = text.trim();
	if (!trimmed) return {};
	try {
		const value = JSON.parse(trimmed);
		if (value === null || typeof value !== 'object' || Array.isArray(value)) return null;
		return value;
	} catch {
		return null;
	}
}
