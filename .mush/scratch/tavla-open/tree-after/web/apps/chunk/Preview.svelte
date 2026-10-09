<script>
	import { Router, Route } from "routing";
	import { DOOR } from "./base";
	import Preview from "./pages/Preview.svelte";
</script>

<!-- A guest door: its routes hang off the served prefix (`/chunk` on the front door, none on chunk's own) -->
<Router basepath={DOOR}>
	<Route>
		<div class="tip">
			Previews need an <b>id</b> <br /> 
			where URL is <code>/preview/:id</code>.
		</div>
	</Route>
	<Route path="preview/:id" component={Preview} />
</Router>
