import { Pool } from 'pg';
import { test, expect } from '../fixtures';
import { E2E_COMPANY_NAME } from '../global-setup';

function makePool() {
  return new Pool({
    connectionString: `postgresql://${process.env.POSTGRES_USER}:${process.env.POSTGRES_PASSWORD}@${process.env.POSTGRES_HOST ?? 'localhost'}:5432/${process.env.POSTGRES_DB}`,
  });
}

/** Any seeded order for the E2E company, with its current status. */
async function seededOrder() {
  const pool = makePool();
  try {
    const { rows } = await pool.query<{ id: string; status: string }>(
      `SELECT o.id, o.status FROM "order" o
         JOIN company c ON c.id = o.company_id
        WHERE c.name = $1
        ORDER BY o.created_at
        LIMIT 1`,
      [E2E_COMPANY_NAME],
    );
    return rows[0];
  } finally {
    await pool.end();
  }
}

async function setStatusInDb(id: string, status: string) {
  const pool = makePool();
  try {
    await pool.query(`UPDATE "order" SET status = $2 WHERE id = $1`, [id, status]);
  } finally {
    await pool.end();
  }
}

test.describe('Order status is free-form', () => {
  test('a fulfilled order can be moved back to pending and forward to cancelled', async ({
    adminPage,
  }) => {
    const order = await seededOrder();
    expect(order, 'seeded order for the E2E company').toBeDefined();

    try {
      await setStatusInDb(order.id, 'confirmed');
      await adminPage.goto(`/admin/orders/${order.id}`);

      const option = (label: string) =>
        adminPage.getByRole('button', { name: label, exact: true });

      await option('Fulfilled').click();
      await expect(adminPage.getByText('Status set to Fulfilled')).toBeVisible();

      await option('Pending').click();
      await expect(adminPage.getByText('Status set to Pending')).toBeVisible();

      await option('Cancelled').click();
      await expect(adminPage.getByText('Status set to Cancelled')).toBeVisible();
    } finally {
      await setStatusInDb(order.id, order.status);
    }
  });

  test('the page no longer says fulfilled and cancelled orders are final', async ({
    adminPage,
  }) => {
    const order = await seededOrder();
    await adminPage.goto(`/admin/orders/${order.id}`);
    await expect(adminPage.getByText('Fulfilled and cancelled orders are final.')).toHaveCount(0);
    await expect(adminPage.getByText('Any status can be set from any state')).toBeVisible();
  });
});
