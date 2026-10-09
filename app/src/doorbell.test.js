/**
 * The doorbell's other half: the platform pieces no line of JS can call.
 *
 * A wake arrives in Kotlin, in a service with no webview anywhere near it, and
 * the distributor finds that service through the manifest alone. So what a desk
 * can pin is the same kind of claim `deeplink.test.js` pins for the scheme: the
 * service is declared under the one action the connector binds with, the
 * permission a bubble needs is both declared and *asked for*, the channel's two
 * strings are resources the Kotlin only names, and the path a tap carries is
 * the one `MainActivity` spends. Everything past that is a phone — the list is
 * on `app/TO_FIX.md`.
 *
 * Run by `app check` beside the other `app/src/*.test.js`.
 */

import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"

const read = (path) => readFileSync(new URL(path, import.meta.url), "utf8")

const KOTLIN = "../src-tauri/gen/android/app/src/main/java/dev/talebox/app/"
const MANIFEST = read("../src-tauri/gen/android/app/src/main/AndroidManifest.xml")
const MAIN = read(`${KOTLIN}MainActivity.kt`)
const NOTICES = read(`${KOTLIN}Notices.kt`)
const STRINGS = read(
	"../src-tauri/gen/android/app/src/main/res/values/strings.xml",
)
const PATHS = read("../src-tauri/gen/android/app/src/main/res/xml/file_paths.xml")

test("the doorbell is the service the connector binds", () => {
	// `InternalPushServiceConnection` binds by intent — the action below,
	// scoped to this package with `setPackage` — so a service that isn't
	// declared under it is a doorbell nothing can ring, and that failure would
	// show only on a phone, at the first push.
	assert.ok(MANIFEST.includes('android:name=".Doorbell"'), "the service")
	assert.ok(
		MANIFEST.includes(
			'android:name="org.unifiedpush.android.connector.PUSH_EVENT"',
		),
		"under the connector's action",
	)
	// And not exported: the distributor never reaches it directly, the
	// library's own receiver binds it from inside the app.
	assert.ok(
		/android:name="\.Doorbell"\s+android:exported="false"/.test(MANIFEST),
		"only from inside the app",
	)
})

test("a bubble needs the permission asked for and the channel named", () => {
	// Android 13 shows nothing that wasn't asked for: the manifest declares
	// it, and `MainActivity.listen` asks once a distributor is actually there
	// (a sheet about nothing is worse than no bubble). Both halves are needed,
	// and neither is provable without a phone.
	assert.ok(
		MANIFEST.includes('android:name="android.permission.POST_NOTIFICATIONS"'),
		"POST_NOTIFICATIONS is declared",
	)
	assert.ok(
		MANIFEST.includes('android:name="android.permission.INTERNET"'),
		"and the node is reachable",
	)
	assert.ok(
		MAIN.includes("Manifest.permission.POST_NOTIFICATIONS"),
		"MainActivity names the permission",
	)
	assert.ok(MAIN.includes("requestPermissions"), "and asks for it")
	// The channel's words: `Notices.channel` reads these two by name, so a
	// rename that misses one is a crash at the first bubble and nowhere before.
	for (const name of ["notice_channel", "notice_channel_about"]) {
		assert.ok(STRINGS.includes(`name="${name}"`), `@string/${name} resolves`)
	}
})

test("a spell buzzes once and a read takes the bubble down", () => {
	// Both decisions are the core's — `notify::Item::alert` is false for every
	// message after a room's spell's first, and `notify::Notice::clearing` is a
	// row with no title whose whole message is the id. Kotlin spends the two
	// Android switches and decides nothing: a clear cancels, a non-alert row is
	// delivered silently, so a later message re-texts the shade without a
	// second sound — and a re-post after the member swiped it away is still
	// silent, because `alert` is false and not because the shade remembered.
	assert.ok(NOTICES.includes('optBoolean("clear"'), "a clear row is read")
	assert.ok(NOTICES.includes(".cancel(id)"), "and its bubble comes down")
	assert.ok(NOTICES.includes('optBoolean("alert"'), "alert is read")
	assert.ok(NOTICES.includes("setSilent(true)"), "a silent re-post")
	assert.ok(NOTICES.includes("setOnlyAlertOnce"), "and Android's once-only switch")
	assert.ok(
		NOTICES.includes("setOnlyAlertOnce(!alert)"),
		"a share still buzzes every time; a room's later message does not",
	)
})

