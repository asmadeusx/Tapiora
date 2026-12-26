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
