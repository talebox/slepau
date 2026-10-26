<script>
	/**
	 * The composer's tray, as chips: a picture shows its thumbnail, and the chip
	 * says **what the thing is** — `PDF · 1.2 MB`, `Voice note · 0:12`,
	 * `1.2 MB · .zip` — with the record's raw name in the `title`
	 * (`lib/attach.js::chip_label` holds the rule, because a box-named record
	 * (`tavla_<uuid>_1.png`) is a wall of characters in a pill and not a word).
	 * A picture links to the record kurji serves, and so does anything else with
	 * a record.
	 *
	 * **The composer's shape, not the transcript's.** A message's files are
	 * drawn as a band of their own (`MediaBand.svelte`: a picture *is* the
	 * message, an album is one collage, a pdf is a card) — a column of file
	 * names is what a tray is for, and never what a chat is for. Two places
	 * wear this one: the tray itself (`editable`, so each chip can be taken back
	 * off it), and the edit box, where the files stay with the message being
	 * edited.
	 *
	 * A file still going up has no record yet: it is a plain, unlinked label,
	 * dimmed like any chip with no record to link to. The spinner is **not** the
	 * upload — the batch's own card carries that, count and byte lanes
	 * (`common/comps/Upload.svelte`), and a spinner here would say the upload
	 * twice. It is only the box *building a thumbnail* after a landing
	 * (`waiting`, below).
	 *
	 * The thumbnail is kurji's gallery key (`lib/media.js`). A *cold* one is
	 * answered `202` while the box builds it, and an `<img>` sees that as a
	 * plain failure — the same `error` as "there is no such thumbnail". So the
	 * chip asks the door *why* (`@utils/derives`): while it builds, the chip is
	 * a label and a spinner (as one still going up is); a real `204` drops the
	 * picture; and only the bytes landing put one back. A chip is never a
	 * broken image.
	 */
	import { ask_derive } from "@utils/derives"
	import { bytes_to_pretty } from "@utils/utils"

	import { chip_label } from "./lib/attach.js"
	import { thumb_url } from "./lib/media.js"

	/** `{key?, id, name, type?, size?, duration?, url?, image?, state?, error?}`
	 *  — tray or view shape; the label is `chip_label(file, bytes_to_pretty)`
	 *  and the raw `name` is only ever the chip's `title`. */
	export let files = []
	/** The composer's tray: each chip can be taken back off. */
	export let editable = false
	/** Called with the taken-off chip's key (`editable` chips only). */
	export let on_remove = undefined

	/** Keyed by whatever a chip is keyed by: ids repeat across messages, keys don't. */
	const of = (file) => (file.key != null ? `k${file.key}` : file.id)
	/** The chips whose thumbnail the box could not serve. **Read in the template,
	 *  never behind a function**: Svelte works a `{#if}`'s dependencies out from
	 *  the identifiers it can see, and it cannot see inside a call — spelled
	 *  `is_broken(file)` the block never re-ran when a picture failed, so the
	 *  browser's torn-image glyph stood where the promise above is a name
	 *  (`attach.test.js` holds that read to the compiled block). */
	let broken = []
	/** The chips being asked *why* their picture didn't come: the element is
	 *  taken out for that moment, so the browser's torn-image mark never shows. */
	let asking = []
	/** The chips the box said it is *building*: the wait, drawn as the tray's
	 *  own spinner, until the ask lands or gives up. */
	let waiting = []
	/** What a finished ask brought, keyed like `broken` — a blob url, so the
	 *  element paints the bytes the ask already fetched instead of asking twice. */
	let shown = {}

	const no_picture = (e) => {
		const href = e.currentTarget.src
		const key = e.currentTarget.dataset.file
		if (broken.includes(key) || shown[key] || asking.includes(key)) return
		asking = [...asking, key]
		ask_derive(href, {
			on_state: () => {
				if (!waiting.includes(key)) waiting = [...waiting, key]
			},
			// The chip left the tray: nobody to paint for, and a fresh mount
			// asks again (`ask_derive`'s `stop`).
			stop: () => !files.some((f) => of(f) === key),
		}).then(({ said, blob }) => {
			asking = asking.filter((k) => k !== key)
			waiting = waiting.filter((k) => k !== key)
			if (said === "ready" && blob) shown = { ...shown, [key]: URL.createObjectURL(blob) }
			else if (said !== "stopped") broken = [...broken, key]
		})
	}
</script>

{#if files?.length}
	<div class="files">
		{#each files as file (of(file))}
			<span
				class="file"
				class:error={file.state === "error"}
				class:plain={!file.url}
				title={file.error || file.name}
			>
				{#if file.url}
					<a href={file.url} target="_blank" rel="noreferrer">
						{#if file.image && !asking.includes(of(file)) && !broken.includes(of(file))}
							<img
								src={shown[of(file)] ?? thumb_url(file.url)}
								alt=""
								data-file={of(file)}
								on:error={no_picture}
							/>
						{/if}
						<span class="file-name">{chip_label(file, bytes_to_pretty)}</span>
					</a>
				{:else}
					<span class="file-name">{chip_label(file, bytes_to_pretty)}</span>
				{/if}
				{#if waiting.includes(of(file))}
					<span class="spinner" />
				{/if}
				{#if file.state === "error"}
					<!-- **A mark, not a word**: state is shape and colour in this house,
					     never a sentence in the flow (`docs/tavla.md`). The chip stays
					     in the tray — it was not sent, and it was not silently dropped
					     either — and the reason is one tap away in the chip's `title`. -->
					<span
						class="failed"
						role="img"
						aria-label={file.error || "failed to upload"}
						title={file.error}>!</span
					>
				{/if}
				{#if editable}
					<button title="Remove" on:click={() => on_remove?.(file.key)}>✕</button>
				{/if}
			</span>
		{/each}
	</div>
{/if}
