// The camera the scanner owns.
//
// `com.google.mlkit:barcode-scanning` is a *detector*, not a UI — it turns one
// frame into barcodes. So the preview and the frame loop are ours: CameraX
// binds the back camera to this activity's lifecycle, `LifecycleCameraController`
// drives preview plus image analysis, ML Kit reads each frame, and the first QR
// code carrying text finishes the activity with that string. No network and no
// Play services app anywhere in the path: the model ships inside the APK.
//
// Opened by `Scanner` (the Tauri plugin) only after CAMERA is granted; the
// string it returns is the box's pair code, which Rust hands to the shell and
// `family_set` still parses. Nothing here dials anything.
package dev.talebox.app

import android.app.Activity
import android.content.Intent
import android.graphics.Color
import android.os.Bundle
import android.util.TypedValue
import android.view.Gravity
import android.widget.FrameLayout
import android.widget.TextView
import androidx.appcompat.app.AppCompatActivity
import androidx.camera.core.ImageAnalysis
import androidx.camera.core.ImageProxy
import androidx.camera.view.CameraController
import androidx.camera.view.LifecycleCameraController
import androidx.camera.view.PreviewView
import com.google.mlkit.vision.barcode.BarcodeScanner
import com.google.mlkit.vision.barcode.BarcodeScannerOptions
import com.google.mlkit.vision.barcode.BarcodeScanning
import com.google.mlkit.vision.barcode.common.Barcode
import com.google.mlkit.vision.common.InputImage
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors

class QrScanActivity : AppCompatActivity() {
  private val analysis: ExecutorService = Executors.newSingleThreadExecutor()

  private val scanner: BarcodeScanner by lazy {
    BarcodeScanning.getClient(
      BarcodeScannerOptions.Builder().setBarcodeFormats(Barcode.FORMAT_QR_CODE).build()
    )
  }

  /** One code is enough: the first frame that yields text ends the scan. */
  private var handedOver = false

  override fun onCreate(savedInstanceState: Bundle?) {
    super.onCreate(savedInstanceState)
    val preview = PreviewView(this)
    setContentView(
      FrameLayout(this).apply {
        setBackgroundColor(Color.BLACK)
        addView(preview, FrameLayout.LayoutParams(MATCH, MATCH))
        addView(
          hint(),
          FrameLayout.LayoutParams(MATCH, WRAP).apply {
            gravity = Gravity.BOTTOM or Gravity.CENTER_HORIZONTAL
            bottomMargin = dp(48)
          }
        )
      }
    )

    val controller = LifecycleCameraController(this).apply {
      setEnabledUseCases(CameraController.IMAGE_ANALYSIS)
      setImageAnalysisBackpressureStrategy(ImageAnalysis.STRATEGY_KEEP_ONLY_LATEST)
      setImageAnalysisAnalyzer(analysis, ::readFrame)
    }
    preview.controller = controller
    controller.bindToLifecycle(this)
  }

  private fun hint(): TextView = TextView(this).apply {
    setTextColor(Color.WHITE)
    setTextSize(TypedValue.COMPLEX_UNIT_SP, 16f)
    setPadding(dp(24), dp(12), dp(24), dp(12))
    gravity = Gravity.CENTER
    text = getString(R.string.scan_hint)
  }

  /** One frame in, one string out: ML Kit's on-device detector, no network. */
  private fun readFrame(frame: ImageProxy) {
    val media = frame.image
    if (media == null) {
      frame.close()
      return
    }
    scanner.process(InputImage.fromMediaImage(media, frame.imageInfo.rotationDegrees))
      .addOnSuccessListener { barcodes ->
        val text = barcodes.firstOrNull { !it.rawValue.isNullOrEmpty() }?.rawValue
        if (text != null && !handedOver) {
          handedOver = true
          setResult(Activity.RESULT_OK, Intent().putExtra(EXTRA_VALUE, text))
          finish()
        }
      }
      .addOnCompleteListener { frame.close() }
  }

  override fun onDestroy() {
    analysis.shutdown()
    super.onDestroy()
  }

  private fun dp(value: Int): Int = (value * resources.displayMetrics.density).toInt()

  companion object {
    /** The one string this activity hands back. */
    const val EXTRA_VALUE = "value"

    private const val MATCH = FrameLayout.LayoutParams.MATCH_PARENT
    private const val WRAP = FrameLayout.LayoutParams.WRAP_CONTENT
  }
}
