// The file a download just wrote, as the system's to notice.
//
// A SAF document is not a path: the provider made the row — and its
// `OpenableColumns.SIZE` — when the sheet created it, and a descriptor that
// this process wrote and closed makes no provider look again. The bytes are
// right (`commands::download`'s `write_all` then drop is a `write(2)` and a
// `close(2)`, and nothing needs a flush) while Files, Downloads, the gallery
// and Recents read 0, because nothing told MediaProvider the file moved.
//
// So the core asks this, straight after the drop, and this is the whole of
// it: one document URI, one scan, three roads in the order the platform
// prefers —
//
//   1. the provider's own scan, `ContentResolver.call(uri, "scan_file", …)`:
//      MediaProvider's call for a row it owns, and what Downloads' provider
//      forwards; it answers null when nobody took it;
//   2. `DocumentsContract.getDocumentId` for an `externalstorage` document,
//      whose id is a volume and a path (`primary:Download/x.zip`), so the
//      path the public scanner speaks can be built;
//   3. `MediaScannerConnection.scanFile` — the public scanner, and still the
//      only public one: this compileSdk's `MediaStore` has no `scanFile` at
//      all (checked against `android-36/android.jar`).
//
// Reached from Rust as the `"media"` plugin's `scan_file` command
// (`src/lib.rs` registers it, `commands::download` calls it — and the call is
// Rust-only, so the ACL stays `core:default`). A failure is refused in a
// sentence and logged by the core; it never fails the download, because the
// file is on disk either way and a rescan is the system's to refuse.
package dev.talebox.app

import android.app.Activity
import android.content.Context
import android.media.MediaScannerConnection
import android.net.Uri
import android.os.Environment
import android.provider.DocumentsContract
import android.util.Log
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.Plugin
import java.io.File

@InvokeArg
class ScanFileArgs {
  lateinit var uri: String
}

@TauriPlugin
class Media(private val activity: Activity) : Plugin(activity) {
  private val context: Context get() = activity.applicationContext

  @Command
  fun scan_file(invoke: Invoke) {
    val uri = Uri.parse(invoke.parseArgs(ScanFileArgs::class.java).uri)
    try {
      scan(uri)
      invoke.resolve()
    } catch (err: Exception) {
      invoke.reject("The file is saved, but the system would not rescan it: $err")
    }
  }

  /**
   * The provider first, then the path. A provider that does not know the
   * call is an answer too — it falls through to the document's own id.
   */
  private fun scan(uri: Uri) {
    val resolver = context.contentResolver
    val scanned = try {
      resolver.call(uri, SCAN_FILE, null, null) != null
    } catch (err: Exception) {
      Log.d(TAG, "The provider would not scan $uri itself: $err")
      false
    }
    if (scanned) {
      Log.d(TAG, "Asked the provider to rescan $uri.")
      return
    }
    val file = file_of(uri)
    if (file == null || !file.exists()) {
      Log.d(TAG, "Nothing to rescan at $uri.")
      return
    }
    MediaScannerConnection.scanFile(context, arrayOf(file.absolutePath), null, null)
    Log.d(TAG, "Asked the media scanner to rescan ${file.absolutePath}.")
  }

  /**
   * The path behind an `externalstorage` document. Its id is a volume and a
   * path relative to that volume's root — `primary:Download/x.zip`,
   * `XXXX-XXXX:Movies/x.mp4`, or an absolute one from Downloads' older
   * `raw:` ids. `DocumentsContract` publishes the id itself, which is a
   * more public road than any provider column; a `msf:` id names a media
   * row and not a path, so it answers null — and the provider's own scan
   * above is the road that was already tried for it.
   */
  private fun file_of(uri: Uri): File? {
    val id = try {
      DocumentsContract.getDocumentId(uri)
    } catch (err: Exception) {
      Log.d(TAG, "No document id on $uri: $err")
      return null
    }
    val colon = id.indexOf(':')
    if (colon <= 0) return null
    val volume = id.substring(0, colon)
    val path = id.substring(colon + 1)
    if (path.startsWith("/")) return File(path)
    val root = if (volume == "primary") {
      // The volume's own root. Deprecated, and still the only public mapping
      // from a document id's `primary` to a path.
      @Suppress("DEPRECATION")
      Environment.getExternalStorageDirectory()
    } else {
      File("/storage/$volume")
    }
    return File(root, path)
  }

  companion object {
    private const val TAG = "Talebox"

    /** MediaProvider's own call name; the provider answers null for none. */
    private const val SCAN_FILE = "scan_file"
  }
}
