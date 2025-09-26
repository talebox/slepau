<script>
	import { cart } from './store';

	let id = 'nrf24';
	let name = '2.4GHz Wireless Radio Module (NRF24L01+)';
	let price = 10;
	let images = [
		'husak_vavon_pomog_tusug',
		'fakun_habol_dosan_razas',
		'nogih_vaguh_lofij_fanal',
		'ginuk_rasaz_hubil_tatih',
		'guzil_lakut_joduk_hidor',
	];

	let img_selected = 0;

	// A hover functionality to show the image when hovered.
	// Will implement a timeout to capture onenter/leave/move just in case user
	// scrolls away or browser is being weird after a certain time reverts to selected image.
	let img_hovered, hovered_t;
	function set_hovered(i) {
		clearTimeout(hovered_t);
		if (i !== undefined) {
			img_hovered = i;
			hovered_t = setTimeout(() => (img_hovered = undefined), 5000);
		} else {
			img_hovered = undefined;
		}
	}

	$: num_in_cart = $cart[id];
	// $: console.log(img_hovered);
</script>

<div class="wrap">
	<div class="images">
		<img
			class="main"
			alt="main"
			src={`https://media.talebox.dev/${images[img_hovered] || images[img_selected]}`} />
		<div class="previews" on:mouseleave={() => set_hovered(undefined)}>
			{#each images as img, i}
				<img
					class={img_selected === i ? 'selected' : ''}
					style="cursor: pointer;"
					on:mouseenter={() => set_hovered(i)}
					on:click={() => (img_selected = i)}
					alt="preview"
					src={`https://media.talebox.dev/${img}?max=250_2&type=image/webp`} />
			{/each}
		</div>
	</div>
	<div class="info">
		<h2>{name}</h2>

		<div class="price-add">
			<div class="price">
				<span class="dollar">$</span>
				<span class="big"
					>{Math.floor(price).toFixed(2).split('.').at(0)}</span>
				<span class="small"
					>{Math.floor(price).toFixed(2).split('.').at(1)}</span>
			</div>
			<button class="add" on:click={() => cart.add(id, 1)}
				>Add to cart</button>
			{#if num_in_cart}
				<div class="add-info">
					<b>{num_in_cart}</b> in cart
				</div>
			{/if}
		</div>

		<ul>
			<li>Genuine NRF24L01+ chip</li>
			<li>Proper balun circuit (the one recommended by Nordic)</li>
			<li>
				Larger PCB antenna that isn't as sensitive to environmental
				detuning
			</li>
			<li>Properly placed decoupling capacitors (2x10uF & 3x100nF)</li>
			<li>
				Orders of magnitude better than most nrf24 modules on Amazon.
			</li>
		</ul>
	</div>
	<div class="description">
		<h3>Description</h3>
		<p>
			A thoroughly designed nrf24 module that's orders of magnitude better
			than the other cheap chinese boards you'll find elsewhere.
		</p>
		<p>This means:</p>
		<ul>
			<li>A genuine NRF24L01+ chip.</li>
			<li>A proper balun circuit (the one recommended by Nordic).</li>
			<li>
				A larger pcb antenna that isn't as sensitive to environmental
				de-tuning.
			</li>
			<li>
				And finally, properly placed decoupling capacitors (2x10uF &amp;
				3x100nF).
			</li>
		</ul>
		<p>
			Make sure front and back of antenna isn't obstructed by
			walls/fingers (at least 20cm away). This design is more <strong
				>resistant</strong> to de-tuning because of a larger resonant structure,
			not impermeable.
		</p>
		<p>
			Range depends highly on antenna tuning and noise in the 2.4GHz
			range. The maximum I was able to archive in a relatively noisy
			environment (apartment building) with line of sight was about 100
			meters. Indoors (through walls), about 20-30 meters.
		</p>
		<p>
			Range tests were done on the highest output power with multiple
			retransmissions.
		</p>
	</div>
	<div class="details">
		<h3>Details</h3>
		<table>
			<tbody>
				<tr><th>GTIN</th><td>00199284991309</td></tr>
				<tr><th>Impedance</th><td>50 Ω</td></tr>
				<tr><th>Range</th><td>100 m</td></tr>
				<tr><th>Width</th><td>26.5 mm</td></tr>
				<tr><th>Height</th><td>26 mm</td></tr>
			</tbody>
		</table>
	</div>
</div>

<style>
	.price-add {
		display: grid;
		justify-content: space-between;
		align-items: center;
		padding: 12px;
		padding-inline: 24px;
		--main: #0091ffab;
		--hover: #0079d6ab;
	}
	@media (prefers-color-scheme: dark) {
		.price-add {
			--main: #0062beab;
			--hover: #005cb3ab;
		}
	}
	.price {
		grid-column: 0;
		font-size: 1.5em;
		letter-spacing: -1px;
	}
	.dollar {
		font-weight: 200;
		/* font-size: .8em;
		vertical-align: 10%; */
	}
	.big {
		font-weight: bold;
	}
	.small {
		/* font-weight: 200; */
		font-size: 0.6em;
		vertical-align: 40%;
		letter-spacing: initial;
	}

	.add {
		margin: 0;
		background: var(--main);
		grid-column: 2;
	}
	.add:hover {
		background: var(--hover);
	}
	.add-info {
		text-align: center;
		padding: 4px;
		grid-column: 2;
		border-radius: 0 0 12px 12px;
		border: 2px dashed var(--main);
		border-top: none;
	}

	.main {
		height: 400px;
		object-fit: contain;
	}
	.previews {
		height: 120px;
		position: relative;
		/* grid-row-end: -1; */
		display: flex;
		overflow-x: scroll;
		padding: 3px;
		gap: 3px;
	}
	.previews > img {
		max-height: 100%;
		/* transition: outline 0.2s; */
	}
	.previews > img:hover {
		outline: 2px solid #008cff94;
	}
	.previews > img.selected {
		outline: 2px solid #008cff;
	}

	.images {
		max-height: 80vh;
		grid-column: span 3;
		text-align: center;

		/* display: grid;
		grid-template-rows: 1fr 120px; */
	}
	.info {
		grid-column: span 2;
	}
	.description {
		grid-column: 1 / -1;
	}
	.details {
		grid-column: 1 / 4;
	}
	.wrap {
		padding-inline: 20px;
		gap: 12px;
		display: grid;
		grid-template-columns: 1fr;
		/* padding-inline:32px; */
	}
	@media (min-width: 799px) {
		/* Desktop */
		.wrap {
			grid-template-columns: repeat(5, 1fr);
		}
	}
</style>
