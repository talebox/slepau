<!-- `a` is the one tag that exists in both namespaces, and a component's root
     has no parent to be inferred from: left alone, Svelte builds an *HTML*
     anchor and drops it into the <svg>, where it renders nothing. Every other
     part in here is unambiguous (`g`, `path`, `text`) and needs no such line. -->
<svelte:options namespace="svg" />

<script>
	/**
	 * The frame, as a target: the ring, or the racks it unrolls into.
	 *
	 * An `<a>` rather than a `<g>`, and the whole band is inside it — the racks
	 * *are* the rim, the word is cut into the same metal, so there is one object
	 * and therefore one target. Inert without an `href`, exactly like a planet's
	 * anchor in "mark", which is why this is never a conditional wrapper: the
	 * DOM is the same shape whether the frame goes anywhere or not.
	 *
	 * The badge is deliberately *not* in here (see Host.svelte). Everything else
	 * the frame is made of is.
	 */
	/** where the frame goes, or null — the machine's own body, not a link */
	export let href = null;
	/** the entrance's fade, or null to leave opacity to whoever owns it */
	export let opacity = null;
</script>

<a
	class="frame"
	href={href ?? undefined}
	title={href ? "Talebox" : undefined}
	style={opacity == null ? undefined : `opacity:${opacity}`}
>
	<slot />
</a>

<style>
	/* Link hygiene (docs/ui/chrome.md). water.css's unqualified `a` rules reach
	   inside SVG too. The paints this guards are on the parts themselves (see
	   Rack.svelte and the ring in Gears.svelte) because that is where the metal
	   is; what belongs here is the anchor's own manners. */
	.frame,
	.frame:visited {
		color: inherit;
		text-decoration: none;
	}
	/* only when it actually goes somewhere — on home the frame is where you
	   already are, and a hand cursor over it would be a lie */
	.frame[href] {
		cursor: pointer;
	}
</style>