test("a bubble's id comes from the core, one per room", () => {
	// `notify::chat_id` names the chat row's bubbles `talebox-chat-<room>` — a
	// stable id derived from the room and never a counter — so a second room's
	// bubble cannot replace the first and any one can be cancelled alone. The
	// Kotlin only hashes the string it is handed into the int Android wants.
	assert.ok(
		NOTICES.includes('row.optString("id", CHANNEL).hashCode()'),
		"the id is the core's, hashed once",
	)
	assert.ok(
		!/talebox-chat/.test(NOTICES),
		"and Kotlin never builds one: a second vocabulary would drift the first week",
	)
})

test("a tapped bubble lands on one of the shell's own paths", () => {
	// The one string this app puts on an Intent and reads back: `Notices` sets
	// it, `MainActivity.landed` spends it once, and the core emits it as
	// `talebox://open`, which `bridge.js` turns into an `<a>` click.
	assert.ok(NOTICES.includes("const val EXTRA_PATH"), "Notices names it")
	assert.ok(
		NOTICES.includes("putExtra(EXTRA_PATH, path)"),
		"and puts it on the bubble's intent",
	)
	assert.ok(
		MAIN.includes("getStringExtra(Notices.EXTRA_PATH)"),
		"MainActivity reads it",
	)
	assert.ok(MAIN.includes("Wake.open("), "and hands it to the core")
})

test("a chat bubble expands into the room's own conversation", () => {
	// `notify::compose` hands the chat row a `group`, the room's own name and
	// its `tail`; Kotlin folds them into a `MessagingStyle` and decides nothing
	// about the words. A room that lost its tail still says its one sentence.
	assert.ok(NOTICES.includes("MessagingStyle"), "the room is a conversation")
	assert.ok(NOTICES.includes("setConversationTitle"), "under the room's own name")
	assert.ok(NOTICES.includes('optJSONArray("tail")'), "the tail is read")
	assert.ok(NOTICES.includes("setStyle("), "and becomes the bubble's style")
	assert.ok(
		NOTICES.includes('word(row, "room")'),
		"the room name is the core's, never built here",
	)
	// One group per kind, so an update bubble cannot be swallowed by a chat
	// burst, and the chat group collapses to a header the core composed.
	assert.ok(NOTICES.includes('word(row, "group")'), "the group is read")
	assert.ok(NOTICES.includes("setGroup("), "and every kind stands in one")
	assert.ok(NOTICES.includes("setGroupSummary(true)"), "the chats have a header")
	assert.ok(NOTICES.includes('optBoolean("summary"'), "which the core decides")
})

test("a picture comes off the local disk, never a fetch here", () => {
	// The wake fetched the picture and left a path (`notify::picture`); the
	// Kotlin only turns it into a content URI the shade can read. A picture
	// that never arrived is a line with no image, never a broken one — and the
	// poster never dials a URL of its own.
	assert.ok(NOTICES.includes("FileProvider.getUriForFile"), "a content URI")
	assert.ok(
		NOTICES.includes('.fileprovider'),
		"under the authority the manifest declares",
	)
	assert.ok(NOTICES.includes("setData("), "the message carries it")
	assert.ok(
		NOTICES.includes('word(line, "image")'),
		"only when the record points at one",
	)
	assert.ok(!/https?:\/\//.test(NOTICES), "a path, not a URL")
	// The provider that serves it is declared and reaches the media blobs,
	// which live under the app's data dir and none of the older roots.
	assert.ok(
		MANIFEST.includes("androidx.core.content.FileProvider"),
		"the provider is declared",
	)
	assert.ok(PATHS.includes("<root-path"), "and reaches the media blobs")
})
