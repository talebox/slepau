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
  import { fetchE, fetchJson } from "@utils/network"
  import { user_claims } from "@stores/user"
  import {
    taken_label,
    day_of,
    ts_of_when,
    when_label,
    by_label,
    reads_label,
    heard_excerpt,
    heard_rows,
    HEARD_EXCERPT,
  } from "./librarian"
  import { when_of, when_in, without, WHEN_HINT } from "./filing"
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
    more = false
    offer_when = null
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
    // Copying a link IS meaning to share it — a checkbox would only ask
    // what the copy already said, so it flips on quietly here. The
    // promotion rides along (tier is a cost tier, underwater by doctrine:
    // docs/anchor.md): the server's one-statement patch promotes and
    // publishes together, so the wall — no share bit on a kept record —
    // is never climbed, only walked around through the front door.
    if (!media.shared)
      actions.media.patch({ id: media.id, tier: "curated", shared: true })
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
        () => notifications.add("Link copied — anyone with it can view."),
        () => notifications.addError("Couldn't copy, select it by hand.")
      )
  }
  function close() {
    $editing_id$ = undefined
  }

  function flip_share() {
    // On: the same promote-and-publish statement Copy link uses. Off:
    // just the bit — unsharing never demotes anything anywhere.
    actions.media.patch(
      media.shared
        ? { id: media.id, shared: false }
        : { id: media.id, tier: "curated", shared: true }
    )
  }

  // The build pile, summed for the workbench line: one muted row with a
  // health dot instead of the old full-width section.
  $: v_list = media ? Object.values(media.versions) : []
  $: v_hits = v_list.reduce((a, v) => a + v.count, 0)
  $: v_failed = v_list.some((v) => v.error)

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

  // The librarian's word on this item (`GET /lanli/about`) — asked when
  // it opens and again on every `media/{id}` ping, so a told fact or a
  // fresh look lands without a reload. A 404 or no lanli on this box just
  // hides the block: the inspector never shows an error for it.
  let librarian
  let librarian_b3
  /** The whole transcript, unfolded — folds again on the next item. */
  let heard_open = false
  $: if (view && view.id === _id) load_librarian(view.meta?.b3)
  $: if (!_id) librarian = undefined
  $: _id, (heard_open = false)
  async function load_librarian(b3) {
    librarian_b3 = b3
    if (!b3) {
      librarian = undefined
      return
    }
    try {
      const v = await fetchE("/lanli/about", { query: { b3 } }).then((r) =>
        r.json()
      )
      if (librarian_b3 === b3) librarian = v
    } catch {
      if (librarian_b3 === b3) librarian = undefined
    }
  }

  // The date row: the one fact you may overrule. Noon UTC of the day you
  // pick, so the day survives every timezone (`librarian.js`).
  /** The fold at the bottom: everything else. */
  let more = false
  let date_editing = false
  let date_value = ""
  let date_id
  $: if (_id !== date_id) {
    date_id = _id
    date_editing = false
  }
  function edit_date() {
    date_value = media.taken?.ts ? day_of(media.taken.ts) : ""
    date_editing = true
  }
  function patch_taken(taken) {
    // The reply's own `media/{id}` ping refreshes the row
    fetchJson(`/media/media/${media.id}`, { method: "PATCH", body: { taken } })
      .then(() => (date_editing = false))
      .catch((e) => notifications.addError(`Couldn't save the date: ${e}`))
  }
  function save_date() {
    const ts = ts_of_when(when_of(date_value))
    if (ts === undefined) return notifications.addError("Say when — a year is enough.")
    patch_taken({ ts })
  }
  function clear_date() {
    patch_taken(null)
  }
  function take_offer() {
    const ts = ts_of_when(offer_when)
    offer_when = null
    if (ts !== undefined) patch_taken({ ts })
  }

  // Telling the librarian, in your words (`POST /lanli/told`), and taking
  // a word back (`DELETE /lanli/told/{id}` — only your own; the server
  // says so if not).
  let tell_text = ""
  let telling = false
  /** A when the last Tell carried, offered — never applied on its own. */
  let offer_when = null
  async function tell() {
    const text = tell_text.trim()
    const b3 = media?.meta?.b3
    if (!text || telling || !b3) return
    telling = true
    try {
      // A when in the words? The page reads it; the librarian only when
      // the page can't. The note kept is the what — the sentence without
      // its time words — and the date is an offer, one tap away.
      const found = when_in(text)
      let date = found?.date ?? null
      let note = found ? without(text, found.words) : text
      if (!found) {
        try {
          const r = await fetchJson("/lanli/when", { body: { text } }).then((v) => v.json())
          date = r?.date ?? null
          if (r?.note) note = r.note
        } catch {}
      }
      await fetchJson("/lanli/told", { body: { b3s: [b3], text: note } })
      tell_text = ""
      offer_when = date
      await load_librarian(b3)
    } catch (e) {
      notifications.addError(`Couldn't tell the librarian: ${e}`)
    }
    telling = false
  }
  function untell(told_id) {
    const b3 = media?.meta?.b3
    fetchJson(`/lanli/told/${told_id}`, { method: "DELETE" })
      .then(() => load_librarian(b3))
      .catch((e) => notifications.addError(`Couldn't take that back: ${e}`))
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
        <!-- Four lines and a row of buttons: what it is, when, where it
             sits, who can see it. Everything else waits behind More. -->
        <!-- What it is, in a line: the look's caption, else what the file
             says of itself (a track's title, artist, album) -->
        {#if librarian && librarian.b3 === media.meta?.b3 && (librarian.caption || librarian.tagged)}
          <p class="caption">{librarian.caption || librarian.tagged}</p>
        {/if}
        {#if librarian && librarian.b3 === media.meta?.b3 && librarian.told?.length}
          <p class="said">
            “{librarian.told[0].text}”
            <small>— {by_label(librarian.told[0].by, user_claims.user)}</small>
          </p>
        {/if}

        <dl class="lines">
          <dt>When</dt>
          <dd class="when">
          {#if date_editing}
            <input
              type="text"
              placeholder={WHEN_HINT}
              bind:value={date_value}
              on:keydown={(e) => e.key === "Enter" && save_date()}
            />
            <small class="parsed">
              {#if date_value.trim()}
                {when_of(date_value) ? `Parsed: ${when_of(date_value)}` : "Not a date I can read yet."}
              {:else}
                A year will do.
              {/if}
            </small>
            <span class="row">
              <button on:click={save_date}>Save</button>
              {#if media.taken}
                <button on:click={clear_date} title="Back to what the camera or the name says"
                  >Clear</button
                >
              {/if}
              <button class="quiet" on:click={() => (date_editing = false)}>Cancel</button>
            </span>
          {:else}
            <span>{taken_label(media.taken)}</span>
            <button class="act" on:click={edit_date} title="Set it by hand"
              >{media.taken ? "Edit" : "Set one"}</button
            >
          {/if}
          </dd>
          {#if spots.length}
            <dt>From</dt>
            <dd class="from">
              <a href={at(spot_path(spots[0]))} on:click={close}>{spot_label(spots[0])}</a>
              {#if spots.length > 1}<small>+{spots.length - 1}</small>{/if}
            </dd>
          {/if}
          {#if librarian && librarian.b3 === media.meta?.b3}
            <dt>Tell</dt>
            <dd>
              <form class="tell" on:submit|preventDefault={tell}>
                <input placeholder="What, who, when…" maxlength="2000" bind:value={tell_text} />
                <button type="submit" disabled={!tell_text.trim() || telling}>Send</button>
              </form>
              {#if offer_when}
                <button class="act offer" on:click={take_offer}
                  >Date it {offer_when}</button
                >
              {/if}
            </dd>
          {/if}
        </dl>

        <div class="bar">
          <button
            class="chip"
            class:on={media.shared}
            on:click={flip_share}
            title={media.shared
              ? "Anyone with the link can view — click to make it yours alone"
              : "Yours alone — copying the link shares it; click to share now"}
          >
            <span class="dot" />
            {media.shared ? "Link is live" : "Private"}
          </button>
          <button
            on:click={copy_path}
            title="Copy a link to this view{query ? ', transform included' : ''} — copying also turns sharing on"
            >Copy link</button
          >
          <a
            href="/media/media/{media.id}?raw=true"
            download={media.name || media.id}
            title="The original file, exactly as uploaded"
          >
            <button>Download</button>
          </a>
        </div>

        <!-- The fold: everything else, another thing entirely, below a rule -->
        <div class="fold">
          <button class="quiet" on:click={() => (more = !more)}>{more ? "Less ▴" : "More ▾"}</button>
        </div>

        {#if more}
          <div class="more">
            {#if librarian && librarian.b3 === media.meta?.b3}
              {@const reads = reads_label(librarian.seen_text)}
              {#if librarian.tags?.length}
                <p class="tags">
                  {#each librarian.tags as tag (tag)}
                    <span class="tag">{tag}</span>
                  {/each}
                </p>
              {/if}
              {#if reads}
                <p class="reads"><small>Read as:</small> {reads}</p>
              {/if}
              {#if librarian.tagged && librarian.caption}
                <p class="reads"><small>Tagged:</small> {librarian.tagged}</p>
              {/if}
              {#if librarian.heard}
                <!-- The first minute's words: an excerpt, and all of it on
                     request, in a box that grows with the text -->
                <div class="reads heard">
                  <small>Heard as:</small>
                  {#if heard_open}
                    <textarea readonly rows={heard_rows(librarian.heard)}>{librarian.heard}</textarea>
                  {:else}
                    <span>“{heard_excerpt(librarian.heard)}”</span>
                  {/if}
                  {#if librarian.heard.length > HEARD_EXCERPT}
                    <button class="quiet" on:click={() => (heard_open = !heard_open)}>
                      {heard_open ? "Less" : "All of it"}
                    </button>
                  {/if}
                </div>
              {/if}
              {#if librarian.when_guess && !media.taken}
                <p class="guess">{when_label(librarian.when_guess)}</p>
              {/if}
              {#if librarian.told?.length > 1 || (librarian.told?.length && librarian.told[0].by === user_claims.user)}
                <ul class="told">
                  {#each librarian.told as t (t.id)}
                    <li>
                      <span>{t.text}</span>
                      <small>— {by_label(t.by, user_claims.user)}</small>
                      {#if t.by === user_claims.user}
                        <button class="untell" title="Take it back" on:click={() => untell(t.id)}
                          >✕</button
                        >
                      {/if}
                    </li>
                  {/each}
                </ul>
              {/if}
            {/if}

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
                Used in {used_by.more} other {used_by.more === 1 ? "place" : "places"}.
              </p>
            {/if}

            {#if spots.length > 1}
              {#each spots.slice(1) as sp (sp.entry)}
                <p class="from">
                  Also at <a href={at(spot_path(sp))} on:click={close}>{spot_label(sp)}</a>
                </p>
              {/each}
            {/if}

            {#if facts.length}
              <p class="facts">
                {#each facts as [fact, value] (fact)}
                  <span><small>{fact}</small> <b>{value}</b></span>
                {/each}
              </p>
            {/if}

        <div class="dev">
          <details>
            <summary
              ><span class="dot" class:bad={v_failed} />{v_list.length} built · {v_hits}
              hits</summary
            >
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
                >Not probed yet — legacy uploads are swept in the background,
                and anything served from here heals at its first conversion.</small
              >
            {/if}
          </details>

          <details>
            <summary
              >Transform{#if query}
                <code>{query}</code>{/if}</summary
            >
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
        </div>
          </div>
        {/if}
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
  /* Sections: one thought each, a hairline between them, the quiet
     register throughout — small type, the muted colour, the same pill the
     state chip wears. */
  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 8px;
  }
  /* The date field has the whole line: nothing shares it, nothing
     squeezes it. */
  .when input {
    display: block;
    width: 100%;
    box-sizing: border-box;
    margin: 0.2em 0;
  }
  .when .parsed {
    display: block;
    margin-bottom: 0.3em;
  }
  .when button,
  .tell button {
    margin: 0;
    padding: 2px 10px;
    font-size: 0.85em;
  }
  .quiet {
    background: none;
    border: none;
    color: var(--text-muted);
    cursor: pointer;
  }
  .quiet:hover {
    color: var(--text-main);
  }
  .tags {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }
  .tag {
    padding: 1px 10px;
    font-size: 0.85em;
    border: 1px solid var(--border);
    border-radius: 999px;
    color: var(--text-muted);
    white-space: nowrap;
  }
  .reads small,
  .guess {
    color: var(--text-muted);
  }
  .heard {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 4px 6px;
    margin: 0;
  }
  .heard span {
    font-style: italic;
  }
  .heard textarea {
    width: 100%;
    box-sizing: border-box;
    font: inherit;
    font-size: 0.9em;
    line-height: 1.4;
    resize: vertical;
    padding: 6px 8px;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: transparent;
    color: inherit;
  }
  .heard button {
    font-size: 0.85em;
    padding: 0 6px;
  }
  .tell {
    display: flex;
    gap: 6px;
    margin-block: 0.4em;
  }
  .tell input {
    flex: 1;
    min-width: 0;
    margin: 0;
  }
  .told {
    list-style: none;
    padding: 0;
    margin-block: 0.3em;
  }
  .told li {
    display: flex;
    align-items: baseline;
    gap: 6px;
    margin-block: 0.2em;
  }
  .told li span {
    flex: 1;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .told small {
    color: var(--text-muted);
    white-space: nowrap;
  }
  .untell {
    margin: 0;
    padding: 0 4px;
    background: none;
    border: none;
    color: var(--text-muted);
    cursor: pointer;
  }
  .untell:hover {
    color: var(--text-main);
  }
  /* The doing zone: two equal buttons, then the state chips — one column
     rhythm instead of the old ragged widths. */
  /* A chip is the state and the flip in one: outline pill, muted when the
     thing is yours alone, --tone-ok when eyes are on it (the same green
     the whole selection story uses). */
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    margin: 0;
    padding: 3px 12px;
    font-size: 0.85em;
    background: none;
    border: 1px solid var(--border);
    border-radius: 999px;
    color: var(--text-muted);
    white-space: nowrap;
    cursor: pointer;
  }
  .chip:hover {
    border-color: var(--focus);
    color: var(--text-main);
  }
  .chip.on {
    color: var(--tone-ok);
    border-color: var(--tone-ok);
  }
  .dot {
    display: inline-block;
    flex: none;
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--tone-ok);
  }
  .chip:not(.on) .dot {
    background: var(--border);
  }
  .dot.bad {
    background: var(--tone-bad);
  }
  .refs,
  .from {
    margin-block: 0.2em;
  }
  details {
    margin-block: 0.6em;
  }
  details input {
    width: 100%;
  }
  /* The workbench: dev-facing, so it whispers — small, muted, fenced off
     by the one border, at the end of the column. */
  .dev {
    margin-top: 1.2em;
    padding-top: 0.6em;
    border-top: 1px solid var(--border);
    font-size: 0.8em;
    color: var(--text-muted);
  }
  .dev details {
    margin-block: 0.4em;
  }
  .dev summary {
    cursor: pointer;
  }
  .dev summary .dot {
    margin-right: 6px;
    vertical-align: baseline;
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

  /* The lean inspector: four lines and a row. The quiet register — small
     type, the muted colour — everywhere but the caption. */
  .caption {
    margin: 0.4em 0 0.2em;
    line-height: 1.35;
  }
  .said {
    margin: 0.2em 0;
    font-size: 0.9em;
    color: var(--text-muted);
  }
  /* When and From: a labelled pair of lines, the labels a quiet column. */
  .lines {
    display: grid;
    grid-template-columns: max-content minmax(0, 1fr);
    gap: 6px 12px;
    align-items: baseline;
    margin: 0.6em 0;
    font-size: 0.9em;
  }
  .lines dt {
    color: var(--text-muted);
    font-size: 0.8em;
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }
  .lines dd {
    margin: 0;
    min-width: 0;
  }
  .when,
  .from {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 8px;
  }
  /* The one action on a line sits on the right edge, and looks like one */
  .act {
    margin: 0 0 0 auto;
    padding: 3px 12px;
    font-size: 0.9em;
    border: 1px solid var(--text-muted);
    border-radius: 6px;
    background: var(--background-alt);
    color: var(--text-main);
  }
  .act:hover {
    border-color: var(--text-main);
  }
  .lines .tell {
    display: flex;
    gap: 6px;
    margin: 0;
  }
  .lines .offer {
    margin: 0.3em 0 0;
  }
  .lines .tell input {
    flex: 1;
    min-width: 0;
    margin: 0;
  }
  .fold {
    margin-top: 0.8em;
    padding-top: 0.5em;
    border-top: 1px solid var(--border);
    display: flex;
    justify-content: flex-end;
  }
  .fold .quiet {
    font-size: 0.85em;
  }
  .when input {
    display: block;
    width: 100%;
    box-sizing: border-box;
    margin: 0.1em 0;
  }
  .when .parsed {
    width: 100%;
    color: var(--text-muted);
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 8px;
  }
  .from a {
    overflow-wrap: anywhere;
  }
  /* One row, three of the same button: the state chip and the two ways
     out. */
  .bar {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 6px;
    margin: 0.7em 0;
  }
  .bar a {
    display: grid;
  }
  .bar button,
  .bar .chip {
    width: 100%;
    margin: 0;
    padding: 6px 8px;
    font-size: 0.9em;
    background: var(--background-alt);
    border: 1px solid var(--border);
    border-radius: 8px;
    color: var(--text-main);
    justify-content: center;
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .bar button:hover {
    border-color: var(--text-muted);
  }
  .more {
    font-size: 0.9em;
    color: var(--text-muted);
    padding-top: 0.3em;
  }
  .more p {
    margin-block: 0.3em;
  }
</style>
