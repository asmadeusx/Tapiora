import { api, setCsrfToken } from './api.js';
import { setLanguage, ui } from './i18n.svelte.js';

/** @typedef {{ id: string, email: string, full_name: string | null, role: 'admin' | 'readonly' | 'employee', employee_id?: string | null, theme: 'light' | 'dark' | 'system', language: 'ru' | 'en', dashboard_mode: 'minimal' | 'detailed', password_expired?: boolean, csrf_token?: string | null }} User */

export const auth = $state(/** @type {{ user: User | null, loaded: boolean }} */ ({ user: null, loaded: false }));

/** @param {'light' | 'dark' | 'system'} theme */
export function applyTheme(theme) {
	if (typeof document === 'undefined') return;
	const root = document.documentElement;
	root.classList.add('theme-transition');
	if (theme === 'system') {
		root.removeAttribute('data-theme');
	} else {
		root.dataset.theme = theme;
	}
	setTimeout(() => root.classList.remove('theme-transition'), 350);
	if (typeof localStorage !== 'undefined') {
		localStorage.setItem('tapiora_theme', theme);
	}
}

export function initTheme() {
	const saved = typeof localStorage !== 'undefined' ? localStorage.getItem('tapiora_theme') : null;
	if (saved === 'light' || saved === 'dark' || saved === 'system') {
		applyTheme(saved);
	}
}

export async function loadMe() {
	try {
		const payload = await api('/api/v1/auth/me');
		auth.user = payload.data;
		applyTheme(payload.data.theme);
		setLanguage(payload.data.language);
	} catch {
		auth.user = null;
		setCsrfToken('');
	} finally {
		auth.loaded = true;
	}
}

/**
 * @param {string} email
 * @param {string} password
 */
export async function login(email, password) {
	const payload = await api('/api/v1/auth/login', {
		method: 'POST',
		body: { email, password }
	});
	auth.user = payload.data;
	auth.loaded = true;
	applyTheme(payload.data.theme);
	setLanguage(payload.data.language);
	return payload.data;
}

export async function logout() {
	try {
		await api('/api/v1/auth/logout', { method: 'POST' });
	} finally {
		auth.user = null;
		setCsrfToken('');
	}
}

/**
 * @param {{ email?: string, full_name?: string, theme?: string, language?: string, dashboard_mode?: string }} data
 */
export async function updateProfile(data) {
	const payload = await api('/api/v1/auth/me', { method: 'PUT', body: data });
	auth.user = payload.data;
	if (payload.data?.theme) applyTheme(payload.data.theme);
	if (payload.data?.language) setLanguage(payload.data.language);
	return payload.data;
}

export function currentLanguage() {
	return ui.language;
}
