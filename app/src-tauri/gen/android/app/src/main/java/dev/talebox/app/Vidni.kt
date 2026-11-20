// **Which device this is** — the hardware half of the screen pose
// (`docs/vidni.md` §1), read the way `Scanner.kt` reads its camera.
//
// A device can be a screen: a television, a tabletop, a phone. Nothing in a
// user-agent says so honestly, so the side that can see the hardware says it
// once per boot:
//
//   ui_mode   UiModeManager.getCurrentModeType() — the Configuration
//             UI_MODE_TYPE_* number (4 television, 5 appliance, 1 normal)
//   touch     hasSystemFeature(FEATURE_TOUCHSCREEN)
//
// Rust asks through the `"vidni"` plugin (`commands::hardware`) and owns the
// answer: the member's word is a file beside `device.key`, and
// `core::vidni::resolve` turns the two into the pose. This file decides
// nothing — it only reads what Android already knows.
package dev.talebox.app

import android.app.Activity
import android.app.UiModeManager
import android.content.Context
import android.content.pm.PackageManager
import android.content.res.Configuration
import app.tauri.annotation.Command
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin

@TauriPlugin
class Vidni(private val activity: Activity) : Plugin(activity) {
  /**
   * One sentence, answered once. A manager Android somehow didn't hand over is
   * a normal device, not a television — guessing "screen" from a failure would
   * put the app behind a pose nobody asked for.
   */
  @Command
  fun hardware(invoke: Invoke) {
    val mode = try {
      (activity.getSystemService(Context.UI_MODE_SERVICE) as? UiModeManager)
        ?.currentModeType ?: Configuration.UI_MODE_TYPE_NORMAL
    } catch (ex: Exception) {
      Configuration.UI_MODE_TYPE_NORMAL
    }
    val touch = try {
      activity.packageManager.hasSystemFeature(PackageManager.FEATURE_TOUCHSCREEN)
    } catch (ex: Exception) {
      false
    }
    invoke.resolve(JSObject().put("ui_mode", mode).put("touch", touch))
  }
}
