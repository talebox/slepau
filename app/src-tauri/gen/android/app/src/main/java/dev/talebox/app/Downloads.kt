package dev.talebox.app

import android.content.Intent
import android.net.Uri
import android.util.Log
import android.webkit.DownloadListener
import android.webkit.WebView
import org.json.JSONObject

/**
 * The WebView's own download, on a phone.
 *
 * wry ships no download behaviour on Android at all: the desktop hangs
 * `lib.rs::on_download` on wry's hook, and Android's wry ports that hook
 * not at all, so a download the WebView starts and nothing else catches is
 * simply dropped — no sheet, no file, no word. `setDownloadListener` below
 * is that missing hook, and this is everything behind it.
 *
 * It is not the whole download story, and it is not the first half of it. A
 * page's `<a download>` on a node path never reaches here: `bridge.js`
 * intercepts the tap and hands it to the core before the WebView can act.
 * What lands here is the download *no click explains* — a navigation a node
 * answers with `Content-Disposition: attachment`, a form post, a script's
 * `location`. Both roads end in the same place, and the split between them
 * is `lib.rs::external`'s:
 *
 *   - **our own origin** (`tauri.localhost`): the bytes are the family's, and
 *     only the core holds the cookie that fetches them (`http::fetch_bytes`).
 *     So this asks the page's bridge — `window.__talebox__.download` — which
 *     is exactly the door an `<a download>` tap uses: the core fetches, the
 *     member's own save sheet writes where they choose (`commands::download`,
 *     SAF's `ACTION_CREATE_DOCUMENT`, Downloads among the folders it offers).
 *     Chrome has none of these keys, so this road never leaves the app for
 *     the app's own doors.
 *   - **anywhere else that is public** (`http`/`https`): the system browser's
 *     business, the same road an external link takes — it fetches and saves.
 *
 * A `blob:` or `data:` download names no host this can read: its bytes live
 * only in the page's own memory, no fetch outside the page can reach them,
 * and it reaches neither road. It is said in the log rather than pretended.
 * Nothing in these bundles starts one today.
 */
object Downloads {
  private const val TAG = "Talebox"

  /**
   * The host the webview sees us as. wry serves the custom scheme over http
   * on Android (`protocol.rs::ORIGIN`), and `lib.rs::external` treats this
   * same host as ours.
   */
  private const val OURS = "tauri.localhost"

  /**
   * The name a `Content-Disposition` offers — `filename="x.apk"`, or the
   * `filename*=UTF-8''x.apk` spelling. The node's release lane sends one
   * (`release.rs::file_response`), and a phone's Downloads folder is where
   * that name ends up, so it is read rather than thrown away.
   */
  private val FILENAME =
    Regex("""filename\*?=(?:UTF-8'')?"?([^";]+)""", RegexOption.IGNORE_CASE)

  /**
   * Ties the listener to the one WebView Tauri builds. Called from
   * `MainActivity.onWebViewCreate`, which is the only place the WebView
   * exists before a page can start a download.
   */
  fun attach(webView: WebView) {
    webView.setDownloadListener { url, _, contentDisposition, _, _ ->
      val uri = Uri.parse(url)
      when {
        uri.host == OURS -> ask(webView, url, name_of(contentDisposition, uri))
        uri.scheme == "http" || uri.scheme == "https" -> leave(webView, url)
        else -> Log.d(TAG, "A download this app can't take: $url")
      }
    }
  }

  /**
   * The core's door, through the page that holds it: the bridge owns the
   * "is this the core's path" question, and the core owns the fetch and the
   * save sheet. This side only knows the URL was ours.
   */
  private fun ask(webView: WebView, url: String, name: String) {
    val js =
      "window.__talebox__ && window.__talebox__.download(" +
        "${JSONObject.quote(url)}, ${JSONObject.quote(name)})"
    webView.evaluateJavascript(js, null)
  }

  /** A public URL: the system browser, the same road an external link takes. */
  private fun leave(webView: WebView, url: String) {
    try {
      webView.context.startActivity(
        Intent(Intent.ACTION_VIEW, Uri.parse(url))
          .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
      )
    } catch (err: Exception) {
      // No browser installed is an answer, not a crash: the tap did nothing,
      // and the log is the only place left to say so.
      Log.d(TAG, "No browser would take $url: $err")
    }
  }

  /**
   * The header's own filename, else the URL's last segment, else "download"
   * — the same fallback `http::filename_of` keeps on the far side, so this
   * invents no name the core would not have.
   */
  private fun name_of(contentDisposition: String?, uri: Uri): String {
    val offered = contentDisposition?.let { FILENAME.find(it)?.groupValues?.get(1) }
    if (!offered.isNullOrBlank()) return offered.trim()
    return uri.lastPathSegment?.takeIf { it.isNotBlank() } ?: "download"
  }
}
