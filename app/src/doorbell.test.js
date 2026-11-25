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
const WAKE = read(`${KOTLIN}Wake.kt`)
const MEDIA = read(`${KOTLIN}Media.kt`)
const WAKE_RS = read("../src-tauri/src/wake.rs")
const LIB = read("../src-tauri/src/lib.rs")
const COMMANDS = read("../src-tauri/src/commands.rs")
const PROGUARD = read("../src-tauri/gen/android/app/proguard-rules.pro")
const BUBBLES = read(`${KOTLIN}Bubbles.kt`)
// The sound's half (`NowPlaying.kt`) and the page that fills it: one card, one
// id, and every word the page's own (`stores/card.js`'s fold over
// `stores/sound.js` / `@stores/bar`, `NowPlaying.kt`'s header). Read together
// because the road has no other witness on a desk.
const NOW = read(`${KOTLIN}NowPlaying.kt`)
const SOUND = read("../../web/common/stores/sound.js")
const CARD = read("../../web/common/stores/card.js")
const PLAYER = read("../../web/common/comps/Player.svelte")
const KURJI_MEDIA = read("../../web/apps/kurji/Media.svelte")
const BRIDGE = read("./bridge.js")
const STRINGS = read(
	"../src-tauri/gen/android/app/src/main/res/values/strings.xml",
)
const PATHS = read("../src-tauri/gen/android/app/src/main/res/xml/file_paths.xml")
const IC_REPLY = read(
	"../src-tauri/gen/android/app/src/main/res/drawable/ic_reply.xml",
)
const IC_FACE = read(
	"../src-tauri/gen/android/app/src/main/res/drawable/ic_face.xml",
)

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

