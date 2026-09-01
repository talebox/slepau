<!--
	The lightbox. What the old details page got wrong is nameable: it opened
	as a form — the file subordinate to its metadata, half the screen a
	developer tool, and *two* viewers showing the same bytes. A viewer owes
	the opposite: the matter is the hero, the facts are on demand, and there
	is exactly one stage.

	- The stage fills the screen; ←/→ walks the grid you came from.
	- The inspector (sidebar / bottom sheet) holds facts, actions, versions.
	- The query editor survives as "Transform", collapsed: one input that
	  changes what the stage shows — and what "Copy link" carries.
-->
<script>
  import { debounce } from "@utils/timeout"
  import Media from "./Media.svelte"
  import Takeover from "@comps/Takeover.svelte"
  import { editing_id$, db, make_query, actions, view_list$ } from "./store"
  import { bytes_to_pretty } from "@utils/utils"
  import { duration_pretty, kind_of, probe_of } from "@utils/media"
  import { share_origin } from "@utils/origin"
  import { app_href } from "@stores/registry"
  import { at } from "./base"
  import { used_by_shape, spot_path, spot_label } from "./refs"
  import notifications from "../../common/stores/notifications"
  export let id = undefined

  $: _id = id || $editing_id$

  $: media$ = _id && db.subscribeTo(`media/${_id}`)
  $: view = media$ && $media$
  // Hold the last view while the next is in flight: a fresh subscription
  // starts undefined for a round-trip, and letting that unmount the whole
  // lightbox flickers every walk to a not-yet-fetched item. The stage
  // (Media's own gate) swaps only once the new view *and* its first paint
  // are ready; closing still clears.
  let media
  $: if (view) media = view
  $: if (!_id) media = undefined
  // …but not forever: an id that never answers (just deleted, not yours)
  // would pin the old item on stage for good. Give the reply a fair wait,
  // then let go — same as before the hold, the lightbox closes.
  let hold_timer
  $: {
    clearTimeout(hold_timer)
    if (_id && media && media.id !== _id)
      hold_timer = setTimeout(() => {
        if (media && media.id !== _id) media = undefined
      }, 5000)
  }
  $: kind = kind_of(media)

  // The transform drives the one stage — no second viewer
  let query = ""
  let query_typed = ""
  let query_pending = false

  // Reset the transform when switching items
  let last_id
  $: if (_id !== last_id) {
    last_id = _id
    query = ""
    query_typed = ""
    query_pending = false
  }

  function apply_query() {
    query = query_typed
    query_pending = false
  }
  function on_query_input() {
    query_pending = true
    debounce(apply_query, 600, "query")
  }
  function on_query_keydown(e) {
    if (e.key === "Enter") apply_query()
  }

  function copy_path() {
    // A link is for pasting elsewhere, so it's absolute — a bare path only
    // means something to this app. `share_origin`, not `location.origin`:
    // in the app the page's origin is the webview's, which nobody else
    // can open.
    navigator.clipboard
      .writeText(
        new URL(`/media/media/${media.id}${make_query(query)}`, share_origin())
          .href
      )
      .then(
        () => notifications.add("Link copied."),
        () => notifications.addError("Couldn't copy, select it by hand.")
      )
  }
  function close() {
    $editing_id$ = undefined
  }

  // Which wing it lives in. The backend's words (`tier`, `curated`,
  // `kept`) never reach the screen — here it's "on display" / "stowed".
  $: stowed = media?.tier === "kept"
  function flip_place() {
    actions.media.patch({ id: media.id, tier: stowed ? "curated" : "kept" })
  }

  // The record's conscience — who uses it ("Used by"), where its bytes
  // came from ("From"). Two quiet reads per item; a failure renders
  // nothing, because an inspector line is never worth an error box.
  let used_by // {named: [{id, title}], more} — set once the titles are in
  let spots = []
  let conscience_id
  $: {
    if (_id !== conscience_id) {
      conscience_id = _id
      used_by = undefined
      spots = []
      if (_id) load_conscience(_id)
    }
  }
  async function load_conscience(id) {
    actions.media
      .spots_of(id)
      .then((v) => {
        if (id === conscience_id) spots = v.spots ?? []
      })
      .catch(() => {})
    try {
      const shape = used_by_shape(await actions.media.refs_of(id))
      const named = await Promise.all(
        shape.named.map((cid) =>
          actions.media.note_title(cid).then((title) => ({ id: cid, title }))
        )
      )
      if (id === conscience_id) used_by = { named, more: shape.more }
    } catch {}
  }

  // Walk the grid without going back to it. Only when we were opened
  // *from* the grid — a fixed `id` prop means someone embedded us.
  $: list = $view_list$
  $: idx = list.indexOf(_id)
  $: can_walk = !id && idx >= 0 && list.length > 1
  function go(d) {
    const next = list[idx + d]
    if (next) $editing_id$ = next
  }

  function on_key(e) {
    if (e.key === "Escape") {
      close()
      e.stopPropagation()
      return
    }
    // Arrows keep their meaning inside a field or a player's controls
    const tag = document.activeElement?.tagName
    if (tag === "INPUT" || tag === "TEXTAREA" || tag === "VIDEO" || tag === "AUDIO")
      return
    if (!can_walk) return
    if (e.key === "ArrowLeft") go(-1)
    else if (e.key === "ArrowRight") go(1)
  }

  let name_input
  $: name = media?.name
  $: {
    // While you're typing, the input is the truth — the debounced patch's
    // own reply would otherwise snap the text back mid-word.
    if (media && name_input && document.activeElement !== name_input)
      name_input.value = media.name ?? ""
  }
  function on_name_input(e) {
    name = e.target.value
    // Not while a walk's new view is in flight — `media` is still the held
    // previous item, and a rename would land on it.
    if (!media || media.id !== _id) return
    debounce(() => actions.media.patch({ id: media.id, name }), 200, media.id)
  }

  // What the server measured once, so this view can stop inferring it from a
  // mime type. Only the facts that exist for this kind are listed — a document
  // has pages and no pixel size, a raw has neither, and printing `null` for
  // the rest would read like a bug.
  const bits_pretty = (bits) =>
    bits > 0 ? `${(bits / 1000).toFixed(0)}k` : undefined

  $: probe = probe_of(media)
  $: facts = media
    ? [
        ["kind", kind !== "unknown" ? kind : undefined],
        [
          "size",
          probe?.width > 0 &&
            probe?.height > 0 &&
            `${probe.width} × ${probe.height}`,
        ],
        ["length", duration_pretty(probe?.duration)],
        ["pages", probe?.pages],
        ["fps", probe?.fps && probe.fps.toFixed(2).replace(/\.00$/, "")],
        ["video", probe?.c_v],
        ["audio", probe?.c_a || (probe?.has_audio ? "yes" : undefined)],
        ["bitrate", bits_pretty(probe?.b_v) ?? bits_pretty(probe?.b_a)],
        ["cover art", probe?.has_cover ? "yes" : undefined],
        ["file", bytes_to_pretty(media.meta?.size)],
        ["mime", media.meta?.type || undefined],
      ].filter(([, v]) => v !== undefined && v !== null && v !== false)
    : []
