<script>
	/**
	 * **A body's sound, as the hand's subject** (`docs/vidni.md` §7.12) — the
	 * component `@utils/media_html` mounts beside a note body's strip, so the
	 * corner act knows the record that strip is playing.
	 *
	 * It publishes only while the shell's one element is holding **its own**
	 * record (`@stores/sound`): a note with three sounds in it has three of
	 * these mounted, and only the one the person pressed is what they are
	 * looking at. A strip that never played says nothing, and the page's note
	 * (its own `publish_subject`) is the subject again.
	 */
	import { onDestroy } from "svelte"
	import { sound } from "@stores/sound"
	import { drop_subject, publish_subject } from "@stores/subject"

	/** The record this strip would play (kurji's id) and the kind its tag says. */
	export let record = ""
	export let kind = ""
	export let title = ""

	/** One owner per record: two strips for the same record are one subject. */
	const owner = `strip:${record}`

	$: if (record && $sound.id === record) publish_subject(owner, { record, kind, title })
	$: if (!record || $sound.id !== record) drop_subject(owner)

	onDestroy(() => drop_subject(owner))
</script>
