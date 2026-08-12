<script>
	/**
	 * Zarci's root — the same component through either door (docs/ui/plan.md,
	 * step 9). See `chunk/Index.svelte` for the contract.
	 *
	 * **The destroy contract.** Nothing to release: zarci holds no socket and
	 * gates nobody — it's the storefront. `cart` lives in the module and stays
	 * there on purpose: crossing to another island and back is not emptying
	 * your basket.
	 */
	import { Link, Router, Route, navigate } from '@deps/routing';
	import { BASE } from './base';
	import Nrf24 from './Nrf24.svelte';
	import Home from './Home.svelte';
	import Icon from './Icon.svelte';
	import { cart } from './store';
	import Cart from './Cart.svelte';

	$: n_items = Object.values($cart).reduce((a, v) => a + v, 0);

	// A door opened at `/zarci` with no `/app` on it; the router lives under
	// BASE, so send it there. In the shell the path already starts with BASE
	// (the registry only mounts us for paths we own), so this never fires.
	if (!location.pathname.startsWith(BASE)) navigate(BASE);
</script>

<Router basepath={BASE}>
	<div class="page" style="padding: 20px;">
		<nav style="display:flex;width:100%">
			<Link to="products/nrf24">NRF24</Link>
			<div style="flex-grow: 1;" />
			<Link to="/">
				Zarci
				<Icon name="store" style="height:0.85em" />
			</Link>

			<div style="flex-grow: 1;" />
			<Link to="cart"
				>Cart <Icon name="cart" style="height:1em" {n_items} /></Link>
		</nav>
		<hr />
	</div>
	<Route path="/" component={Home} />
	<Route path="/cart" component={Cart} />
	<Route path="/products/nrf24">
		<div class="page">
			<Nrf24 />
		</div>
	</Route>
</Router>
