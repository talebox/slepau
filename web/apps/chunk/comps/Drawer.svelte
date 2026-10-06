<script>
  /**
   * Chunk's drawer: chunk's own views, and nothing else.
   *
   * It used to also carry a user card, Settings and Logout — which are the
   * same in every island, so they moved to the one identity card
   * (`@comps/Identity.svelte`), and behind a standalone door the chrome's
   * drawer mounts that card itself. What's left is what only chunk can offer.
   *
   * **A move closes the drawer.** The panel is mounted across every route
   * (`pages/Views.svelte:40`), so a row tapped from inside it used to land
   * the next page *behind* the open panel and its backdrop. Closing on a move
   * is the shell's own rule for its launcher (`apps/talebox/shell.js::move`
   * announces `shell:moved` for it, `apps/talebox/Shell.svelte` closes on
   * that) — and it is repeated here rather than heard, because that same file's
   * `cross` returns early for an island's *internal* move: `shell:moved` never
   * fires for a chunk route change, so the announcement chunk would need is one
   * it never gets.
   *
   * Any move, where the scroller resets only on a new path (`../route.js`):
   * the row for the page you are on is a door too, and a panel left standing
   * after one is tapped is the same bug.
   */
  import { onDestroy } from "svelte"
  import { at } from "../base"
  import { globalHistory, navigate } from "routing"
  import { conflicts$, local_settings$ } from "../store"
  import Drawer from "@comps/Drawer.svelte"

  /** The common drawer's own state (`@comps/Drawer.svelte`), bound so a move
      can close it. */
  let open = false
  onDestroy(globalHistory.listen(() => (open = false)))

  $: conflict_count = Array.isArray($conflicts$) ? $conflicts$.length : 0

  function toggle_fullscreen() {
    if (!document.fullscreenElement) {
      document.body.requestFullscreen()
    } else {
      document.exitFullscreen()
    }
  }
</script>

