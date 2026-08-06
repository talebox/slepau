<!-- Preview/Editor of query parameters and Image metadata -->
<script>
  import { debounce } from "@utils/timeout"
  import Media from "./Media.svelte"
  import { editing_id$, db, make_query, actions } from "./store"
  import { bytes_to_pretty } from "@utils/utils"
  import { duration_pretty, kind_of, probe_of } from "@utils/media"
  import notifications from "../../common/stores/notifications"
  export let id = undefined

  $: _id = id || $editing_id$

  $: media$ = _id && db.subscribeTo(`media/${_id}`)
  $: media = media$ && $media$
  // $: console.log(media)

  let query = ""
  let query_typed = ""
  let query_pending = false

  // Reset the editor when switching items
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
    navigator.clipboard.writeText(`/media/${media.id}${make_query(query)}`)
    notifications.add("Path copied.")
  }
  function close() {
    $editing_id$ = undefined
  }
  
  let name_input
  $: name = media?.name
  $: {
    if (media && name_input) name_input.value = media.name ?? ""
  }

  // What the server measured once, so this view can stop inferring it from a
  // mime type. Only the facts that exist for this kind are listed — a document
  // has pages and no pixel size, a raw has neither (there's no cheap way to
  // measure one), and printing `null` for the rest would read like a bug.
  const bits_pretty = (bits) =>
    bits > 0 ? `${(bits / 1000).toFixed(0)}k` : undefined

  $: probe = probe_of(media)
  $: facts = probe
    ? [
        ["kind", kind_of(media)],
        [
          "size",
          probe.width > 0 && probe.height > 0 && `${probe.width} × ${probe.height}`,
        ],
        ["duration", duration_pretty(probe.duration)],
        ["pages", probe.pages],
        ["fps", probe.fps && probe.fps.toFixed(2).replace(/\.00$/, "")],
        ["video", probe.c_v],
        ["audio", probe.c_a || (probe.has_audio ? "yes" : undefined)],
        ["bitrate", bits_pretty(probe.b_v) ?? bits_pretty(probe.b_a)],
        ["cover art", probe.has_cover ? "yes" : undefined],
      ].filter(([, v]) => v !== undefined && v !== null && v !== false)
    : []
</script>

<svelte:window
	on:keydown={(v) => {
		if (v.key == "Escape") {
			close();
			v.stopPropagation();
		}
	}}
/>

{#if media}
  <div class="container">
    <div style="max-width:800px;margin:auto;position:relative">
      <h1>{name || media.id}</h1>
      {#if name}
        <p><b style="margin-block:1em">{media.id}</b></p>
      {/if}
      <button
        style="position:absolute;top:0;right:0"
        on:click={close}>Close</button
      >

      <div class="original">
        <div style="position: relative;min-height:300px;">
          <!-- Scrub previews only here: minting a storyboard sheet is a
               transform, so it needs an account — the owner builds it by
               watching, exactly like a crop. -->
          <Media {media} scrub />
        </div>
        <div>
          <label>
            Name: <input
              placeholder="A name"
              bind:this={name_input}
              on:input={(e) => {
                name = e.target.value
                if (!media) return
                debounce(
                  () => actions.media.patch({ id: media.id, name }),
                  200,
                  media.id
                )
              }}
            />
          </label>
          <br />
          <a href="/media/media/{media.id}" download={media.name || media.id}>
            <button>Download</button>
          </a>

          <!-- The public tier, from the owner's side. Off means a
               logged-out request gets a 404 no matter who has the id; on
               means anyone with the link can read the original and
               whatever conversions already exist — their requests never
               build new ones. This is also what a picture inside a
               public note needs. -->
          <label class="share">
            <input
              type="checkbox"
              checked={!!media.shared}
              on:change={(e) =>
                actions.media.patch({ id: media.id, shared: e.target.checked })}
            />
            Share link — readable logged-out
          </label>

          {#if facts.length}
            <p class="facts">
              {#each facts as [fact, value] (fact)}
                <span><small>{fact}</small> <b>{value}</b></span>
              {/each}
            </p>
          {/if}

          <details>
            <summary>
              <b>Meta</b>
              <code
                >{media.meta.type}
                <b>{bytes_to_pretty(media.meta.size)}</b></code
              >
            </summary>
            <code>
              hash: {media.meta.hash}<br />
              size: {media.meta.size}<br />
              type: {media.meta.type}<br />
            </code>
            {#if !probe}
              <small
                >Not probed yet — legacy uploads are swept in the background, and
                anything served from here heals at its first conversion.</small
              >
            {/if}
          </details>
          <details open>
            <summary>
              <b>Versions</b>
              <code
                >count: {Object.values(media.versions).length}, hits: {Object.values(
                  media.versions
                ).reduce((a, v) => a + v.count, 0)}</code
              >
            </summary>
            {#each Object.entries(media.versions) as [version, info] (version)}
              <div>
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
          </details>
        </div>
      </div>
      <hr />
      <h2>Query Editor</h2>
      <div class="original">
        <div style="position: relative;height:inherit;min-height:300px;">
          <Media {media} {query} />
        </div>
        <div>
          <label>
            Query:
            <input
              bind:value={query_typed}
              on:input={on_query_input}
              on:keydown={on_query_keydown}
              on:blur={apply_query}
              placeholder="max=100"
            />
          </label>
          {#if query_pending}<small>Applying…</small>{/if}
          <br />
          <button on:click={copy_path}>Copy Path</button>
          <p>
            You can test query parameters here.<br />
            This is really only something for development, but if you're feeling
            up to it, go right ahead 🙃.
          </p>
          <p>
            Keep in mind have to chain properties with <code>&</code>. Like you
            would on a normal query.
          </p>
          <p>
            Try <code>type=auto</code> (your browser's <code>Accept</code> picks
            the format), <code>max=800x</code>, <code>crop=800x600+10+20</code>,
            <code>ss=50%</code>, <code>cut=10-20</code>, <code>page=2</code> or
            <code>sprite=160</code>.
          </p>
          <p>
            For more details take a look at specs for <a
              href="https://url.spec.whatwg.org/">URL</a
            >
            and <a href="https://www.ietf.org/rfc/rfc3986.txt">URI</a>, and/or
            <a href="https://github.com/talebox/slepau">our code</a>.
          </p>
        </div>
      </div>
    </div>
  </div>
{/if}

<style>
  .original {
    /* height: 400px; */
    display: grid;
    grid-template-columns: 1fr;
    gap: 12px;
  }
  @media (min-width: 799px) {
    .original {
      grid-template-columns: 1fr 1fr;
    }
  }
  .container {
    position: fixed;
    top: -2px;
    left: -2px;
    height: calc(100% + 4px);
    width: 100%;
    z-index: 2;
    overflow-y: auto;
    background: var(--background-body);
    padding-bottom: 20vh;
  }
  input {
    width: 100%;
  }
  .share input {
    width: auto;
  }
  .share {
    display: block;
    margin-block: 0.6em;
  }
  .failed {
    color: #b93737;
    cursor: help;
  }
  .facts {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 12px;
    margin-block: 0.6em;
  }
  .facts small {
    opacity: 0.7;
  }
</style>
