package dev.talebox.app

import android.content.res.Configuration
import android.os.Bundle
import android.view.View
import android.webkit.WebView
import androidx.activity.OnBackPressedCallback
import androidx.activity.enableEdgeToEdge
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat

class MainActivity : TauriActivity() {
  private var webView: WebView? = null

  override fun onWebViewCreate(webView: WebView) {
    this.webView = webView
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
  }
}
