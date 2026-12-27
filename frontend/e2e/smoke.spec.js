import { expect, test } from '@playwright/test';

const ADMIN_EMAIL = process.env.E2E_ADMIN_EMAIL || 'admin@tapiora.test';
const ADMIN_PASSWORD = process.env.E2E_ADMIN_PASSWORD || 'Tapiora#2026';

test.describe.configure({ mode: 'serial' });

test('setup wizard initializes a fresh database', async ({ page }) => {
	await page.goto('/setup');
	await expect(page.locator('main .card')).toBeVisible();
	await page.waitForTimeout(400);

	if ((await page.locator('.steps').count()) > 0) {
		// Step 1: welcome
		await page.locator('main button').first().click();

		// Step 2: administrator account
		await page.locator('input[type="email"]').fill(ADMIN_EMAIL);
		await page.locator('input[type="text"]').fill('Tapiora Admin');
		const passwords = page.locator('input[type="password"]');
		await passwords.nth(0).fill(ADMIN_PASSWORD);
		await passwords.nth(1).fill(ADMIN_PASSWORD);
		await page.locator('form button[type="submit"]').click();

		// Step 3: organization
		await page.locator('form input[type="text"]').fill('Tapiora E2E');
		await page.locator('form button[type="submit"]').click();

		// Step 4: inventory format defaults are fine
		await page.locator('form button[type="submit"]').click();

		// Step 5: skip SMTP
		await page.locator('form button[type="submit"]').click();

		// Step 6: demo data (enabled by default)
		await page.locator('form button[type="submit"]').click();

		// Step 7: finish
		await page.locator('main .actions button').last().click();
		await expect(page.locator('main a[href="/login"]')).toBeVisible({ timeout: 15000 });
	} else {
		await expect(page.locator('main a[href="/login"]')).toBeVisible();
	}
});

test('login, assets, actions, reports and labels work end to end', async ({ page }) => {
	await page.goto('/login');
	await page.locator('input[type="email"]').fill(ADMIN_EMAIL);
	await page.locator('input[type="password"]').fill(ADMIN_PASSWORD);
	await page.locator('form button[type="submit"]').click();
	await expect(page).not.toHaveURL(/\/login/);

	await page.goto('/');
	await expect(page.locator('main')).toBeVisible();
	await expect(page.locator('.search-trigger')).toBeVisible();
	await expect(page.locator('main h1')).toContainText('Привет, Tapiora Admin');
	await expect(page.locator('.profile-zone-button')).toBeVisible();
	await page.locator('.profile-zone-button').click();
	await expect(page.locator('.profile-menu-panel')).toBeVisible();
	await expect(page.locator('.profile-menu-panel')).toContainText(ADMIN_EMAIL);
	await page.keyboard.press('Escape');
	await expect(page.locator('.profile-menu-panel')).toHaveCount(0);

	// Global search palette (Ctrl+K)
	await page.keyboard.press('Control+k');
	await expect(page.locator('.search-modal input')).toBeVisible();
	await page.locator('.search-modal input').fill('A-');
	await expect(page.locator('.search-result').first()).toBeVisible();
	await page.keyboard.press('Escape');

	// Assets list
	await page.goto('/assets');
	const rows = page.locator('.assets-table tbody tr');
	await expect(rows.first()).toBeVisible();
	expect(await rows.count()).toBeGreaterThan(0);

	// Open a writable asset and perform a move action
	const activeRow = page
		.locator('.assets-table tbody tr')
		.filter({ hasNotText: /Списано|Written off/i })
		.first();
	await activeRow.locator('a[href^="/assets/"]').click();
	await expect(page).toHaveURL(/\/assets\/[0-9a-f-]+/i);
	const actionBar = page.locator('.action-bar button');
	await expect(actionBar.first()).toBeVisible();
	const buttonCount = await actionBar.count();
	expect(buttonCount).toBeGreaterThanOrEqual(5);
	await actionBar.nth(4).click(); // Move
	const modal = page.locator('.modal-card');
	await expect(modal).toBeVisible();
	const locationSelect = modal.locator('select');
	if ((await locationSelect.count()) > 0) {
		await locationSelect.selectOption({ index: 1 });
	}
	await modal.locator('button[type="submit"]').click();
	await expect(page.locator('.toast, .alert-success').first()).toBeVisible();

	// Reports
	await page.goto('/reports');
	await expect(page.locator('.reports-table tbody tr').first()).toBeVisible();
	expect(await page.locator('.reports-table tbody tr').count()).toBeGreaterThan(0);

	// Labels
	await page.goto('/labels');
	await page.waitForTimeout(400);
	const labelButtons = page.locator('.labels-filter .filter-actions button');
	await labelButtons.nth(1).click(); // Select all
	await expect(page.locator('.label').first()).toBeVisible();

	// Licenses, inventory and admin settings smoke checks
	await page.goto('/licenses');
	await expect(page.locator('main h1')).toBeVisible();
	await page.goto('/inventory');
	await expect(page.locator('main h1')).toBeVisible();
	await page.goto('/admin/settings');
	await expect(page.locator('main h1')).toBeVisible();
	await page.goto('/admin/audit');
	await expect(page.locator('main h1')).toBeVisible();
	await page.goto('/profile');
	await expect(page.locator('.session-item').first()).toBeVisible();
	await page.goto('/admin/health');
	await expect(page.locator('.health-kpis')).toBeVisible();
});
