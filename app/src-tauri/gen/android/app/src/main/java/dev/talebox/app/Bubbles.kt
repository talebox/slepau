package dev.talebox.app

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.os.PowerManager
import android.util.Log
import androidx.core.app.NotificationManagerCompat
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors

/**
 * The bubble's own door — what a `Mark as read` action rings.
 *
 * An action on a notification is a `PendingIntent`, and a `PendingIntent` is
 * handed to SystemUI: by the time the member taps it the app process may be
 * dead and gone, exactly as it may be when a distributor rings
 * (`Doorbell`). So this receiver does two things and decides nothing:
 *
 *   - **the tap is the member's act and the shade is this device's own**, so
 *     the bubble comes down here, at once, under the same hashed id
 *     `Notices.say` posted it with — the read itself is not this device's to
 *     guess at, and the next look would take it down anyway;
 *   - the room is marked read by the core (`Wake.seen` → `wake::mark_seen`),
 *     which derives the room from the bubble's own id and owns the session,
 *     the token and the wire. **No room id and no sentence is composed here**,
 *     because a second vocabulary would drift the first week.
 *
 * Empty extras are nothing to do — a broadcast with no bubble is not a crash.
 */
class Bubbles : BroadcastReceiver() {
  override fun onReceive(context: Context, intent: Intent) {
    // Read once, and treat absent as empty: a bubble whose extras went missing
    // is a tap with nothing behind it, and a crash would be an app that dies
    // when a member tries to read a room.
    val bubble = intent.getStringExtra(Notices.EXTRA_BUBBLE)
    val node = intent.getStringExtra(Notices.EXTRA_NODE)
    if (bubble.isNullOrEmpty() || node.isNullOrEmpty()) return
    val app = context.applicationContext
    // The same hash the bubble was posted under (`Notices.say`), so this
    // cancels *this device's* bubble and nothing else's.
    NotificationManagerCompat.from(app).cancel(bubble.hashCode())
    Log.i(TAG, "Bubble: read; marking the room.")
    // **`goAsync` is what keeps the process alive past `onReceive`**: a
    // broadcast is a few milliseconds and the POST is not, and Android is free
    // to reap a receiver's process the moment it returns. The wake lock is the
    // same second belt `Doorbell` wears, because the phone may be asleep.
    val pending = goAsync()
    val power = app.getSystemService(Context.POWER_SERVICE) as? PowerManager
    val lock = power?.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "talebox:read")
    lock?.acquire(HELD_MS)
    try {
      // A fresh lane per process: a receiver is built for the broadcast, so
      // there is no stale-service case to hand a second one to.
      work.execute {
        try {
          // `""` is the core's own yes — the read landed — and anything else is
          // the reason it didn't. A read that went nowhere is not an error for
          // the member: the next look is the truth.
          val why = Wake.seen(app.dataDir.absolutePath, bubble, node)
          if (why.isEmpty()) Log.i(TAG, "Bubble: the room is read.")
          else Log.d(TAG, "Bubble: the read went nowhere: $why")
        } catch (err: Throwable) {
          Log.d(TAG, "The bubble went nowhere: $err")
        } finally {
          if (lock != null && lock.isHeld) lock.release()
          pending.finish()
        }
      }
    } catch (err: Throwable) {
      // A tap that cannot even be queued still has to say so: this is the one
      // line it leaves behind, and without it the next silence has no witness.
      if (lock != null && lock.isHeld) lock.release()
      pending.finish()
      Log.i(TAG, "Bubble: the tap could not be queued: $err")
    }
  }

  companion object {
    private const val TAG = "Talebox"

    /** The lane the read runs on, for this process's lifetime. */
    private val work: ExecutorService = Executors.newSingleThreadExecutor()

    /**
     * A ceiling, not a plan: `wake::mark_seen` gives up on the node well
     * before this, and the lock is released the moment it is done either way.
     */
    private const val HELD_MS = 30_000L
  }
}
