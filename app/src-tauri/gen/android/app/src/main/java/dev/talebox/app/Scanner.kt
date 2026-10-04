// The phone's own code scanner.
//
// The first-run screen's Scan button is this: `play-services-code-scanner`
// (ML Kit) asks Google Play services to show its camera UI and hand back one
// string — the box's pair code, which is the family key and its address. No
// CAMERA permission is declared and no camera code lives in this app; the
// scanning happens on the far side of Play services.
//
// Reached from Rust as the `"scanner"` plugin's `scan` command
// (`src/lib.rs` registers it, `commands::scan` calls it). Three answers, all
// of them a sentence a person can read:
//   - a code was read   → resolve `{value: "<the string>"}`
//   - the member backed out → resolve `{}` (Rust reads `value: None`)
//   - no scanner        → reject with the sentence below, never a dead button
package dev.talebox.app

import android.app.Activity
import app.tauri.annotation.Command
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import com.google.mlkit.vision.barcode.common.Barcode
import com.google.mlkit.vision.codescanner.GmsBarcodeScannerOptions
import com.google.mlkit.vision.codescanner.GmsBarcodeScanning

@TauriPlugin
class Scanner(private val activity: Activity) : Plugin(activity) {
  @Command
  fun scan(invoke: Invoke) {
    val options = GmsBarcodeScannerOptions.Builder()
      .setBarcodeFormats(Barcode.FORMAT_QR_CODE)
      .enableAutoZoom()
      .build()
    // A missing Play services must be a sentence, not a crash: the refusal
    // is the same whether the Task fails or the call itself does.
    try {
      GmsBarcodeScanning.getClient(activity, options)
        .startScan()
        .addOnSuccessListener { barcode ->
          val text = barcode.rawValue
          if (text.isNullOrEmpty()) {
            invoke.reject(NO_TEXT)
          } else {
            invoke.resolve(JSObject().put("value", text))
          }
        }
        .addOnCanceledListener {
          // Backing out is an answer, not a failure: resolve with no value and
          // the shell says the paste road is still there.
          invoke.resolve(JSObject())
        }
        .addOnFailureListener {
          invoke.reject(NO_SCANNER)
        }
    } catch (ex: Exception) {
      invoke.reject(NO_SCANNER)
    }
  }

  companion object {
    /** A code with no text in it is not an invite. */
    private const val NO_TEXT =
      "That code carried no text — try again, or paste the invite instead."

    /**
     * A phone without Google Play services (or one that can't fetch the
     * scanner module) is told so in a sentence, not left on a button that
     * did nothing.
     */
    private const val NO_SCANNER =
      "This phone has no QR scanner — Google Play services is missing or " +
        "can't provide it. Paste the invite link, the blob, or the family " +
        "key instead."
  }
}
