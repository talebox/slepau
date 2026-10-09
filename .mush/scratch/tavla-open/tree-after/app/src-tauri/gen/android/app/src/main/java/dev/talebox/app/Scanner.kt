// The phone's own code scanner — the camera is ours now.
//
// The first-run screen's Scan button is this: it asks for CAMERA, opens
// `QrScanActivity` (our CameraX preview + ML Kit's on-device detector) and
// hands back one string — the box's pair code, which is the family key and
// its address. ML Kit is the *bundled* flavour (`com.google.mlkit:
// barcode-scanning`), so the detector and its model ship inside this APK and
// inference runs on-device: no Play services *app* is needed. It is still
// Google code — see app/readme.md, "The scanner" — and that is the one
// place this app takes any.
//
// Reached from Rust as the `"scanner"` plugin's `scan` command
// (`src/lib.rs` registers it, `commands::scan` calls it). Four answers, all
// of them a sentence a person can read:
//   - a code was read   → resolve `{value: "<the string>"}`
//   - the member backed out → resolve `{}` (Rust reads `value: None`)
//   - camera denied     → reject with the sentence below, never a dead button
//   - no camera at all  → the same, named honestly
package dev.talebox.app

import android.Manifest
import android.app.Activity
import android.content.Intent
import android.content.pm.PackageManager
import androidx.activity.result.ActivityResult
import androidx.core.content.ContextCompat
import app.tauri.annotation.ActivityCallback
import app.tauri.annotation.Command
import app.tauri.annotation.Permission
import app.tauri.annotation.PermissionCallback
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin

@TauriPlugin(
  permissions = [Permission(strings = [Manifest.permission.CAMERA], alias = "camera")]
)
class Scanner(private val activity: Activity) : Plugin(activity) {
  @Command
  fun scan(invoke: Invoke) {
    when {
      // A phone with no camera can install this app (`<uses-feature …required="false"/>`)
      // and would otherwise be sent to a black preview: say so instead.
      !activity.packageManager.hasSystemFeature(PackageManager.FEATURE_CAMERA_ANY) ->
        invoke.reject(NO_CAMERA)
      granted() -> open(invoke)
      // The runtime grant is asked before the camera opens; a denied one comes
      // back to `scanWithPermission`, which refuses in a sentence rather than
      // opening an activity that can only show black.
      else -> requestPermissionForAlias("camera", invoke, "scanWithPermission")
    }
  }

  @PermissionCallback
  private fun scanWithPermission(invoke: Invoke) {
    if (granted()) open(invoke) else invoke.reject(NO_PERMISSION)
  }

  /**
   * Opens our camera activity and waits for its one string. Backing out is an
   * answer, not a failure: a cancel resolves with no value and the shell says
   * the paste road is still there.
   */
  private fun open(invoke: Invoke) {
    try {
      startActivityForResult(invoke, Intent(activity, QrScanActivity::class.java), "scanResult")
    } catch (ex: Exception) {
      invoke.reject(NO_CAMERA)
    }
  }

  @ActivityCallback
  private fun scanResult(invoke: Invoke, result: ActivityResult) {
    if (result.resultCode != Activity.RESULT_OK) {
      invoke.resolve(JSObject())
      return
    }
    val text = result.data?.getStringExtra(QrScanActivity.EXTRA_VALUE)
    if (text.isNullOrEmpty()) {
      invoke.reject(NO_TEXT)
    } else {
      invoke.resolve(JSObject().put("value", text))
    }
  }

  private fun granted(): Boolean =
    ContextCompat.checkSelfPermission(activity, Manifest.permission.CAMERA) ==
      PackageManager.PERMISSION_GRANTED

  companion object {
    /** A code with no text in it is not an invite. */
    private const val NO_TEXT =
      "That code carried no text — try again, or paste the invite instead."

    /**
     * A member who said no to the camera, or a phone with none, is told so in
     * a sentence and pointed at the road that works — never left on a button
     * that did nothing.
     */
    private const val NO_PERMISSION =
      "This phone won't let the app use its camera, so it can't scan. Paste " +
        "the invite link, the blob, or the family key instead — or allow the " +
        "camera in Settings."

    private const val NO_CAMERA =
      "This phone has no camera to scan with. Paste the invite link, the " +
        "blob, or the family key instead."
  }
}
