<script lang="ts">
	import { resolve } from '$app/paths';
	import { enhance } from '$app/forms';

	let { data } = $props();

	function formatDate(d: Date | string) {
		return new Date(d).toLocaleDateString('en-CA', {
			weekday: 'short',
			month: 'short',
			day: 'numeric'
		});
	}

	const statusLabel: Record<string, string> = {
		pending: 'Pending',
		confirmed: 'Confirmed',
		fulfilled: 'Fulfilled',
		cancelled: 'Cancelled'
	};

	const statusColor: Record<string, string> = {
		pending: '#F59E0B',
		confirmed: '#10B981',
		fulfilled: '#6B7280',
		cancelled: '#EF4444'
	};
</script>

<div class="header">
	<div>
		<h1>Orders</h1>
		<p class="sub">All orders placed for your account.</p>
	</div>
	<a href={resolve('/client/menu')} class="btn btn-primary">Place an order</a>
</div>

{#if data.orders.length === 0}
	<p class="empty">
		No orders yet. <a href={resolve('/client/menu')} style="color:#C9718A;">Browse the menu</a> to
		place your first order.
	</p>
{:else}
	<table>
		<thead>
			<tr>
				<th>Meal</th>
				<th>Serving date</th>
				<th>Amount</th>
				<th>Status</th>
				<th></th>
			</tr>
		</thead>
		<tbody>
			{#each data.orders as order (order.id)}
				<tr>
					<td>{order.recipe_name ?? 'Custom order'}</td>
					<td>{formatDate(order.serving_date)}</td>
					<td>{order.amount}</td>
					<td>
						<span class="badge" style="--c: {statusColor[order.status] ?? '#6B7280'}">
							{statusLabel[order.status] ?? order.status}
						</span>
					</td>
					<td>
						{#if order.status === 'pending'}
							<form method="POST" action="?/cancel" use:enhance>
								<input type="hidden" name="order_id" value={order.id} />
								<button type="submit" class="cancel-btn">Cancel</button>
							</form>
						{/if}
					</td>
				</tr>
			{/each}
		</tbody>
	</table>
{/if}

<style>
	.header {
		display: flex;
		align-items: flex-start;
		justify-content: space-between;
		gap: 16px;
		margin-bottom: 24px;
		flex-wrap: wrap;
	}
	h1 {
		font-size: 22px;
		font-weight: 600;
		color: #2c1f24;
		letter-spacing: -0.02em;
		margin: 0 0 4px;
	}
	.sub {
		font-size: 14px;
		color: #7a6670;
		margin: 0;
	}

	.btn {
		padding: 8px 16px;
		border-radius: 8px;
		font-size: 13.5px;
		font-weight: 500;
		font-family: inherit;
		cursor: pointer;
		border: none;
		transition: background 120ms;
		text-decoration: none;
		display: inline-flex;
		align-items: center;
		gap: 6px;
	}
	.btn-primary {
		background: #c9718a;
		color: #fff;
	}
	.btn-primary:hover {
		background: #b05e77;
	}

	table {
		width: 100%;
		border-collapse: collapse;
		background: #fff;
		border: 1px solid #ede8e3;
		border-radius: 12px;
		overflow: hidden;
	}
	th {
		font-size: 11.5px;
		font-weight: 600;
		letter-spacing: 0.05em;
		text-transform: uppercase;
		color: #b8aeb3;
		text-align: left;
		padding: 12px 16px;
		border-bottom: 1px solid #ede8e3;
		background: #faf8f6;
	}
	td {
		font-size: 13.5px;
		color: #2c1f24;
		padding: 12px 16px;
		border-bottom: 1px solid #ede8e3;
	}
	tr:last-child td {
		border-bottom: none;
	}
	tr:hover td {
		background: #fbf9f7;
	}

	.badge {
		display: inline-block;
		padding: 2px 8px;
		border-radius: 20px;
		font-size: 11.5px;
		font-weight: 600;
		background: color-mix(in srgb, var(--c) 12%, transparent);
		color: var(--c);
	}

	.cancel-btn {
		padding: 4px 10px;
		border-radius: 6px;
		font-size: 12px;
		font-weight: 500;
		font-family: inherit;
		background: transparent;
		color: #a32d2d;
		border: 1px solid #f09595;
		cursor: pointer;
		transition: background 120ms;
	}
	.cancel-btn:hover {
		background: #fcebeb;
	}

	.empty {
		font-size: 14px;
		color: #b8aeb3;
		padding: 32px 0;
		text-align: center;
	}
</style>
