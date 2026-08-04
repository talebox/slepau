<script>
	import Chip from './Chip.svelte';
	import Icon from './Icon.svelte';
	import { Link } from '@deps/routing';
	import observeAll from '@utils/appear_on_scroll';
	import { onMount } from 'svelte';

	onMount(() => observeAll());
</script>

<div class="page">
	<div style="text-align: center;">
		<h1 class="section">
			Zarci
			<Icon name="store" style="height:0.85em" />

			<br /><span style="font-weight: normal;font-size:.7em"
				>po la <a href="http://logji.com">.Logjis.</a></span>
		</h1>
		<Chip style="height:400px;" />
		<h2 style="position:relative" class="section">
			We sell high quality electronics.
		</h2>

		<h3>Our Products</h3>
		<div style="display: flex;justify-content:center">
			<Link
				to="products/nrf24"
				getProps={() => ({ class: 'product-card' })}>
				<h4 style="margin: 0;">NRF24</h4>
				<img
					alt="nrf24"
					src="https://media.talebox.dev/husak_vavon_pomog_tusug" />
			</Link>
		</div>
	</div>
</div>
<!-- Separator semicircle -->
<svg
	preserveAspectRatio="none"
	class="talebox-meta"
	xmlns="http://www.w3.org/2000/svg"
	viewBox="0 0 100 10">
	<path
		d="
		M 0 0
		Q 50 10 100 0
		v10 h-100 v10
		z
		">
	</path></svg>
<div
	style="background: var(--background-alt);padding-block:20vh;position:relative;text-align:center">
	<h2 class="when-visible fade" style="margin:0;">
		<a id="talebox" href="https://talebox.dev">Talebox</a>
	</h2>
	<p class="when-visible fade">Your story.</p>
</div>

<style>
	.section {
		margin-block: 20%;
	}
	.page {
		text-align: center;
		padding: 20px;
	}
</style>
