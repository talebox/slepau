package dev.talebox.app

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.os.Build
import android.os.Bundle
import android.view.KeyEvent
import android.view.View
import android.webkit.WebView
import androidx.activity.OnBackPressedCallback
import androidx.activity.enableEdgeToEdge
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import org.unifiedpush.android.connector.UnifiedPush

class MainActivity : TauriActivity() {
  private var webView: WebView? = null

  override fun onWebViewCreate(webView: WebView) {
    this.webView = webView
    // A download the WebView starts is the app's to finish, not the void's:
    // wry ships no Android download behaviour and this listener is the only
    // place the WebView asks (`Downloads.kt`).
    Downloads.attach(webView)
    // The webview's default ground is white, which flashes before first paint.
    // Fine in the light scheme; in the dark one match the launcher's ground
    // (ic_launcher_background) so launch is one color end to end.
    val night = resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK
    if (night == Configuration.UI_MODE_NIGHT_YES) {
      webView.setBackgroundColor(0xFF152017.toInt())
    }
  }

  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
    // The generated TauriActivity opts out of wry's back handling, so with no
    // callback of our own the system default backgrounds the app on every
    // Back press — three levels deep in media, Back must not vanish the app.
    // Walk the SPA's history (the bridge wraps pushState, so Chromium's
    // back-forward list is real), then background. Tradeoff, accepted: an
    // always-enabled callback degrades the predictive back-to-home animation;
    // we take that over correctness.
    onBackPressedDispatcher.addCallback(this, object : OnBackPressedCallback(true) {
      override fun handleOnBackPressed() {
        val wv = webView
        if (wv != null && wv.canGoBack()) {
          wv.goBack()
        } else {
          moveTaskToBack(true)
        }
      }
    })
    // Edge-to-edge is enforced on Android 15+, but the webview must not sit
    // under the notch (its taps die on the system's edge) or under the
    // keyboard (half the page unreachable while typing). Pad the content by
    // whatever the system is holding: bars, cutout, and the keyboard when
    // it's up.
    val content = findViewById<View>(android.R.id.content)
    ViewCompat.setOnApplyWindowInsetsListener(content) { v, insets ->
      val held = insets.getInsets(
        WindowInsetsCompat.Type.systemBars()
          or WindowInsetsCompat.Type.displayCutout()
          or WindowInsetsCompat.Type.ime()
      )
      v.setPadding(held.left, held.top, held.right, held.bottom)
      WindowInsetsCompat.CONSUMED
    }
    Notices.channel(this)
    listen()
    landed(intent)
  }

  override fun onNewIntent(intent: Intent) {
    super.onNewIntent(intent)
    landed(intent)
  }

  override fun onResume() {
    super.onResume()
    visible = true
    // A window's flags are its own: a rotation or a config change builds a new
    // one with none, and a screen must not dim because of it. `Vidni` kept the
    // last word the page said (`commands::screen_awake`), so the way in says it
    // again — a no-op for a hand, and for a screen already lit.
    Vidni.reapply(this)
  }

  override fun onPause() {
    super.onPause()
    visible = false
  }

  /**
   * **A television's remote is the page's** (`docs/vidni.md` §7.3).
   *
   * The WebView's own answer to a D-pad is the browser's: centre raises a click
   * on whatever has the focus, and up/down walk the focus between controls —
   * which is exactly what the room does not want (the owner, 2026-11-30: *"could
   * we make the center button play/pause and top/bottom buttons not do anything
   * for now"*). So the keys are taken before the WebView sees them and replayed
   * as the page's own `keydown`/`keyup` (`Remote.key` → `commands::key` →
   * `bridge.js`), where the room's one keymap lives (`Vidni.svelte`,
   * `vidni.js::remote_act`).
   *
   * **Consuming them is the double-fire guard**: a key that returns `true` here
   * never reaches the WebView, so the page hears the replay and nothing else.
   * Only a screen does this — `Vidni.screen()` is the pose's own word
   * (`commands::screen_awake`) — because a hand's media keys are its media
   * session's (`NowPlaying.kt`), and a hand has no D-pad.
   */
  override fun dispatchKeyEvent(event: KeyEvent): Boolean {
    if (!Vidni.screen()) return super.dispatchKeyEvent(event)
    val phase = when (event.action) {
      KeyEvent.ACTION_DOWN -> "down"
      KeyEvent.ACTION_UP -> "up"
      else -> return super.dispatchKeyEvent(event)
    }
    val key = when (event.keyCode) {
      KeyEvent.KEYCODE_DPAD_CENTER, KeyEvent.KEYCODE_ENTER -> "Enter"
      // **a media key with a session held is the session's** (`NowPlaying.kt`):
      // the system routes media buttons to the `MediaSession`, whose callback
      // presses the same page (`talebox://media` → `stores/sound.js`), so taking
      // the key here as well would press one press twice. With no session held
      // (a film's own strip, a still), this is the only road left.
      KeyEvent.KEYCODE_MEDIA_PLAY_PAUSE ->
        if (Playing.held()) return super.dispatchKeyEvent(event) else "MediaPlayPause"
      // **the vertical axis is nothing, for now**: consumed and never replayed,
      // so neither the WebView nor the page moves anything
      KeyEvent.KEYCODE_DPAD_UP, KeyEvent.KEYCODE_DPAD_DOWN -> return true
      else -> return super.dispatchKeyEvent(event)
    }
    Remote.key(key, phase, event.repeatCount > 0)
    return true
  }

  /**
   * A notice was tapped. The path is one of the shell's own; the core
   * emits it as `talebox://open` and `bridge.js` clicks an `<a href>` with
   * it, so the delegator swaps the island as well as the URL.
   *
   * Spent once: the Intent outlives the tap, and re-opening the same note
   * every time the app is brought forward would be a haunting.
   */
  private fun landed(intent: Intent?) {
    val path = intent?.getStringExtra(Notices.EXTRA_PATH) ?: return
    intent.removeExtra(Notices.EXTRA_PATH)
    Wake.open(path)
  }

  /**
   * Asks whatever UnifiedPush distributor is on this phone for an address
   * to be woken at — the family's own ntfy, or any other; that choice is
   * the member's and never ours.
   *
   * No distributor is not a failure. It is the ordinary case, it is
   * silent, and it means everything catches up when the app is opened,
   * exactly as before (docs/notifications.md, "The phone").
   *
   * Re-registering at every start is deliberate: it is how an address that
   * rotated while nobody was looking finds its way back to the node.
   */
  private fun listen() {
    if (UnifiedPush.getAckDistributor(this) != null) {
      askToSpeak()
      UnifiedPush.register(this)
      return
    }
    UnifiedPush.tryUseCurrentOrDefaultDistributor(this) { found ->
      if (!found) return@tryUseCurrentOrDefaultDistributor
      askToSpeak()
      UnifiedPush.register(this)
    }
  }

  /**
   * Android 13 and up shows nothing that wasn't asked for.
   *
   * Asked only once there is a distributor to be woken by: somebody with
   * none will never see a bubble, and a permission sheet about nothing is
   * worse than no bubble. A refusal is an answer — nothing is asked twice
   * and nothing is said about it.
   */
  private fun askToSpeak() {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) return
    val allowed = checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS)
    if (allowed == PackageManager.PERMISSION_GRANTED) return
    requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), ASK_TO_SPEAK)
  }

  companion object {
    @Volatile private var visible = false

    /**
     * Is the member looking at us right now? A bubble about something
     * already on their screen is noise, and only the OS knows — a wake has
     * no window to ask (`notify::in_front` is the desktop's answer to the
     * same question).
     */
    @JvmStatic fun inFront(): Boolean = visible

    private const val ASK_TO_SPEAK = 8210
  }
}
