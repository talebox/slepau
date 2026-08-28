<script>
	/**
	 * Auth's root — the same component through either door
	 * (docs/ui/plan.md, step 4+). See `chunk/Index.svelte` for the contract.
	 *
	 * **The destroy contract.** Nothing to release: auth holds no socket and
	 * keeps no module-scope state — `store.js` is actions and vocabulary, and
	 * every page below fetches into its own locals. Unmounting this root is the
	 * whole of it.
	 *
	 * Two surfaces share this root, split by who may open them:
	 *
	 *   `account`  your account — every logged-in member (photo, birthdate).
	 *              Not gated: it is yours, not the panel's. The identity card's
	 *              "Settings" points here from every island.
	 *   everything else  the admin panel — `AdminPanel.svelte`, behind
	 *              `user_assert_admin`. People, invites, settings, the
	 *              federation ceremonies.
	 *
	 * They used to be one gated block; the account page pulled them apart so a
	 * member can reach their own photo without being an admin.
	 */
	import { Router, Route } from "routing";
	import { BASE } from "./base";
	import Notifications from "@comps/Notifications.svelte";
	import Account from "./Account.svelte";
	import AdminPanel from "./AdminPanel.svelte";
</script>

<Notifications />
<!-- Where this island pays the notch discipline (docs/ui/chrome.md), once for
     every page below: `.doc` pads the serration and declares `--notch-inset` —
     how far this centered column already stands from the viewport's left edge
     — so a `.notch-clear` heading downstream owes the gear only the
     remainder, and nothing hard-codes a number per page. -->
<div class="doc">
	<Router basepath={BASE}>
		<Route path="account" component={Account} />
		<Route component={AdminPanel} />
	</Router>
</div>
