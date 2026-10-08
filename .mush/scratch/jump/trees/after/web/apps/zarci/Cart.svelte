<script>
	import { cart } from './store';
	import Modal from '@comps/Modal';

	$: n_items = Object.values($cart).reduce((a, v) => a + v, 0);
	let remove;
</script>

<div class="page">
	<h1 style="margin-top: 0;">
		Cart {#if n_items}({n_items} {n_items > 1 ? 'items' : 'item'}){:else}is empty{/if}
	</h1>
	<div class="wrap">
		<table>
			<tbody>
				<tr>
					<th>Product</th>
					<th>Amount</th>
					<th>Price</th>
					<th></th>
				</tr>
				{#each Object.keys($cart) as id}
					<tr>
						<th>{id}</th>
						<td>
							{$cart[id]}
							{$cart[id] > 1 ? 'items' : 'item'}
						</td>
						<td>$10</td>
						<td>
							<button on:click={() => ($cart[id] += 1)}>+</button>
							<button
								on:click={() => {
									if ($cart[id] === 1) {
										remove = id;
									} else $cart[id] -= 1;
								}}>{$cart[id] === 1 ? '-' : '-'}</button>
						</td>
					</tr>
				{/each}
			</tbody>
		</table>
		<div class="summary">
			Subtotal ${10 * n_items}
			<button class="checkout">Checkout</button>
		</div>
	</div>
</div>

{#if remove}
	<Modal>
		<h1>Are you sure you want to remove {remove}?</h1>
		<button
			on:click={() => {
				delete $cart[remove];
				$cart = $cart;
				remove = undefined;
			}}>Yes</button>
		<button on:click={() => (remove = undefined)}>No</button>
	</Modal>
{/if}

<style>
	.wrap {
		/* padding-inline: 20px; */
		gap: 12px;
		display: grid;
		grid-template-columns: 1fr;
		/* padding-inline:32px; */
	}
	@media (min-width: 799px) {
		/* Desktop */
		.wrap {
			grid-template-columns: 1fr 200px;
		}
	}

	.page {
		padding-inline: 32px;
	}
</style>
