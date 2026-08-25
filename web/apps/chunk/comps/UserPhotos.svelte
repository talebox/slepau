<script>
	import { user_data } from "../store";
	import { user_claims } from "@stores/user";
	import UserImg from "@comps/UserImg.svelte";

	export let chunk;

	let user_photos = [];
	$: {
		const access = chunk?.props?.access ?? [];
		const access_map = { Read: 1, Write: 2, Admin: 3 };
		let user_access = Object.fromEntries(
			access
				.map(({ user, access }) => [user, access])
				.sort((a, b) => (access_map[b[1]] < access_map[a[1]] ? 1 : -1)),
		);
		let users = new Set(access.map(({ user, access }) => user));
		if (chunk?.owner) users.add(chunk.owner); // Add chunk owner
		users.delete(user_claims.user); // Remove ourselves
		users = user_data
			.get_photos([...users].sort())
			.sort((a, b) => (!a.photo && !!b.photo ? 1 : -1));
		// console.log(users)
		// Rehydrate the users with their access
		users = users.map((u) => ({
			...u,
			access:
				u.user === chunk?.owner ? "Admin" : user_access[u.user] ?? "Read",
		}));
		user_photos = users;
	}
	function user_decorator(access) {
		return `outline: 1px ${
			{ Read: "none", Write: "dashed", Admin: "solid" }[access]
		} currentColor;`;
	}
</script>

<!-- One face for the whole system: `UserImg` given a name draws the same disc,
     mark and hue the identity card draws, so a person doesn't look like two
     different people in two rooms. What is chunk's own is the ring — how much
     of this chunk they hold. -->
{#each user_photos as { user, photo, access }, i}
	{#if i <= 3}
		{#if i === 3 && user_photos.length > 4}
			<div style="font-size:12px;width: 20px;height:20px;text-align:center">
				+
			</div>
		{:else if user}
			<span class="ring" style={user_decorator(access)} title={user}>
				<UserImg {user} {photo} size={21} />
			</span>
		{/if}
	{/if}
{/each}

<style>
	.ring {
		display: flex;
		border-radius: 99px;
	}
</style>
