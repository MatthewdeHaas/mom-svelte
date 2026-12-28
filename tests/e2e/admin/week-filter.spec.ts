import { test, expect } from '../fixtures';
import { E2E_COMPANY_NAME } from '../global-setup';

const UUID = /[0-9a-f]{8}-[0-9a-f]{4}-/i;

test.describe('Orders week picker', () => {
  test('picking a week sets a Monday–Sunday serving range, and Clear removes it', async ({
    adminPage,
  }) => {
    await adminPage.goto('/admin/orders');
    await adminPage.getByRole('button', { name: 'Next week' }).first().click();

    await expect(adminPage).toHaveURL(/serving_from=\d{4}-\d{2}-\d{2}/);
    const params = new URL(adminPage.url()).searchParams;
    const from = new Date(`${params.get('serving_from')}T00:00:00Z`);
    const to = new Date(`${params.get('serving_to')}T00:00:00Z`);

    expect(from.getUTCDay(), 'week starts on Monday').toBe(1);
    expect((to.getTime() - from.getTime()) / 86_400_000, 'week spans 7 days').toBe(6);

    await adminPage.getByRole('button', { name: 'Clear', exact: true }).first().click();
    await expect(adminPage).not.toHaveURL(/serving_from/);
  });
});

test.describe('Admin breadcrumb', () => {
  test('a company detail page shows its name, never a UUID', async ({ adminPage }) => {
    await adminPage.goto('/admin/companies');
    await adminPage.getByRole('link', { name: E2E_COMPANY_NAME }).first().click();
    await expect(adminPage).toHaveURL(/\/admin\/companies\/[0-9a-f-]{36}$/i);

    const crumb = adminPage.locator('.breadcrumb-current');
    await expect(crumb).toHaveText(E2E_COMPANY_NAME);
    await expect(crumb).not.toHaveText(UUID);
  });
});
