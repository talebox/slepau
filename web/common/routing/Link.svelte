<script>
  import { getContext, createEventDispatcher } from "svelte";
  import { ROUTER, LOCATION } from "./contexts.js";
  import { navigate } from "./history.js";
  import { resolve, shouldNavigate } from "./utils.js";
  import { IN_SHELL } from "@utils/base";
  import { REGISTRY, owns, match_route } from "@stores/registry";

  export let to = "#";
  export let replace = false;
  export let state = {};
  export let getProps = () => ({});

  const { base } = getContext(ROUTER);
  const location = getContext(LOCATION);
  const dispatch = createEventDispatcher();

  let href, isPartiallyCurrent, isCurrent, props;
  $: href = to === "/" ? $base.uri : resolve(to, $base.uri);
  $: isPartiallyCurrent = $location.pathname.startsWith(href);
  $: isCurrent = href === $location.pathname;
  $: ariaCurrent = isCurrent ? "page" : undefined;
  $: props = getProps({
    location: $location,
    href,
    isPartiallyCurrent,
    isCurrent
  });

  // Inside the shell, a <Link> into *another* island is the one link that
  // blanks the page: this router moves the URL, the island stays mounted with
  // no route for it, and the click never reaches the shell's delegator — the
  // preventDefault below is exactly what its `defaultPrevented` check keys
  // on. A cross-island link is a plain <a href> through `app_href` (AGENTS.md,
  // "Shell & island navigation"). Literal `to`s are refused before the build
  // by web/lint_islands.js; this refuses the ones only a browser can resolve
  // — in development only. Parcel folds NODE_ENV to a literal, so in
  // production the whole branch falls out of the bundle.
  const RULE =
    "Cross islands with a plain <a href={app_href(…)}>: <Link> and navigate() only move the URL and leave this island mounted — a blank page.";
  // The island a shell path belongs to, strictly: `match_route` alone would
  // hand an unowned path to home.
  const island_of = (path) =>
    REGISTRY.some((e) => owns(e, path)) ? match_route(path) : null;
  function crossing() {
    if (process.env.NODE_ENV !== "development" || !IN_SHELL) return null;
    const there = island_of(href);
    const here = island_of($location.pathname);
    return there && there !== here ? { here, there } : null;
  }

  function onClick(event) {
    dispatch("click", event);

    if (shouldNavigate(event)) {
      event.preventDefault();
      const cross = crossing();
      if (cross) {
        console.error(
          `<Link to=${JSON.stringify(to)}> reaches ${cross.there.name} from ${cross.here?.name ?? "outside"}. ${RULE}`
        );
        return;
      }
      // Don't push another entry to the history stack when the user
      // clicks on a Link to the page they are currently on.
      const shouldReplace = $location.pathname === href || replace;
      navigate(href, { state, replace: shouldReplace });
    }
  }
</script>

<a href="{href}" aria-current="{ariaCurrent}" on:click="{onClick}" {...props} {...$$restProps}>
  <slot></slot>
</a>
