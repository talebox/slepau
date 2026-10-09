package dev.talebox.app

import android.content.Context
import android.os.PowerManager
import android.util.Log
import java.util.concurrent.ExecutorService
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
 *
 * One ring is never alone: a distributor that reconnects flushes the wakes
 * it cached while the phone was away, so a burst arrives where one was
 * meant. Every wake still says only *look* (`common::push` has no body to
 * carry), so a burst is answered by one look and at most one more behind
 * it (`ring`) — not one look per ring.
 */
class Doorbell : PushService() {
  /**
   * Every callback lands on the main thread and every one of them talks to
   * a node, so none of them may run there.
   *
   * The distributor holds a ten-second wake lock and unbinds this service
   * after five, which is not enough for a phone that has been asleep, so
   * we take a lock of our own for as long as the look actually takes.
   *
   * `var`, not `val`: a distributor unbinds us when it is done and Android
   * destroys the service, but the connector can still hand a later ring to
   * this same, stale instance. An `execute` on the executor `onDestroy`
   * shut down throws `RejectedExecutionException` — which used to escape
   * `onMessage` before the wake lock was even taken, so the ring died with
   * no witness anywhere (the warm-process silence, 2026-10-05).
   */
  @Volatile private var work = Executors.newSingleThreadExecutor()

  override fun onMessage(message: PushMessage, instance: String) {
    ring(applicationContext)
  }

  override fun onNewEndpoint(endpoint: PushEndpoint, instance: String) {
    val context = applicationContext
    // An address arriving is exactly the kind of thing nobody could see
    // today: the next ring depends on it, and it is never spoken of again.
    Log.i(TAG, "Doorbell: an address arrived; keeping it.")
    awake("address") { Wake.endpoint(context.dataDir.absolutePath, KIND, endpoint.url) }
  }

  override fun onUnregistered(instance: String) {
    val context = applicationContext
    Log.i(TAG, "Doorbell: this phone's address was withdrawn.")
    awake("withdraw") { Wake.endpoint(context.dataDir.absolutePath, KIND, "") }
  }

  override fun onRegistrationFailed(reason: FailedReason, instance: String) {
    // A network hiccup is temporary and the address we hold is still the
    // right one. Anything else means this phone is not going to be woken,
    // and the node should stop trying rather than ring a dead bell — the
    // next enrolment sends `push: null` and the wakes stop.
    if (reason == FailedReason.NETWORK) return
    val context = applicationContext
    Log.i(TAG, "Doorbell: no address to be had ($reason); giving up the old one.")
    awake("withdraw") { Wake.endpoint(context.dataDir.absolutePath, KIND, "") }
  }

  override fun onDestroy() {
    super.onDestroy()
    // Stops this lane taking new work; a look already underway finishes.
    // A ring that arrives on this instance anyway is handed a fresh lane
    // rather than dropped (`lane`).
    work.shutdown()
  }

  /**
   * A ring's place in the look lane.
   *
   * At most one look is in flight, and at most one waits behind it. A ring
   * that lands while a look is reading is not a courtesy second look, and
   * not a dropped one either: the look it waits on may have read the
   * sidebar before this ring's write was there, so the ring is owed a
   * fresh read — but it is *one* fresh read however many rings land, since
   * no wake carries a body to tell them apart.
   *
   * A folded ring is nothing but the count: no look, no wake lock. What it
   * leaves behind is `finished`'s line about it.
   */
  private fun ring(context: Context) {
    synchronized(gate) {
      if (inFlight) {
        folded += 1
        return
      }
      inFlight = true
    }
    look(context)
  }

  /**
   * One whole look, on the lane, the CPU held for as long as it takes.
   *
   * `front` is read at the instant the look is claimed, not when its turn
   * comes: for a ring that is the ring's own thread — by the time the look
   * runs the member may have looked away — and for the look behind it is
   * the lane's thread, at the moment the look it waited on finished.
   * `MainActivity::inFront` is a `@Volatile` flag and no window, so either
   * thread may ask it.
   */
  private fun look(context: Context) {
    val front = MainActivity.inFront()
    val queued = awake("look") {
      try {
        // The phone-side half of a notification has no other witness. The
        // wake carries nothing (`common::push`), so what was rung for, what
        // the core answered and what went up on screen are all there is —
        // and logcat is where a phone's reader actually is
        // (`lib.rs::init_logging` sends the core's own lines here too).
        Log.i(TAG, "Doorbell: rung; in front=$front; looking.")
        val said = Wake.pass(context.dataDir.absolutePath, front)
        val rows = Notices.sayAll(context, said)
        val bytes = said.toByteArray(Charsets.UTF_8).size
        Log.i(
          TAG,
          "Doorbell: $bytes bytes back, " +
            "${rows.notices} to say, ${rows.posted} posted.",
        )
      } finally {
        finished(context)
      }
    }
    // `awake` says so when the look never reached the lane; the lane still
    // has to be given back, or every ring after this one folds into a look
    // nobody will ever run.
    if (!queued) finished(context)
  }

  /**
   * The look is over, whatever it found, and it is said here because this
   * is the one place a failure cannot skip (`look`'s `finally`) — a lane
   * left shut with rings folded behind it would be silent forever.
   *
   * The count is read and cleared under the gate: a ring landing in this
   * moment either folds into the look about to begin or claims the lane
   * for itself, and never neither.
   */
  private fun finished(context: Context) {
    val rings: Int
    synchronized(gate) {
      rings = folded
      folded = 0
      if (rings == 0) inFlight = false
    }
    if (rings == 0) return
    // A coalesced burst has no other reader than the phone log: without
    // this line, seven rings and one look read exactly like one ring.
    Log.i(TAG, "Doorbell: $rings ring(s) folded into one look.")
    look(context)
  }

  /**
   * The lane a ring's work runs on, made again when Android has already
   * destroyed the service this instance belonged to.
   *
   * Recreating is cheap and the alternative is a ring that vanishes, so
   * the stale-service case is named in the log rather than guessed at.
   */
  private fun lane(): ExecutorService {
    val running = work
    if (!running.isShutdown) return running
    return synchronized(this) {
      if (work.isShutdown) {
        Log.i(TAG, "Doorbell: the service had gone; a fresh lane took the ring.")
        work = Executors.newSingleThreadExecutor()
      }
      work
    }
  }

  /**
   * Off the main thread, with the CPU held for as long as it takes.
   * False when the work could not even be queued (`lane`), which only a
   * caller holding state of its own has any use for (`look`).
   */
  private fun awake(what: String, block: () -> Unit): Boolean {
    val power = getSystemService(Context.POWER_SERVICE) as? PowerManager
    val lock = power?.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "talebox:$what")
    lock?.acquire(HELD_MS)
    try {
      lane().execute {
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
      return true
    } catch (err: Throwable) {
      // A ring that cannot even be queued still has to say so — this is
      // the one line such a ring leaves behind, and without it the next
      // silence has no witness at all.
      if (lock != null && lock.isHeld) lock.release()
      Log.i(TAG, "Doorbell: the ring could not be queued: $err")
      return false
    }
  }

  companion object {
    /**
     * The look lane's state, process-wide rather than per instance.
     *
     * Android destroys this `PushService` between rings, and the connector
     * may hand the next ring to a stale instance — worse, a look begun by
     * an instance that is already gone can still be reading when that ring
     * arrives. So what is in flight cannot be remembered by the instance
     * that started it, and this is the only place it is remembered.
     *
     * Both are read and written only under [gate].
     */
    private val gate = Any()
    private var inFlight = false
    private var folded = 0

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
