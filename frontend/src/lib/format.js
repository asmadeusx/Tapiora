/**
 * Format ISO date (YYYY-MM-DD) as DD.MM.YYYY.
 * @param {string | null | undefined} value
 */
export function formatDate(value) {
	if (!value) return '—';
	const [year, month, day] = String(value).slice(0, 10).split('-');
	if (!year || !month || !day) return String(value);
	return `${day}.${month}.${year}`;
}

/**
 * Format ISO datetime as DD.MM.YYYY HH:MM.
 * @param {string | null | undefined} value
 */
export function formatDateTime(value) {
	if (!value) return '—';
	const date = new Date(value);
	if (Number.isNaN(date.getTime())) return String(value);
	const pad = (/** @type {number} */ n) => String(n).padStart(2, '0');
	return `${pad(date.getDate())}.${pad(date.getMonth() + 1)}.${date.getFullYear()} ${pad(date.getHours())}:${pad(date.getMinutes())}`;
}

export const ASSET_TYPES = [
	'laptop',
	'pc',
	'monitor',
	'ups',
	'printer',
	'mfp',
	'server',
	'switch',
	'phone',
	'tablet',
	'other'
];

export const ASSET_STATUSES = ['in_use', 'storage', 'repair', 'written_off'];
