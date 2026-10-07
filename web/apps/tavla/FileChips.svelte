<script>
	/**
	 * The composer's tray, as chips: a picture shows its thumbnail, anything
	 * else just its name, and both link to the record kurji serves.
	 *
	 * **The composer's shape, not the transcript's.** A message's files are
	 * drawn as a band of their own (`MediaBand.svelte`: a picture *is* the
	 * message, an album is one collage, a pdf is a card) — a column of file
	 * names is what a tray is for, and never what a chat is for. Two places
	 * wear this one: the tray itself (`editable`, so each chip can be taken back
	 * off it), and the edit box, where the files stay with the message being
	 * edited.
	 *
	 * A file still going up has no record yet: it is a name and a spinner.
	 *
	 * The thumbnail is kurji's gallery key, pre-warmed for every kind it
	 * builds a poster for (`lib/media.js`) — and when the box can't build
	 * one, the picture is dropped and the name stays. A chip is never a
	 * broken image.
	 */
	import { thumb_url } from "./lib/media.js"

	/** `{key?, id, name, url?, image?, state?, error?}` — tray or view shape. */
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
	const no_picture = (e) => (broken = [...broken, of(e.currentTarget.dataset.file)])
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
						{#if file.image && !broken.includes(of(file))}
							<img
								src={thumb_url(file.url)}
								alt=""
								data-file={of(file)}
								on:error={no_picture}
							/>
						{/if}
						<span class="file-name">{file.name}</span>
					</a>
				{:else}
					<span class="file-name">{file.name}</span>
				{/if}
				{#if file.state === "sending"}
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