test("a conversation bubble wears the sender's face, or our own default", () => {
	// The record carries the sender's picture on this disk (`notify::Notice::face`
	// and `notify::Bubble::face`); the Kotlin turns it into the same content URI
	// an image rides, and falls back to the bundled neutral avatar. **Every
	// sender `Person` here wears one**: an iconless *sender* is the letter chip
	// Android invents, which is the ugly thing this change removes.
	assert.ok(
		NOTICES.includes("androidx.core.graphics.drawable.IconCompat"),
		"a face is an IconCompat",
	)
	assert.ok(
		NOTICES.includes("IconCompat.createWithContentUri(picture(context,"),
		"the sender's own picture, off the local disk",
	)
	assert.ok(
		NOTICES.includes("IconCompat.createWithResource(context, R.drawable.ic_face)"),
		"or our bundled default",
	)
	// **The user person is the member holding the phone** (`notify::Notice::me`),
	// never the newest speaker: Android reads a `MessagingStyle`'s user person as
	// the phone's own owner, so naming the sender there put a shade-typed reply
	// under somebody else's name and face. The sender's own face is still on every
	// line, and the notification's own face — the collapsed bubble's — is the
	// newest speaker's, the style's large icon.
	assert.ok(NOTICES.includes("NotificationCompat.MessagingStyle("), "the style")
	assert.ok(
		NOTICES.includes("MessagingStyle(member(context, row))"),
		"the user person is the member, never the newest speaker",
	)
	assert.ok(NOTICES.includes('word(row, "me")'), "whose name the door came from")
	assert.ok(
		NOTICES.includes("setLargeIcon(face(context, row)"),
		"the bubble's own face is its newest speaker's",
	)
	// Each tail line keeps its own sender and its own face.
	assert.ok(NOTICES.includes('word(line, "who")'), "a line's speaker is the record's")
	// The line's own row is what `face` reads — `face(context, line)`, not the
	// header's `row`. (The helper took over the field read in mush #422, which
	// taught it the mark; this pinned the pre-refactor spelling until then.)
	assert.ok(NOTICES.includes("setIcon(face(context, line))"), "and so is its face")
	// **The box's own mark is her lyre, and not a plate** (`notify::marks::worn`):
	// the record's `mark` says which with its `kind`, and the phone strokes the
	// web's own paths in the shade's own ink (`LyraMark.svelte`, verbatim, and
	// `scripts/gates/marks_draw.py` holds the two together).
	assert.ok(
		NOTICES.includes('word(mark, "kind") == "lyre"'),
		"the lyre is the record's own word",
	)
	assert.ok(
		NOTICES.includes("IconCompat.createWithBitmap(lyre(context))"),
		"drawn at draw time, so its ink can be the shade's",
	)
	assert.ok(
		NOTICES.includes("PathParser.createPathFromPathData(line)"),
		"from the web's own path data",
	)
	assert.ok(NOTICES.includes("paint.strokeWidth = 1.7f * scale"), "in the web's weight")
	assert.ok(NOTICES.includes("Paint.Cap.ROUND"), "and the house's caps")
	// **The member's own person wears their own face** where the record carried
	// one (`me_face`/`me_mark`), and the app's own name only when the box never
	// said who — androidx refuses an empty one.
	assert.ok(NOTICES.includes("private fun member(context: Context, row: JSONObject)"))
	assert.ok(NOTICES.includes('word(row, "me_face")'), "the member's own picture")
	assert.ok(NOTICES.includes('optJSONObject("me_mark")'), "or the disc their name derives")
	assert.ok(NOTICES.includes("R.string.app_name"), "the app's name is the floor, not the sender's")
	// The face never becomes a URL dialled from this side of the door.
	assert.ok(!/https?:\/\//.test(NOTICES), "a path, not a URL")
	// The default is an avatar of ours, not the flat-white status-icon shape:
	// it keeps a real colour, and the system does not mask and tint it.
	assert.ok(IC_FACE.includes("<vector"), "ic_face is a vector")
	assert.ok(IC_FACE.includes('android:width="24dp"'), "24dp, like ic_notice")
	assert.ok(
		/android:fillColor="#(?!FFFFFFFF)[0-9A-Fa-f]{8}"/.test(IC_FACE),
		"a real fill colour, not the status icons' flat white",
	)
	assert.ok(!IC_FACE.includes("android:tint"), "an avatar keeps its colour")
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

test("a room's bubble offers to read it, and the core owns the write", () => {
	// The record's own `node` (`notify::Notice::node`) is the newest line a
	// room's bubble drew, and it is present on a room's bubble alone — never the
	// group's header, never a clear — so the action appears exactly where there
	// is something to mark. The id and the node ride the intent; the **room is
	// derived in the core** (`notify::chat_room_of_bubble`), so the Kotlin
	// composes and parses none.
	assert.ok(NOTICES.includes('word(row, "node")'), "the node is read")
	assert.ok(NOTICES.includes("addAction("), "and the bubble has one action")
	assert.ok(
		NOTICES.includes("NotificationCompat.Action("),
		"an action, not a bare intent",
	)
	assert.ok(
		NOTICES.includes("PendingIntent.getBroadcast("),
		"a broadcast reaches a receiver",
	)
	assert.ok(NOTICES.includes("Bubbles::class.java"), "aimed at the bubble's door")
	assert.ok(NOTICES.includes("EXTRA_BUBBLE"), "the record's own id rides it")
	assert.ok(NOTICES.includes("EXTRA_NODE"), "…and the node it drew")
	assert.ok(
		NOTICES.includes("FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE"),
		"the one safe flag pair",
	)
	// The label is a resource, never a sentence composed here.
	assert.ok(NOTICES.includes("R.string.notice_read"), "the label is named")
	assert.ok(STRINGS.includes('name="notice_read"'), "@string/notice_read resolves")
	assert.ok(
		!NOTICES.includes('"Mark as read"'),
		"never a label spelled out in the Kotlin",
	)
	assert.ok(NOTICES.includes("R.drawable.ic_read"), "with an icon of its own")
})

test("the bubble's action reaches the core off the main thread", () => {
	// The receiver is the door for an action whose app process may be dead by
	// the time it is tapped, the same way `Doorbell` is the door for a push. It
	// cancels this device's own bubble first — the tap is the member's act and
	// the shade is this device's — and then asks the core to mark the room.
	assert.ok(MANIFEST.includes('android:name=".Bubbles"'), "the receiver is declared")
	assert.ok(
		/android:name="\.Bubbles"\s+android:exported="false"/.test(MANIFEST),
		"and reachable only from inside the app",
	)
	assert.ok(BUBBLES.includes("BroadcastReceiver"), "it is a receiver")
	assert.ok(BUBBLES.includes("Wake.seen("), "the write is the core's")
	assert.ok(BUBBLES.includes("NotificationManagerCompat.from"), "the bubble comes down")
	assert.ok(
		BUBBLES.includes(".cancel(bubble.hashCode())"),
		"under the same id it was posted with",
	)
	assert.ok(BUBBLES.includes("goAsync()"), "the process outlives onReceive")
	assert.ok(BUBBLES.includes("PARTIAL_WAKE_LOCK"), "and the phone stays up for the POST")
	assert.ok(BUBBLES.includes("execute {"), "off the main thread")
	// Whether `Wake.kt` actually declares that door, and with what shape, is
	// pinned once — in the JNI cell at the foot of this file.
	// An empty extra is nothing to do, never a crash.
	assert.ok(BUBBLES.includes("isNullOrEmpty()"), "empty extras say nothing")
})

test("a room's bubble also offers to reply, and the core owns the write", () => {
	// A `RemoteInput` is the shade's own text field; the typed words ride the
	// door and **the room is derived in the core** (`wake::reply`,
	// `notify::chat_room_of_bubble`), so Kotlin carries only the record's id and
	// the member's text. Reply stands **before** the read action: the first
	// action is the one the shade shows, and answering is what a bubble is for.
	assert.ok(
		NOTICES.includes("RemoteInput.Builder(Bubbles.KEY_REPLY)"),
		"the input's key is the receiver's one spelling",
	)
	assert.ok(NOTICES.includes("addRemoteInput(input)"), "and it rides the action")
	assert.ok(NOTICES.includes("Bubbles.ACTION_REPLY"), "aimed at the reply door")
	assert.ok(
		NOTICES.includes("setAction(Bubbles.ACTION_REPLY)"),
		"the action rides the intent, so the receiver can dispatch on it",
	)
	assert.ok(NOTICES.includes("EXTRA_BUBBLE"), "the record's own id rides it")
	// **`FLAG_MUTABLE` is load-bearing**: Android 12+ only attaches a
	// `RemoteInput`'s results to a mutable `PendingIntent`, and an immutable one
	// drops the typed text with no error — a bug that shows only on a phone.
	assert.ok(
		NOTICES.includes("FLAG_UPDATE_CURRENT or PendingIntent.FLAG_MUTABLE"),
		"the one flag a RemoteInput needs",
	)
	assert.ok(
		NOTICES.indexOf("reply(context,") < NOTICES.indexOf("read(context,"),
		"reply is the first action, so it is the primary",
	)
	// The labels are resources, never sentences composed here.
	assert.ok(NOTICES.includes("R.string.notice_reply"), "the reply label is named")
	assert.ok(STRINGS.includes('name="notice_reply"'), "@string/notice_reply resolves")
	assert.ok(NOTICES.includes("R.drawable.ic_reply"), "with an icon of its own")
	assert.ok(!NOTICES.includes('"Reply"'), "never a label spelled out in the Kotlin")
	// The icon is the same flat-white vector shape the other two are.
	assert.ok(IC_REPLY.includes("<vector"), "ic_reply is a vector")
	assert.ok(IC_REPLY.includes('android:fillColor="#FFFFFFFF"'), "flat white")
	assert.ok(IC_REPLY.includes('android:width="24dp"'), "24dp, like ic_notice")
})

test("a reply's words reach the core, and a failure is never swallowed", () => {
	// One receiver, two actions: `onReceive` dispatches on the intent's own
	// action, so a reply never marks a room read and a read never posts words.
	assert.ok(BUBBLES.includes("intent.action"), "the action decides")
	assert.ok(BUBBLES.includes("ACTION_REPLY ->"), "reply is dispatched")
	assert.ok(
		BUBBLES.includes("RemoteInput.getResultsFromIntent(intent)"),
		"the shade's text is read from the results",
	)
	assert.ok(BUBBLES.includes("getCharSequence(KEY_REPLY)"), "under the key Kotlin set")
	assert.ok(BUBBLES.includes("Wake.reply("), "the write is the core's")
	assert.ok(BUBBLES.includes("goAsync()"), "the process outlives onReceive")
	assert.ok(BUBBLES.includes("PARTIAL_WAKE_LOCK"), "and the phone stays up for the POST")
	assert.ok(BUBBLES.includes("execute {"), "off the main thread")
	// A blank reply is nothing at all — never an error, never a bubble.
	assert.ok(BUBBLES.includes("isNullOrEmpty()"), "blank says nothing")
	// A reply that could not even be queued is the one silence that must not
	// happen: the door's own reason becomes a bubble of this device's own.
	assert.ok(
		BUBBLES.includes("Notices.failed(app, a.why)"),
		"the reason the door returned is said, not swallowed",
	)
	assert.ok(NOTICES.includes("fun failed("), "Notices.failed is the door")
	assert.ok(NOTICES.includes('"talebox-reply"'), "under one stable id")
	assert.ok(
		STRINGS.includes('name="notice_reply_failed"'),
		"and the title is a resource",
	)
	// The door's own name and shape live in the JNI cell at the foot.
})

test("a reply finishes its bubble, and the header with it", () => {
	// **A reply used to leave the shade spinning.** The shade shows the bubble
	// until the app **updates or cancels** it (owner, 2026-10-09), so the
	// receiver takes *this* device's bubble down either way — a reply is an act
	// the bubble is finished with — and cancels every record id the door's
	// answer says to (the group's header, when the room was the last one up):
	// **the header stands iff a room does**.
	assert.ok(
		/private fun reply\(\s*context: Context,\s*bubble: String,\s*node: String,\s*id: Int,?\s*\)/.test(
			NOTICES,
		),
		"the reply builder takes the node too",
	)
	assert.ok(
		(NOTICES.match(/putExtra\(EXTRA_NODE/g) || []).length >= 2,
		"the reply intent carries it beside the read's",
	)
	// `Wake.reply`'s own four arguments are pinned once in the JNI cell below;
	// the receiver still hands it the node it read, in that order.
	assert.ok(
		BUBBLES.includes("Wake.reply(app.dataDir.absolutePath, bubble, node, text)"),
		"and the receiver hands it the node it read",
	)
	assert.ok(
		(BUBBLES.match(/\.cancel\(bubble\.hashCode\(\)\)/g) || []).length >= 2,
		"a reply takes its bubble down too, not just a read",
	)
	// The door's answer is parsed by name (`wake::answer`): the reason, and the
	// ids this device must cancel as a consequence — and a garbled answer is a
	// failure, never a crash and never a silent success.
	assert.ok(BUBBLES.includes("Notices.answer("), "both doors' answers are parsed")
	assert.ok(NOTICES.includes("class Answer("), "the answer is a shape of its own")
	assert.ok(
		BUBBLES.includes("for (id in a.clear)"),
		"and every id it names is cancelled",
	)
	assert.ok(NOTICES.includes('optJSONArray("clear")'), "the clear list is read")
	// A null, blank or garbled answer is a failure with a reason — never a
	// crash, and never a silent success a spinning shade would trust.
	assert.ok(
		NOTICES.includes("if (raw.isNullOrBlank()) return Answer("),
		"a missing answer says so",
	)
	assert.ok(
		NOTICES.includes("catch (err: Throwable)") && NOTICES.includes("List<String>"),
		"and a garbled one is still an Answer",
	)
})

test("a row the shade refuses cannot take the whole wake with it", () => {
	// 2026-10-09, on the owner's phone: androidx refused a `MessagingStyle`
	// whose user person had no name ("User's name must not be empty"), the
	// exception escaped the posting loop, and *every* bubble in that wake died
	// — the doorbell logged one line and the member saw nothing at all. Two
	// rules now, both textual here because Kotlin is not compiled on this box:
	// the loop survives a bad row, and no `Person` is ever built nameless.
	assert.ok(NOTICES.includes("catch (err: Throwable)"), "the loop catches")
	assert.ok(
		NOTICES.includes("A notice went nowhere"),
		"and says which row, at `info` under the doorbell's own tag",
	)
	// The user person: the member's own name, and the app's own when the record
	// has none — androidx refuses an empty one, and a nameless person costs the
	// whole bubble.
	assert.ok(
		NOTICES.includes("MessagingStyle(member(context, row))"),
		"the style's user person is the member",
	)
	assert.ok(
		NOTICES.includes("if (name.isEmpty()) context.getString(R.string.app_name)"),
		"whose name falls back to the app's own, never to nothing",
	)
	const nameless = NOTICES.match(/Person\.Builder\(\)\.build\(\)/g) || []
	assert.equal(nameless.length, 0, "no nameless person anywhere")
	// The speakers still come from the record, and a line with nobody named is
	// the null person androidx accepts *inside* a message.
	assert.ok(NOTICES.includes('word(line, "who")'), "a line's speaker is the record's")
})

test("the JNI doors are one list, and Wake.kt is where it is written", () => {
	// The wake contract has three spellings — the Kotlin `external fun`s, the
	// `Java_dev_talebox_app_Wake_*` exports in `wake.rs`, and the proguard keep
	// rule — and no compiler on this box reads any of them. Kotlin is the one
	// home: its package and object name fix the symbol prefix, and its declared
	// doors are the list the other two must match. This is a regex over each
	// `external fun`'s parameter list, not a Kotlin parser: those names and
	// shapes are all the JNI symbol needs.
	const pkg = WAKE.match(/^\s*package\s+([\w.]+)/m)
	assert.ok(pkg, "Wake.kt names a package")
	assert.equal(pkg[1], "dev.talebox.app", "…and it is the symbol's prefix")
	assert.match(
		WAKE,
		/\bobject\s+Wake\b/,
		"the object is Wake, so the symbol is Java_dev_talebox_app_Wake_*",
	)

	// Each door: its name, its Kotlin argument types in order, its return.
	// `@JvmStatic` and the whitespace around a parameter are ignored.
	const doors = []
	for (const m of WAKE.matchAll(
		/external\s+fun\s+(\w+)\s*\(([^)]*)\)(?:\s*:\s*(\w+))?/g,
	)) {
		const args = m[2]
			.split(",")
			.map((p) => p.trim())
			.filter(Boolean)
			.map((p) => p.slice(p.indexOf(":") + 1).trim().match(/^\w+/)[0])
		doors.push({ name: m[1], args, ret: m[3] || "Unit" })
	}
	assert.ok(doors.length > 0, "Wake.kt declares at least one door")

	const prefix = "Java_dev_talebox_app_Wake_"
	// wake.rs explains a door's chosen parameter name in a `//` comment *inside*
	// the declaration (Reply's `words`), and that prose carries parens and
	// commas of its own — strip line comments before reading the signatures.
	const RUST = WAKE_RS.replace(/\/\/[^\n]*/g, "")
	for (const door of doors) {
		const symbol = `${prefix}${door.name}`
		const fn = RUST.match(
			new RegExp(`fn\\s+${symbol}\\b[^(]*\\(([^)]*)\\)([^{;]*)`),
		)
		assert.ok(fn, `wake.rs exports ${symbol}`)
		const params = fn[1]
			.split(",")
			.map((p) => p.trim())
			.filter(Boolean)
		assert.equal(
			params.length,
			door.args.length + 2,
			`${symbol}: JNIEnv and JClass, then Kotlin's args`,
		)
		// The JNI return: a Kotlin `String` crosses as a `jstring`, `Unit`
		// as nothing at all.
		const ret = /->\s*(\w+)/.exec(fn[2])
		const want = door.ret === "String" ? "jstring" : "()"
		assert.equal(
			ret ? ret[1] : "()",
			want,
			`${symbol}: Kotlin ${door.ret} is Rust ${want}`,
		)
	}

	// An export Wake.kt doesn't declare is a door nothing rings — the symbol a
	// rename leaves behind, invisible until a real phone tries the first push.
	const exported = [
		...RUST.matchAll(/\bfn\s+(Java_dev_talebox_app_Wake_\w+)/g),
	].map((m) => m[1])
	assert.deepEqual(
		exported.sort(),
		doors.map((d) => prefix + d.name).sort(),
		"wake.rs exports exactly the doors Wake.kt declares",
	)

	// The third spelling: a class or method the shrinker renames is a symbol
	// the .so doesn't answer either.
	assert.ok(
		PROGUARD.includes("dev.talebox.app.Wake"),
		"proguard keeps dev.talebox.app.Wake",
	)
})

test("a saved download is dropped before the system is asked to rescan it", () => {
	// **Android reads a SAF document's size off the provider's own row**, and a
	// descriptor written and closed by another process makes no provider look
	// again: Files, Downloads, the gallery and Recents would keep the 0 the row
	// was born with while the bytes are right. So `commands::download` drops the
	// file and *then* asks the app's own Kotlin (`Media.kt`) to rescan the
	// document — the order is the whole point, because the scan reads the file.
	const drop = COMMANDS.indexOf("drop(file)")
	const scan = COMMANDS.indexOf('"scan_file"')
	assert.ok(drop !== -1, "the written file is dropped")
	assert.ok(scan !== -1, "and a rescan is asked for")
	assert.ok(drop < scan, "in that order: closed first, then scanned")
	// The Android half is the app's own plugin, the way `Scanner` is —
	// Rust-only, so the ACL stays `core:default`.
	assert.ok(
		COMMANDS.includes("run_mobile_plugin_async") &&
			LIB.includes('register_android_plugin("dev.talebox.app", "Media")'),
		"the Media plugin is registered and called",
	)
	// The Kotlin's own roads, one per provider the sheet can hand back: the
	// provider's own `scan_file` call, and the public media scanner for a
	// document whose id is a volume and a path (`primary:Download/x.zip`).
	assert.ok(MEDIA.includes("ContentResolver.call"), "the provider's own scan")
	assert.ok(MEDIA.includes("MediaScannerConnection.scanFile"), "the public scanner")
	assert.ok(
		MEDIA.includes("DocumentsContract.getDocumentId"),
		"off the document's own id",
	)
	// The command name is one string on both sides of the plugin door: a drift
	// here is a download saved and never scanned, silent everywhere.
	assert.ok(MEDIA.includes("fun scan_file("), "Kotlin's command is scan_file")
})

test("a reason from the door still takes down what it names", () => {
	// `wake::reply` answers a reason **and** a clear list together on its
	// no-family path (the group's header, which must come down either way), so
	// the clear cannot be spent inside the success arm alone: a non-empty `why`
	// would skip it and leave a header standing over a room bubble that has
	// already been cancelled — with nothing able to heal it, because the room's
	// watermark is forgotten by then.
	const reply = BUBBLES.slice(BUBBLES.indexOf("private fun reply("))
	const afterAnswer = reply.slice(reply.indexOf("Notices.answer("))
	assert.ok(
		afterAnswer.indexOf("for (id in a.clear)") !== -1,
		"the reply cancels every id the door named",
	)
	assert.ok(
		afterAnswer.indexOf("for (id in a.clear)") <
			afterAnswer.indexOf("if (a.why.isEmpty())"),
		"before any branch on the reason, so no reason can skip it",
	)
	assert.ok(
		reply.includes("Notices.failed(app, a.why)"),
		"and still says the reason the door gave",
	)
})

test("the phone's card is one card, and the claim raises the page's own words", () => {
	// **The claim and every update are one notification** (`NowPlayingService`'s
	// `NOTICE`): one id, one builder — `Playing.notification` — so a key pressed
	// in the shade repaints the words already standing instead of laying out a
	// second card beside them.
	const starts = [...NOW.matchAll(/startForeground\(([^,\n]+),/g)]
	assert.ok(starts.length > 0, "the service claims the foreground somehow")
	for (const [, id] of starts) assert.equal(id, "NOTICE", "the one id, always")
	assert.ok(
		NOW.includes("NotificationManagerCompat.from(context).notify(NowPlayingService.NOTICE"),
		"and `post` updates that same id",
	)

	// The claim is the page's card, not a smaller placeholder: `claim()` asks
	// `Playing` for exactly what `post` would post. A waiting card with a title
	// and nothing else used to be raised first and replaced after — which is
	// what a member saw flicker on every pause→play (`follow`'s own note).
	const claim = NOW.slice(NOW.indexOf("private fun claim("), NOW.indexOf("private fun raise("))
	assert.ok(
		claim.includes("Playing.notification(this) ?: bare()"),
		"the claim is the page's card; a bare one only when nothing is held",
	)
	assert.ok(
		NOW.includes("Notification.MediaStyle()"),
		"and it is the media card, with the session's own token",
	)
	// The title extra went with the placeholder: a service that can name the
	// sound only from a string can only ever draw a one-line card.
	assert.ok(!NOW.includes("EXTRA_TITLE"), "no title-only extra survives")
	const front = NOW.slice(NOW.indexOf("private fun front("), NOW.indexOf("private fun claim("))
	assert.ok(front.includes("claim()"), "the claim is what `front` raises")
})

test("a pause is not a stop: the standing card is updated, never torn down", () => {
	// **The flicker's mechanism, pinned.** `follow` used to `hush` — `stopService`
	// → `onDestroy` → `STOP_FOREGROUND_DETACH` — on every pause, and the next
	// play re-raised a card the shade had to lay out again (`startForeground`
	// then `post`, a race over the same id).
	const follow = NOW.slice(
		NOW.indexOf("private fun follow("),
		NOW.indexOf("fun clear(context: Context)"),
	)
	assert.ok(
		follow.includes("if (args.playing) serve(context)"),
		"playing asks for the claim",
	)
	assert.ok(!follow.includes("hush("), "a pause lets nothing go")
	assert.ok(!follow.includes("stopService"), "and stops no service")
	assert.equal(
		(NOW.match(/hush\(context\)/g) ?? []).length,
		1,
		"`hush` has one caller: the sound being over (`clear`)",
	)

	// …and the one stop left keeps a held sound's card standing: DETACH, never
	// REMOVE — a removed held card is a sound with no way back in for the member.
	const destroy = NOW.slice(
		NOW.indexOf("override fun onDestroy()"),
		NOW.indexOf("super.onDestroy()"),
	)
	assert.ok(destroy.includes("if (held)"), "the held sound branches first")
	assert.ok(
		destroy.indexOf("STOP_FOREGROUND_DETACH") <
			destroy.indexOf("STOP_FOREGROUND_REMOVE"),
		"DETACH under `held`, REMOVE only when nothing is held",
	)
	const elseArm = destroy.slice(destroy.indexOf("} else {"))
	assert.ok(
		elseArm.includes("STOP_FOREGROUND_REMOVE") && !elseArm.includes("DETACH"),
		"so no held card is ever taken down by us",
	)
})

test("the card's words are the page's own — artist and album included", () => {
	// **The page decides every word** (`NowPlaying.kt`'s header), so a blank
	// line on the card is a blank in `stores/sound.js`, not in the Kotlin. The
	// household's sounds are media records: a music file's probe carries its own
	// ID3/Vorbis `title`/`artist`/`album` (`slepau/kurji`'s `Probe`), and the
	// gallery's tile is where a play starts — so that is where the words come
	// from, through the one player and the one store.
	const describe = NOW.slice(
		NOW.indexOf("private fun describe("),
		NOW.indexOf("private fun paint("),
	)
	assert.ok(
		describe.includes("METADATA_KEY_ARTIST, args.artist") &&
			describe.includes("METADATA_KEY_ALBUM, args.album"),
		"the metadata is what the page said, never a word of its own",
	)
	// A record often carries only one of the two: the second line is the artist
	// when there is one, the album otherwise — never blank beside a full line.
	const card = NOW.slice(NOW.indexOf("fun notification("), NOW.indexOf("private fun post("))
	assert.ok(
		card.includes("args.artist.isNotBlank() -> args.artist") &&
			card.includes("args.album.isNotBlank() -> args.album"),
		"the second line falls back to the album (never blank beside a full one)",
	)

	// The page's own state, end to end: **the card is the room's**
	// (`web/common/stores/card.js::card_of` — the bar while a screen stands, the
	// hand's own element when none does), so a detached sound's words are the
	// one item's, and a music record's own tags are what fill them.
	const state = CARD.slice(CARD.indexOf("function own_card("))
	assert.ok(
		state.includes('artist: String(sound.artist || "")') &&
			state.includes('album: String(sound.album || "")'),
		"the hand's card words are the one item's",
	)
	assert.ok(
		PLAYER.includes('export let artist = ""') && /artist,\s*\n\s*album,/.test(PLAYER),
		"the family player carries both into `play()`",
	)
	assert.ok(
		KURJI_MEDIA.includes("probe_of(m)?.artist") && KURJI_MEDIA.includes("artist={tags.artist}"),
		"and a music record's own tags are what fill them",
	)

	// **The event road is unchanged**: a key travels the session's callback into
	// the page (`commands::EV_MEDIA` → `talebox://media` → `sound.js`), never a
	// second transport pressed here.
	assert.ok(NOW.includes("onPlay() = transport(\"play\")"), "the keys land in `transport`")
	assert.ok(NOW.includes("external fun report(action: String, position: Double)"), "which is JNI")
	assert.ok(COMMANDS.includes("EV_MEDIA"), "the event's own name")
	assert.ok(BRIDGE.includes('listen("talebox://media"'), "the bridge listens for it")
	assert.ok(SOUND.includes("on_media((cmd) =>"), "and the page presses its own table")
})
