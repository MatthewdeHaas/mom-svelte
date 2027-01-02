import { test, expect } from '../fixtures';
import { E2E_COMPANY_NAME } from '../global-setup';

// The company picker on /admin/financials: a multi-select with Select all.
test.describe('Financials company picker', () => {
	test('Select all chooses every company, and Clear empties the selection', async ({
		adminPage
	}) => {
		await adminPage.goto('/admin/financials');

		const chips = adminPage.locator('.msel .chip');
		await expect(chips).toHaveCount(0);

		await adminPage.getByRole('button', { name: 'Select all' }).click();

		// The counter reads "N of TOTAL selected"; every option should be a chip.
		const counter = adminPage.locator('.msel .count');
		const total = Number((await counter.textContent())?.match(/of (\d+)/)?.[1]);
		expect(total, 'seed has at least one company').toBeGreaterThan(0);
		await expect(chips).toHaveCount(total);
		await expect(counter).toHaveText(`${total} of ${total} selected`);

		await adminPage.getByRole('button', { name: 'Clear', exact: true }).click();
		await expect(chips).toHaveCount(0);
		await expect(adminPage.getByRole('button', { name: 'Generate' })).toBeDisabled();
	});

	test('searching and clicking an option toggles that company as a chip', async ({ adminPage }) => {
		await adminPage.goto('/admin/financials');

		const search = adminPage.getByRole('combobox', { name: 'Search companies…' });
		await search.fill(E2E_COMPANY_NAME);
		await adminPage.getByRole('option', { name: E2E_COMPANY_NAME }).click();

		const chip = adminPage.locator('.msel .chip', { hasText: E2E_COMPANY_NAME });
		await expect(chip).toHaveCount(1);

		// The menu stays open while picking, and it covers the chips. Close it first.
		await search.press('Escape');
		await chip.getByRole('button', { name: `Remove ${E2E_COMPANY_NAME}` }).click();
		await expect(chip).toHaveCount(0);
	});

	test('Select all then Generate makes one invoice per company', async ({ adminPage }) => {
		await adminPage.goto('/admin/financials');

		await adminPage.getByRole('button', { name: 'Select all' }).click();
		const companyCount = await adminPage.locator('.msel .chip').count();
		expect(companyCount).toBeGreaterThan(0);

		// Period: the current week, via the shared date selector's Week tab.
		const period = adminPage.locator('.period-field');
		await period.getByRole('button', { name: 'Week', exact: true }).click();

		await adminPage.getByRole('button', { name: 'Generate' }).click();

		await expect(adminPage.locator('.invoice-preview')).toHaveCount(companyCount);
		await expect(adminPage.locator('.invoice-preview').first()).toContainText('Period:');
	});

	test('the company menu is not clipped by its card', async ({ adminPage }) => {
		await adminPage.goto('/admin/financials');
		await adminPage.getByRole('combobox', { name: 'Search companies…' }).click();

		// The menu drops below the invoice card. Its bottom edge must be the
		// element on top at that point, not the card or the next section behind it.
		const menu = adminPage.locator('.msel .menu');
		await expect(menu).toBeVisible();
		const topmostIsMenu = await menu.evaluate((el) => {
			const r = el.getBoundingClientRect();
			const hit = document.elementFromPoint(r.left + r.width / 2, r.bottom - 4);
			return !!hit && el.contains(hit);
		});
		expect(topmostIsMenu, 'menu bottom edge is covered or clipped').toBe(true);
	});
});