</script>

<svelte:window on:keydown={on_key} />

{#if media}
  <!-- This is the screen while it is up, so the machine takes a berth
       (docs/ui/chrome.md) — the header is a name you type in and a close button
       you have to hit, and neither can share the corner with a gear. It stays
       on screen there: renames and shares land from in here, and a save with
       nothing to show for it is the thing the berth exists to avoid. The house
       default until this lightbox names its own bare corner. -->
  <Takeover />
  <div class="lightbox">
    <header>
      <input
        class="name"
        placeholder="A name"
        title="Rename"
        bind:this={name_input}
        on:input={on_name_input}
      />
      <code class="id">{media.id}</code>
      <button class="close" title="Close (Esc)" on:click={close}>✕</button>
    </header>

    <div class="body">
      <div
        class="stage"
        on:click={(e) => e.target === e.currentTarget && close()}
      >
        <div class="stage-media">
          <!-- Scrub previews only here: minting a storyboard sheet is a
               transform, so it needs an account — the owner builds it by
               watching, exactly like a crop.
               `sizes` mirrors .body's grid (the inspector takes 340px past
               900px): it's what lets the browser take the 1000 rung off the
               stage's srcset when that's all this screen actually needs. -->
          <Media
            {media}
            {query}
            sizes="(min-width: 900px) calc(100vw - 340px), 100vw"
            scrub
            grid={kind === "unknown"}
          />
        </div>
        {#if can_walk}
          <button
            class="walk prev"
            title="Previous (←)"
            disabled={idx <= 0}
            on:click={() => go(-1)}>‹</button
          >
          <button
            class="walk next"
            title="Next (→)"
            disabled={idx >= list.length - 1}
            on:click={() => go(1)}>›</button
          >
        {/if}
        {#if query_pending}
          <span class="applying">Applying…</span>
        {/if}
      </div>

      <aside class="inspector">
        {#if facts.length}
          <p class="facts">
            {#each facts as [fact, value] (fact)}
              <span><small>{fact}</small> <b>{value}</b></span>
            {/each}
          </p>
        {/if}

        <div class="actions">
          <!-- `raw`: a download is taking your bytes back, not the web-friendly
               conversion the viewer streams -->
          <a
            href="/media/media/{media.id}?raw=true"
            download={media.name || media.id}
            title="The original file, exactly as uploaded"
          >
            <button>Download</button>
          </a>
          <button
            on:click={copy_path}
            title="A link to this view{query ? ', transform included' : ''}"
            >Copy link</button
          >
        </div>

        <!-- Which wing of the house it lives in — a state line and one
             flip, not a form field. The wall (a stowed record has no share
             bit at all) is the server's; this just says it warmly. -->
        <div class="place">
          <span class="where">{stowed ? "Stowed" : "On display"}</span>
          <button on:click={flip_place}
            >{stowed ? "Put on display" : "Stow"}</button
          >
        </div>
        <p class="hint">
          {#if stowed}
            Tucked away, yours alone. Put it on display and it joins your
            gallery.
          {:else}
            In your gallery. Stowing tucks it away, just for you — any share
            link quietly stops working.
          {/if}
        </p>

        <!-- The public tier, from the owner's side. Off means a logged-out
             request gets a 404 no matter who has the id; on means anyone
             with the link can read the original and whatever conversions
             already exist — their requests never build new ones. This is
             also what a picture inside a public note needs. Stowed records
             have no checkbox to offer: the server refuses the patch. -->
        {#if stowed}
          <p class="hint">To share it, put it on display first.</p>
        {:else}
          <label class="share">
            <input
              type="checkbox"
              checked={!!media.shared}
              on:change={(e) =>
                actions.media.patch({ id: media.id, shared: e.target.checked })}
            />
            Share with a link
          </label>
          <p class="hint">
            {#if media.shared}
              Anyone with the link can view this — no login needed. Turn it off
              and the link goes back to answering "not found".
            {:else}
              This file is yours alone: its link answers "not found" to anyone
              logged out. Turn this on to make the link viewable — a picture in
              a public note needs it too.
            {/if}
          </p>
        {/if}

        <!-- Backlinks: the notes still pointing here. Cross-island links,
             so plain <a> via app_href — never navigate() (AGENTS.md,
             "Shell & island navigation"). Names capped by refs.js. -->
        {#if used_by?.named.length}
          <p class="refs">
            Used by{#each used_by.named as n, i (n.id)}{i
                ? ", "
                : " "}{#if n.title}<a
                  href={app_href("chunk", `/app/edit/${n.id}`)}>"{n.title}"</a
                >{:else}a note you can't see{/if}{/each}{#if used_by.more}
              …and {used_by.more} more{/if}.
          </p>
        {:else if used_by?.more}
          <p class="refs">
            Used in {used_by.more} other {used_by.more === 1
              ? "place"
              : "places"}.
          </p>
        {/if}

        <!-- Provenance: where the bytes sit in your machines' trees.
             Same-island links into the Machines tool; the click closes the
             lightbox so the tool isn't opened underneath it. Uploads have
             no spots, and that absence renders nothing — it's normal. -->
        {#if spots.length}
          <div class="spots">
            <p class="from">
              From
              <a href={at(spot_path(spots[0]))} on:click={close}
                >{spot_label(spots[0])}</a
              >
            </p>
            {#if spots.length > 1}
              <details class="more-spots">
                <summary
                  >…and {spots.length - 1} more {spots.length === 2
                    ? "place"
                    : "places"}</summary
                >
                {#each spots.slice(1) as s (s.entry)}
                  <p class="from">
                    From
                    <a href={at(spot_path(s))} on:click={close}
                      >{spot_label(s)}</a
                    >
                  </p>
                {/each}
              </details>
            {/if}
          </div>
        {/if}

        <details>
          <summary>
            <b>Versions</b>
            <code
              >{Object.values(media.versions).length} built, {Object.values(
                media.versions
              ).reduce((a, v) => a + v.count, 0)} hits</code
            >
          </summary>
          {#each Object.entries(media.versions) as [version, info] (version)}
            <div class="version">
              <code>{version}</code>
              {info.meta.type}
              {#if info.error}
                <b class="failed" title={info.error}>Failed ⚠️</b>
              {:else}
                <b>{info.time.toFixed(1)}s {bytes_to_pretty(info.meta.size)}</b>
                <small>{info.count} hits</small>
              {/if}
            </div>
          {:else}
            <div>No conversions yet.</div>
          {/each}
          <small class="hash">hash: {media.meta.hash}</small>
          {#if !probe}
            <small
              >Not probed yet — legacy uploads are swept in the background, and
              anything served from here heals at its first conversion.</small
            >
          {/if}
        </details>

        <details>
          <summary>
            <b>Transform</b>
            {#if query}<code>{query}</code>{/if}
          </summary>
          <input
            bind:value={query_typed}
            on:input={on_query_input}
            on:keydown={on_query_keydown}
            on:blur={apply_query}
            placeholder="max=800x&type=auto"
          />
          <p class="hint">
            Changes what the stage shows — and what Copy link carries. Try
            <code>max=800x</code>, <code>crop=800x600+10+20</code>,
            <code>ss=50%</code>, <code>cut=10-20</code>, <code>page=2</code>.
          </p>
        </details>
      </aside>
    </div>
  </div>
{/if}

<style>
  .lightbox {
    position: fixed;
    inset: 0;
    z-index: 2;
    display: grid;
    grid-template-rows: auto minmax(0, 1fr);
    /* An `auto` column floors at its content's min-content width, and the
       header carries a nowrap id — so on a phone the single column grew
       past the screen and took the whole panel with it, header and body
       clipped off the right edge. Say the column may shrink. */
    grid-template-columns: minmax(0, 1fr);
    background: var(--background-body);
  }
  header {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 6px 12px;
    border-bottom: 1px solid var(--border);
  }
  .name {
    flex: 1;
    min-width: 0;
    font-size: 1.1em;
    font-weight: bold;
    background: none;
    border: none;
    border-bottom: 1px dashed transparent;
    border-radius: 0;
    padding: 4px 0;
    margin: 0;
  }
  .name:hover,
  .name:focus {
    border-bottom-color: var(--border);
  }
  .id {
    color: var(--text-muted);
    white-space: nowrap;
  }
  .close {
    background: none;
    border: none;
    font-size: 1.2em;
    padding: 4px 10px;
    cursor: pointer;
  }

  .body {
    display: grid;
    grid-template-rows: minmax(0, 1fr) auto;
    min-height: 0;
  }
  @media (min-width: 900px) {
    .body {
      grid-template-rows: none;
      grid-template-columns: minmax(0, 1fr) 340px;
    }
  }

  .stage {
    position: relative;
    background: #000;
    display: grid;
    padding: 8px;
    min-height: 0;
  }
  .stage-media {
    position: relative;
    min-height: 0;
    display: grid;
    grid-template-rows: minmax(0, 1fr);
    /* The stage is black; a placeholder here keys off that, not the page */
    --place-bg: #0c0c0c;
    --place-fg: #9a9a9a;
  }

  .walk {
    position: absolute;
    top: 50%;
    transform: translateY(-50%);
    width: 44px;
    height: 64px;
    display: flex;
    align-items: center;
    justify-content: center;
    font-size: 2em;
    line-height: 1;
    color: #fff;
    background: #0006;
    border: none;
    border-radius: 6px;
    cursor: pointer;
  }
  .walk:hover:not(:disabled) {
    background: #000a;
  }
  .walk:disabled {
    opacity: 0.25;
    cursor: default;
  }
  .walk.prev {
    left: 8px;
  }
  .walk.next {
    right: 8px;
  }
  .applying {
    position: absolute;
    left: 50%;
    bottom: 12px;
    transform: translateX(-50%);
    padding: 2px 10px;
    font-size: 0.85em;
    color: #fff;
    background: #000a;
    border-radius: 999px;
    pointer-events: none;
  }

  .inspector {
    min-height: 0;
    max-height: 45vh;
    overflow-y: auto;
    padding: 10px 14px;
    border-top: 1px solid var(--border);
  }
  @media (min-width: 900px) {
    .inspector {
      max-height: none;
      border-top: none;
      border-left: 1px solid var(--border);
    }
  }

  .facts {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 12px;
    margin-block: 0.4em;
  }
  .facts small {
    opacity: 0.7;
  }
  .actions {
    display: flex;
    gap: 8px;
    align-items: center;
    margin-block: 0.4em;
  }
  .share {
    display: block;
    margin-block: 0.6em;
  }
  .share input {
    width: auto;
  }
  .place {
    display: flex;
    align-items: center;
    gap: 10px;
    margin-block: 0.6em;
  }
  .where {
    font-size: 0.85em;
    padding: 1px 10px;
    border: 1px solid var(--border);
    border-radius: 999px;
    color: var(--text-muted);
    white-space: nowrap;
  }
  .refs,
  .spots {
    font-size: 0.9em;
    margin-block: 0.6em;
  }
  .from {
    margin-block: 0.2em;
  }
  .more-spots {
    margin-block: 0.2em;
  }
  .more-spots summary {
    cursor: pointer;
    color: var(--text-muted);
  }
  details {
    margin-block: 0.6em;
  }
  details input {
    width: 100%;
  }
  .version code {
    word-break: break-all;
  }
  .failed {
    color: #b93737;
    cursor: help;
  }
  .hash {
    display: block;
    color: var(--text-muted);
    word-break: break-all;
    margin-top: 0.4em;
  }
  .hint {
    font-size: 0.85em;
    color: var(--text-muted);
    margin-block: 0.4em;
  }
</style>
