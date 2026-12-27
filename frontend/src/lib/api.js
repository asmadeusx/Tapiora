/** @type {Map<string, { data: unknown, expires: number }>} */
const responseCache = new Map();
/** @type {Map<string, Promise<unknown>>} */
const inflight = new Map();
let csrfToken = '';

/** @param {string | null | undefined} token */
export function setCsrfToken(token) {
	csrfToken = token ?? '';
}

export function getCsrfToken() {
	return csrfToken;
}

/**
 * Perform a JSON API request and unwrap Tapiora's `{ data, meta }` envelope.
 * @param {string} path
 * @param {{ method?: string, body?: unknown, signal?: AbortSignal, cacheTtl?: number, force?: boolean, headers?: Record<string, string> }} [options]
 */
export async function api(path, options = {}) {
	const method = (options.method ?? 'GET').toUpperCase();
	const hasBody = options.body !== undefined;
	/** @type {Record<string, string>} */
	const headers = { ...(options.headers ?? {}) };
	if (hasBody) headers['Content-Type'] = 'application/json';
	if (!['GET', 'HEAD', 'OPTIONS'].includes(method) && csrfToken) {
		headers['X-CSRF-Token'] = csrfToken;
	}

	const cacheKey = `${method} ${path}`;
	const cacheTtl = options.cacheTtl ?? 0;
	if (method === 'GET' && !options.force && cacheTtl > 0 && !options.signal) {
		const cached = responseCache.get(cacheKey);
		if (cached && cached.expires > Date.now()) return cached.data;
	}

	if (method === 'GET' && !options.signal && inflight.has(cacheKey)) {
		return /** @type {Promise<unknown>} */ (inflight.get(cacheKey));
	}

	/** @type {RequestInit} */
	const init = {
		method,
		credentials: /** @type {RequestCredentials} */ ('same-origin'),
		headers,
		body: hasBody ? JSON.stringify(options.body) : undefined,
		signal: options.signal
	};

	const request = (async () => {
		const response = await fetch(path, init);
		const contentType = response.headers.get('content-type') ?? '';
		const payload = contentType.includes('application/json') ? await response.json() : null;
		if (payload && typeof payload === 'object' && typeof payload.data?.csrf_token === 'string') {
			setCsrfToken(payload.data.csrf_token);
		}

		if (!response.ok) {
			const code = payload?.error?.code ?? `HTTP_${response.status}`;
			const message = payload?.error?.message ?? response.statusText ?? 'Request failed';
			const error = new Error(message);
			// @ts-ignore
			error.code = code;
			// @ts-ignore
			error.status = response.status;
			throw error;
		}

		if (method === 'GET' && cacheTtl > 0) {
			responseCache.set(cacheKey, {
				data: payload,
				expires: Date.now() + cacheTtl
			});
			if (responseCache.size > 200) {
				const oldest = responseCache.keys().next().value;
				if (oldest !== undefined) responseCache.delete(oldest);
			}
		} else if (method !== 'GET') {
			for (const key of responseCache.keys()) {
				if (key.startsWith('GET ')) responseCache.delete(key);
			}
		}
		return payload;
	})();

	if (method === 'GET' && !options.signal) {
		inflight.set(cacheKey, request);
		try {
			return await request;
		} finally {
			inflight.delete(cacheKey);
		}
	}
	return request;
}

/**
 * Stale-while-revalidate wrapper: returns fresh cache instantly when available and revalidates in background.
 * @template T
 * @param {string} path
 * @param {(data: T) => void} onData
 * @param {{ cacheTtl?: number, signal?: AbortSignal }} [options]
 */
export async function apiSWR(path, onData, options = {}) {
	const ttl = options.cacheTtl ?? 30000;
	const key = `GET ${path}`;
	const cached = responseCache.get(key);
	if (cached && cached.expires > Date.now()) {
		onData(/** @type {T} */ (cached.data));
		// Revalidate in the background; do not block UI.
		void api(path, { cacheTtl: ttl, force: true, signal: options.signal }).catch(() => undefined);
		return;
	}
	const data = await api(path, { cacheTtl: ttl, signal: options.signal });
	onData(/** @type {T} */ (data));
}

export function clearApiCache() {
	responseCache.clear();
	inflight.clear();
}