<Drawer bind:open>
  <div style="flex-grow: 1;" />
  <button class="menu" on:click={() => navigate(at("/notes/"))}>
    <svg fill="currentColor" viewBox="0 0 16 16" class="icon">
      <path
        d="M5 10.5a.5.5 0 0 1 .5-.5h2a.5.5 0 0 1 0 1h-2a.5.5 0 0 1-.5-.5zm0-2a.5.5 0 0 1 .5-.5h5a.5.5 0 0 1 0 1h-5a.5.5 0 0 1-.5-.5zm0-2a.5.5 0 0 1 .5-.5h5a.5.5 0 0 1 0 1h-5a.5.5 0 0 1-.5-.5zm0-2a.5.5 0 0 1 .5-.5h5a.5.5 0 0 1 0 1h-5a.5.5 0 0 1-.5-.5z"
      />
      <path
        d="M3 0h10a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H3a2 2 0 0 1-2-2v-1h1v1a1 1 0 0 0 1 1h10a1 1 0 0 0 1-1V2a1 1 0 0 0-1-1H3a1 1 0 0 0-1 1v1H1V2a2 2 0 0 1 2-2z"
      />
      <path
        d="M1 5v-.5a.5.5 0 0 1 1 0V5h.5a.5.5 0 0 1 0 1h-2a.5.5 0 0 1 0-1H1zm0 3v-.5a.5.5 0 0 1 1 0V8h.5a.5.5 0 0 1 0 1h-2a.5.5 0 0 1 0-1H1zm0 3v-.5a.5.5 0 0 1 1 0v.5h.5a.5.5 0 0 1 0 1h-2a.5.5 0 0 1 0-1H1z"
      />
    </svg>
    Notes</button
  >
  <!-- <button
			class="menu experimental"
			on:click={() => navigate("/app/calendar/")}
		>
			Calendar</button
		> -->
  <!-- <button class="menu experimental" on:click={() => navigate(at("/alarms/"))}>
    Alarms</button
  > -->
  <button class="menu" on:click={() => navigate(at("/clock/"))}>
    Clock</button
  >
  <button class="menu" on:click={() => navigate(at("/table/"))}>
    Table</button
  >

  <button class="menu" on:click={() => navigate(at("/well/"))}>
    <!-- <span class="icon">🕳️</span>  -->
    <svg fill="currentColor" viewBox="0 0 16 16" class="icon">
      <path
        d="M6.354 5.5H4a3 3 0 0 0 0 6h3a3 3 0 0 0 2.83-4H9c-.086 0-.17.01-.25.031A2 2 0 0 1 7 10.5H4a2 2 0 1 1 0-4h1.535c.218-.376.495-.714.82-1z"
      />
      <path
        d="M9 5.5a3 3 0 0 0-2.83 4h1.098A2 2 0 0 1 9 6.5h3a2 2 0 1 1 0 4h-1.535a4.02 4.02 0 0 1-.82 1H12a3 3 0 1 0 0-6H9z"
      />
    </svg>
    Well</button
  >
  {#if conflict_count}
    <button class="menu" on:click={() => navigate(at("/conflicts"))}>
      <svg fill="currentColor" viewBox="0 0 16 16" class="icon">
        <path
          d="M7.938 2.016A.13.13 0 0 1 8.002 2a.13.13 0 0 1 .063.016.146.146 0 0 1 .054.057l6.857 11.667c.036.06.035.124.002.183a.163.163 0 0 1-.054.06.116.116 0 0 1-.066.017H1.146a.115.115 0 0 1-.066-.017.163.163 0 0 1-.054-.06.176.176 0 0 1 .002-.183L7.884 2.073a.147.147 0 0 1 .054-.057zm1.044-.45a1.13 1.13 0 0 0-1.96 0L.165 13.233c-.457.778.091 1.767.98 1.767h13.713c.889 0 1.437-.99.98-1.767L8.982 1.566z"
        />
        <path
          d="M7.002 12a1 1 0 1 1 2 0 1 1 0 0 1-2 0zM7.1 5.995a.905.905 0 1 1 1.8 0l-.35 3.507a.552.552 0 0 1-1.1 0L7.1 5.995z"
        />
      </svg>
      Conflicts <span class="badge">{conflict_count}</span></button
    >
  {/if}

  <button class="menu" on:click={() => navigate(at("/graph/"))}>
    <svg fill="currentColor" viewBox="0 0 16 16" class="icon">
      <path
        fill-rule="evenodd"
        d="M6 3.5A1.5 1.5 0 0 1 7.5 2h1A1.5 1.5 0 0 1 10 3.5v1A1.5 1.5 0 0 1 8.5 6v1H11a.5.5 0 0 1 .5.5v1a.5.5 0 0 1-1 0V8h-5v.5a.5.5 0 0 1-1 0v-1A.5.5 0 0 1 5 7h2.5V6A1.5 1.5 0 0 1 6 4.5v-1zM8.5 5a.5.5 0 0 0 .5-.5v-1a.5.5 0 0 0-.5-.5h-1a.5.5 0 0 0-.5.5v1a.5.5 0 0 0 .5.5h1zM3 11.5A1.5 1.5 0 0 1 4.5 10h1A1.5 1.5 0 0 1 7 11.5v1A1.5 1.5 0 0 1 5.5 14h-1A1.5 1.5 0 0 1 3 12.5v-1zm1.5-.5a.5.5 0 0 0-.5.5v1a.5.5 0 0 0 .5.5h1a.5.5 0 0 0 .5-.5v-1a.5.5 0 0 0-.5-.5h-1zm4.5.5a1.5 1.5 0 0 1 1.5-1.5h1a1.5 1.5 0 0 1 1.5 1.5v1a1.5 1.5 0 0 1-1.5 1.5h-1A1.5 1.5 0 0 1 9 12.5v-1zm1.5-.5a.5.5 0 0 0-.5.5v1a.5.5 0 0 0 .5.5h1a.5.5 0 0 0 .5-.5v-1a.5.5 0 0 0-.5-.5h-1z"
      />
    </svg>
    Graph</button
  >

  <button class="menu" on:click={() => navigate(at("/trash"))}>
    <svg fill="currentColor" viewBox="0 0 16 16" class="icon">
      <path
        d="M5.5 5.5A.5.5 0 0 1 6 6v6a.5.5 0 0 1-1 0V6a.5.5 0 0 1 .5-.5zm2.5 0a.5.5 0 0 1 .5.5v6a.5.5 0 0 1-1 0V6a.5.5 0 0 1 .5-.5zm3 .5a.5.5 0 0 0-1 0v6a.5.5 0 0 0 1 0V6z"
      />
      <path
        fill-rule="evenodd"
        d="M14.5 3a1 1 0 0 1-1 1H13v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V4h-.5a1 1 0 0 1-1-1V2a1 1 0 0 1 1-1H6a1 1 0 0 1 1-1h2a1 1 0 0 1 1 1h3.5a1 1 0 0 1 1 1v1zM4.118 4 4 4.059V13a1 1 0 0 0 1 1h6a1 1 0 0 0 1-1V4.059L11.882 4H4.118zM2.5 3V2h11v1h-11z"
      />
    </svg>
    Trash</button
  >

  <!-- **The raw door, off the hot path.** The editor that opens is the field
       one; this whole-note textarea is a device setting, chosen here in the
       drawer, never on the editor screen. It is offered on every screen — the
       phone included (owner's ruling, 2026-09-25): this row is the backdoor
       from any device, and the width decides nothing about which editor you
       get (`Edit.svelte`'s `raw` is the setting alone). -->
  <button
    class="menu device"
    role="switch"
    aria-checked={$local_settings$.raw_editor}
    title="The raw textarea — the whole note, block and all"
    on:click={() => ($local_settings$.raw_editor = !$local_settings$.raw_editor)}
  >
    <svg fill="currentColor" viewBox="0 0 16 16" class="icon">
      <path
        d="M5.854 4.854a.5.5 0 1 0-.708-.708l-3.5 3.5a.5.5 0 0 0 0 .708l3.5 3.5a.5.5 0 0 0 .708-.708L2.707 8l3.147-3.146zm4.292 0a.5.5 0 0 1 .708-.708l3.5 3.5a.5.5 0 0 1 0 .708l-3.5 3.5a.5.5 0 0 1-.708-.708L13.293 8l-3.147-3.146z"
      />
    </svg>
    Raw editor
    <span class="switch" aria-hidden="true"><span class="thumb" aria-hidden="true"></span></span>
  </button>
  <slot slot="drawer_actions">
    <button class="fullscreen" on:click={toggle_fullscreen}>
      <svg fill="currentColor" viewBox="0 0 16 16" class="icon">
        <path
          fill-rule="evenodd"
          d="M5.828 10.172a.5.5 0 0 0-.707 0l-4.096 4.096V11.5a.5.5 0 0 0-1 0v3.975a.5.5 0 0 0 .5.5H4.5a.5.5 0 0 0 0-1H1.732l4.096-4.096a.5.5 0 0 0 0-.707zm4.344 0a.5.5 0 0 1 .707 0l4.096 4.096V11.5a.5.5 0 1 1 1 0v3.975a.5.5 0 0 1-.5.5H11.5a.5.5 0 0 1 0-1h2.768l-4.096-4.096a.5.5 0 0 1 0-.707zm0-4.344a.5.5 0 0 0 .707 0l4.096-4.096V4.5a.5.5 0 1 0 1 0V.525a.5.5 0 0 0-.5-.5H11.5a.5.5 0 0 0 0 1h2.768l-4.096 4.096a.5.5 0 0 0 0 .707zm-4.344 0a.5.5 0 0 1-.707 0L1.025 1.732V4.5a.5.5 0 0 1-1 0V.525a.5.5 0 0 1 .5-.5H4.5a.5.5 0 0 1 0 1H1.732l4.096 4.096a.5.5 0 0 1 0 .707z"
        />
      </svg>
    </button>
  </slot>
</Drawer>

<style>
  .menu {
    display: flex;
    align-items: center;
    transition: font-weight 400ms;
  }
  .menu:hover {
    font-weight: bold;
  }
  .menu .icon {
    display: inline-block;
    width: 2em;
  }
  .experimental {
    outline: 2px dashed #db28;
  }
  .badge {
    margin-left: 0.5em;
    padding: 0 0.5em;
    border-radius: 99px;
    font-size: 0.8em;
    background: #d2b42d;
    color: #000;
  }
  /* A device setting, kept apart from the doors: it changes the editor, not
     the page you are on. The row is a real switch (`role`/`aria-checked` on
     the button itself): the thumb's position and the track's colour carry
     the setting, and the button's own "Raw editor" is the name. */
  .device {
    margin-top: 0.6em;
    padding-top: 0.6em;
    border-top: 1px solid var(--border);
  }
  .switch {
    margin-left: auto;
    width: 2.2em;
    height: 1.2em;
    border-radius: 99px;
    background: var(--border);
    position: relative;
  }
  .thumb {
    position: absolute;
    top: 0.15em;
    left: 0.15em;
    width: 0.9em;
    height: 0.9em;
    border-radius: 50%;
    background: var(--text-muted);
    transition:
      transform 0.15s ease,
      background 0.15s ease;
  }
  [aria-checked="true"] .switch {
    background: var(--selection);
  }
  [aria-checked="true"] .thumb {
    transform: translateX(1em);
    background: var(--background);
  }
  @media (prefers-reduced-motion: reduce) {
    .switch,
    .thumb {
      transition: none;
    }
  }
</style>
