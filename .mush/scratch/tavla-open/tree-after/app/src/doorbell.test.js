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
