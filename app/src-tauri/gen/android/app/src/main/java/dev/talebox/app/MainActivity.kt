package dev.talebox.app

import android.os.Bundle
import android.view.View
import androidx.activity.enableEdgeToEdge
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat

class MainActivity : TauriActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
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
