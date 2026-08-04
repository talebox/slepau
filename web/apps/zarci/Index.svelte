<script>
	import { Link, Router, Route, navigate } from '@deps/routing';
	import Nrf24 from './Nrf24.svelte';
	import Home from './Home.svelte';
	import Icon from './Icon.svelte';
	import { cart } from './store';
	import Cart from './Cart.svelte';

	$: n_items = Object.values($cart).reduce((a, v) => a + v, 0);

	if (!location.pathname.startsWith(`${globalThis.PREFIX || ''}/app`))
		navigate(`${globalThis.PREFIX || ''}/app`);
</script>

<Router basepath={`${globalThis.PREFIX || ''}/app`}>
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
