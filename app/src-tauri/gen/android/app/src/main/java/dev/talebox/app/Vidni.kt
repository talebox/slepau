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
//
// The pose's **other** half lives here too, and it is one flag: a screen's
// window stays lit (`commands::screen_awake`) — see `awake` below. And the
// screen's **input** half: a television's remote is the page's keymap, so the
// keys Android would answer with a focus walk are replayed into the page
// (`Remote`, `MainActivity.dispatchKeyEvent`).
package dev.talebox.app

import android.app.Activity
import android.app.UiModeManager
import android.content.Context
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.view.WindowManager
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin

/** The window's one word: is this device a screen? (`commands::screen_awake`) */
@InvokeArg
class AwakeArgs {
  var awake: Boolean = false
}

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

  /**
   * **A screen's window stays lit, and a hand's sleeps.**
   *
   * `FLAG_KEEP_SCREEN_ON` is the mechanism: per-window, no permission, and it
   * leaves with the window — unlike a display wake lock, which a crash can
   * strand. The page decides the pose (`web/common/stores/pose.js`), so this
   * is a dumb setter: one flag, and a word that changes nothing is a no-op.
   *
   * The two reasons are the pose's own, not this flag's: a screen is a wall
   * display nobody touches, so the system's sleep timer must not dim it
   * mid-album; a hand is a phone in a pocket, and one that stayed lit would
   * drain the battery it was put away with. **So the hand's call clears the
   * flag** — it must not outlive the pose.
   *
   * The `activity` here is the one this plugin was born with, and a rotation
   * can build another; a window's flags are its own, so the last word is kept
   * in the companion and re-applied on the way in
   * (`MainActivity.onResume` → `reapply`). A process death forgets it, and the
   * page's boot says the pose again.
   */
  @Command
  fun awake(invoke: Invoke) {
    val word = try {
      invoke.parseArgs(AwakeArgs::class.java).awake
    } catch (err: Throwable) {
      invoke.reject("The window's word made no sense: $err")
      return
    }
    said = word
    activity.runOnUiThread { lit(activity, word) }
    invoke.resolve()
  }

  companion object {
    /** The last word the page said — per process, because a window is rebuilt. */
    @Volatile private var said = false

    /** A rebuilt window starts with no flags: say the word again on the way in. */
    @JvmStatic fun reapply(activity: Activity) {
      lit(activity, said)
    }

    /** **Is this window a screen?** The pose's own word, said by the page
     *  (`commands::screen_awake`) and the gate on a remote's keys: a hand's
     *  media keys belong to its media session (`NowPlaying.kt`), and a hand has
     *  no D-pad to take. Before the page has said anything, this is a hand. */
    @JvmStatic fun screen(): Boolean = said

    private fun lit(activity: Activity, awake: Boolean) {
      val window = activity.window
      val flag = WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON
      val on = (window.attributes.flags and flag) != 0
      if (on == awake) return
      if (awake) {
        window.addFlags(flag)
      } else {
        window.clearFlags(flag)
      }
    }
  }
}

/**
 * **A television's remote, said to the page** — the other half of the room's
 * one keymap (`Vidni.svelte`, `vidni.js::remote_act`).
 *
 * `MainActivity.dispatchKeyEvent` consumes the Android event (the WebView would
 * otherwise raise a click on whatever has the focus, and walk it with up/down)
 * and calls this, so **one press is one answer**: the page hears the bridge's
 * replay (`bridge.js`'s `talebox://key`) and nothing else. The page is what
 * says what a key means; this side only carries it.
 */
object Remote {
  /** One key down or up: the name a DOM `key` would carry, the phase
   *  (`"down"`/`"up"`), and whether Android called it a repeat. The core's end
   *  is `commands::key` (`commands.rs`). */
  @JvmStatic external fun key(key: String, phase: String, repeat: Boolean)
}
