<script>
	import { db } from "../store";
	import { CHUNK } from "@stores/resources/chunk.ts";
	import { at } from "../base";
	import { bodyToHtml } from "@utils/formatting";
	import { diagrams } from "@utils/diagrams";
	import { resolve_links } from "@utils/resolve";
	import { media_html } from "@utils/media_html";
	import Resolve from "@comps/Resolve.svelte";
	import Player from "@comps/Player.svelte";
	import { get } from "svelte/store";

	export let id = undefined;

	// The note's *view*, not its value: the title is `props.title` and what a
	// reader reads is `body` — line 1 and the tail block are fields, and
	// neither ever reaches this page (`docs/notes.md`).
	$: view$ = id ? db.subscribeTo(CHUNK.note(id)) : undefined;
	let view$;
	$: view = view$ ? $view$ : undefined;
	$: preview = view ? bodyToHtml(view.body) : undefined;

	// Get user info
	let user_info$ = db.subscribeToUser();
	let user_info = get(user_info$);
	$: {
		user_info = $user_info$;
	}

	// Show or hide edit
	let edit_href = false;
	$: {
		edit_href =
			view && user_info && user_info.user !== "public" ? at(`/edit/${id}`) : false;
	}
	$: {
		const edit_btn = document.querySelector(".edit-button");
		if (edit_btn) {
			if (edit_href) {
				edit_btn.classList.add("visible");
				edit_btn.href = edit_href;
			} else {
				edit_btn.classList.remove("visible");
			}
		}
	}
</script>

{#if view}
	<h1>{view.props?.title ?? ""}</h1>
	{#if preview}
		<div class="page" use:diagrams use:resolve_links={Resolve} use:media_html={Player}>
			{@html preview}
		</div>
	{/if}
{:else}
	<h1>Chunk not available</h1>
	<p>
		Check that the owner has at least allowed read access by public
		<code>share: public read</code>.
	</p>
{/if}
