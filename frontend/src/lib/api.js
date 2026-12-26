/**
 * Perform a JSON API request and unwrap Tapiora's `{ data, meta }` envelope.
 * @param {string} path
 * @param {{ method?: string, body?: unknown }} [options]
 */
export async function api(path, options = {}) {
	/** @type {Record<string, string>} */
	const headers = options.body !== undefined ? { 'Content-Type': 'application/json' } : {};
	const init = {
		method: options.method ?? 'GET',
		credentials: /** @type {RequestCredentials} */ ('same-origin'),
		headers,
		body: options.body !== undefined ? JSON.stringify(options.body) : undefined
	};

	const response = await fetch(path, init);
	const contentType = response.headers.get('content-type') ?? '';
	const payload = contentType.includes('application/json') ? await response.json() : null;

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

	return payload;
}
