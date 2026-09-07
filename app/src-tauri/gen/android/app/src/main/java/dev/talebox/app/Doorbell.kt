package dev.talebox.app

import android.content.Context
import android.os.PowerManager
import android.util.Log
import java.util.concurrent.Executors
import org.unifiedpush.android.connector.FailedReason
import org.unifiedpush.android.connector.PushService
import org.unifiedpush.android.connector.data.PushEndpoint
import org.unifiedpush.android.connector.data.PushMessage

/**
 * The doorbell — what a UnifiedPush distributor rings.
 *
 * The push carries nothing. Not "nothing much": the sender has no body
 * parameter at all (`common::push`), so there is no message here to read
 * and no title to leak. What a wake does instead is start the core
 * briefly — connect, re-read the views, diff against what this phone
 * already holds — and say whatever came out of that. Then it sleeps.
 * **No foreground service, no sticky notice, no socket held**: the node
 * holds the state, and this is a doorbell, not a wire.
 *
 * No distributor installed means none of this ever runs, and everything
 * catches up the next time the app is opened — exactly as it did before
 * any of this existed. That path is silent, not an error.
 */
class Doorbell : PushService() {
  /**
   * Every callback lands on the main thread and every one of them talks to
   * a node, so none of them may run there.
   *
   * The distributor holds a ten-second wake lock and unbinds this service
   * after five, which is not enough for a phone that has been asleep, so
   * we take a lock of our own for as long as the look actually takes.
   */
  private val work = Executors.newSingleThreadExecutor()

  override fun onMessage(message: PushMessage, instance: String) {
    val context = applicationContext
    awake("look") {
      Notices.sayAll(context, Wake.pass(context.dataDir.absolutePath, MainActivity.inFront()))
    }
  }

  override fun onNewEndpoint(endpoint: PushEndpoint, instance: String) {
    val context = applicationContext
    awake("address") { Wake.endpoint(context.dataDir.absolutePath, KIND, endpoint.url) }
  }

  override fun onUnregistered(instance: String) {
    val context = applicationContext
    awake("withdraw") { Wake.endpoint(context.dataDir.absolutePath, KIND, "") }
  }

  override fun onRegistrationFailed(reason: FailedReason, instance: String) {
    // A network hiccup is temporary and the address we hold is still the
    // right one. Anything else means this phone is not going to be woken,
    // and the node should stop trying rather than ring a dead bell — the
    // next enrolment sends `push: null` and the wakes stop.
    if (reason == FailedReason.NETWORK) return
    val context = applicationContext
    awake("withdraw") { Wake.endpoint(context.dataDir.absolutePath, KIND, "") }
  }

  override fun onDestroy() {
    super.onDestroy()
    // Stops taking new work; a look already underway finishes.
    work.shutdown()
  }

  /** Off the main thread, with the CPU held for as long as it takes. */
  private fun awake(what: String, block: () -> Unit) {
    val power = getSystemService(Context.POWER_SERVICE) as? PowerManager
    val lock = power?.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "talebox:$what")
    lock?.acquire(HELD_MS)
    work.execute {
      try {
        block()
      } catch (err: Throwable) {
        // Failures say nothing, ever: a doorbell nobody could answer is
        // our plumbing, and the next open is the truth anyway.
        Log.d(TAG, "The doorbell went nowhere: $err")
      } finally {
        if (lock != null && lock.isHeld) lock.release()
      }
    }
  }

  companion object {
    /** The lane we speak, as the node stores it (`wake::UNIFIEDPUSH`). */
    const val KIND = "unifiedpush"

    private const val TAG = "Talebox"

    /**
     * A ceiling, not a plan: the look gives up on the node well before
     * this (`wake::PATIENCE`), and the lock is released the moment it is
     * done either way.
     */
    private const val HELD_MS = 30_000L
  }
}
