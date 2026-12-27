import { ui } from './i18n.svelte.js';

function locale() {
	return ui.language === 'en' ? 'en-US' : 'ru-RU';
}

/**
 * Format ISO date (YYYY-MM-DD) using the active UI locale.
 * @param {string | null | undefined} value
 */
export function formatDate(value) {
	if (!value) return '—';
	const raw = String(value).slice(0, 10);
	const [year, month, day] = raw.split('-').map(Number);
	if (!year || !month || !day) return String(value);
	const date = new Date(year, month - 1, day);
	if (Number.isNaN(date.getTime())) return String(value);
	return new Intl.DateTimeFormat(locale(), { dateStyle: 'medium' }).format(date);
}

/**
 * Format ISO datetime using the active UI locale.
 * @param {string | null | undefined} value
 */
export function formatDateTime(value) {
	if (!value) return '—';
	const date = new Date(value);
	if (Number.isNaN(date.getTime())) return String(value);
	return new Intl.DateTimeFormat(locale(), {
		day: '2-digit',
		month: '2-digit',
		year: 'numeric',
		hour: '2-digit',
		minute: '2-digit'
	}).format(date);
}

/**
 * Localized number formatting.
 * @param {number} value
 * @param {Intl.NumberFormatOptions} [options]
 */
export function formatNumber(value, options = {}) {
	return new Intl.NumberFormat(locale(), options).format(value);
}

/**
 * Localized money formatting.
 * @param {number} value
 * @param {string} currency
 */
export function formatCurrency(value, currency = 'RUB') {
	try {
		return new Intl.NumberFormat(locale(), {
			style: 'currency',
			currency,
			maximumFractionDigits: 2
		}).format(value);
	} catch {
		return `${formatNumber(value, { maximumFractionDigits: 2 })} ${currency}`;
	}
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
