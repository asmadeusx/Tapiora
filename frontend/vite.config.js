import { sveltekit } from '@sveltejs/kit/vite';
import { defineConfig } from 'vite';

export default defineConfig({
	plugins: [sveltekit()],
	server: {
		port: 5173,
		proxy: {
			'/api': 'http://localhost:8080',
			'/healthz': 'http://localhost:8080',
			'/readyz': 'http://localhost:8080'
		}
	},
	preview: {
		port: 4173,
		proxy: {
			'/api': 'http://localhost:8080',
			'/healthz': 'http://localhost:8080',
			'/readyz': 'http://localhost:8080'
		}
	}
});
