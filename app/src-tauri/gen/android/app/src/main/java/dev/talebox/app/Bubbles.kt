package dev.talebox.app

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.os.PowerManager
import android.util.Log
import androidx.core.app.NotificationManagerCompat
import androidx.core.app.RemoteInput
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors

/**
 * The bubble's own door — what a `Mark as read` or a `Reply` action rings.
 *
 * An action on a notification is a `PendingIntent`, and a `PendingIntent` is
 * handed to SystemUI: by the time the member taps it the app process may be
 * dead and gone, exactly as it may be when a distributor rings
 * (`Doorbell`). So this receiver does two things and decides nothing: it reads
 * the intent's action, and it carries the member's act across the door to the
 * core (`Wake.seen`, `Wake.reply`), which derives the room from the bubble's
 * own id and owns the session, the token and the wire. **No room id and no
 * sentence is composed here**, because a second vocabulary would drift the
 * first week.
 *
 * **A read** also takes this device's bubble down here, at once, under the same
 * hashed id `Notices.say` posted it with — the shade is this device's own, and
 * the next look would take it down anyway. **A reply takes its bubble down
 * too**, once the write has returned: the bubble belongs to the shade until
 * the app cancels it, and the write is finished with it either way.
 * Replying is reading (the owner's rule: *when looked at all the bubbles from
 * all devices should go away*), so a reply the core took also ends the room's
 * spell, and the group's header comes down with it when it was the last one
 * (`wake::answer`'s `clear`).
 *
 * Empty extras are nothing to do — a broadcast with no bubble is not a crash —
 * and a blank reply is nothing at all: the member may simply have swiped the
 * input away.
 */
class Bubbles : BroadcastReceiver() {
  override fun onReceive(context: Context, intent: Intent) {
    when (intent.action) {
      ACTION_REPLY -> reply(context, intent)
      else -> read(context, intent)
    }
  }

  /** A room's bubble was tapped on `Mark as read` ([`Notices.read`]). */
  private fun read(context: Context, intent: Intent) {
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
          // The door's answer (`wake::answer`): `why` is empty when the read
          // landed and the reason otherwise, and `clear` names what else must
          // come down — the group's header, when this room was the last one
          // announced (replying and reading are the same act there). A read
          // that went nowhere is not an error for the member: the next look is
          // the truth.
          val a = Notices.answer(Wake.seen(app.dataDir.absolutePath, bubble, node))
          if (a.why.isEmpty()) Log.i(TAG, "Bubble: the room is read.")
          else Log.d(TAG, "Bubble: the read went nowhere: ${a.why}")
          for (id in a.clear) {
            NotificationManagerCompat.from(app).cancel(id.hashCode())
          }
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

  /** A member typed into the shade and tapped send ([`Notices.reply`]). */
  private fun reply(context: Context, intent: Intent) {
    // The typed words, off the `RemoteInput` the shade filled. Blank is
    // nothing at all — an empty reply is not an error, and the member may
    // simply have swiped the input away.
    val text = RemoteInput.getResultsFromIntent(intent)
      ?.getCharSequence(KEY_REPLY)
      ?.toString()
      ?.trim()
    val bubble = intent.getStringExtra(Notices.EXTRA_BUBBLE)
    // The node the bubble drew: a reply is a read too, so the core marks the
    // room read to it after the message lands (`wake::reply`). A reply intent
    // from an older build carries none, and the member's words still go.
    val node = intent.getStringExtra(Notices.EXTRA_NODE) ?: ""
    if (text.isNullOrEmpty() || bubble.isNullOrEmpty()) return
    val app = context.applicationContext
    Log.i(TAG, "Bubble: reply; sending.")
    // The same second belt as a read: the POST is not a few milliseconds, and
    // the phone may be asleep.
    val pending = goAsync()
    val power = app.getSystemService(Context.POWER_SERVICE) as? PowerManager
    val lock = power?.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "talebox:reply")
    lock?.acquire(HELD_MS)
    try {
      work.execute {
        try {
          // **The write is finished with the bubble.** The shade shows it
          // until the app cancels it, so cancel it here, success or hard
          // failure alike, rather than leave it standing. `why` is empty when
          // the reply landed **or is queued** (a durable queue is not a
          // failure), and the reason otherwise.
          val a =
            Notices.answer(Wake.reply(app.dataDir.absolutePath, bubble, node, text))
          NotificationManagerCompat.from(app).cancel(bubble.hashCode())
          // **The clear is honoured whether or not the door gave a reason.**
          // `wake::reply` answers a reason *and* a clear list together on some
          // paths (its no-family refusal names the group's header), so
          // cancelling only inside the success arm leaves a header standing
          // over a room that has already come down. `clear` names the ids to
          // take down either way.
          for (id in a.clear) {
            NotificationManagerCompat.from(app).cancel(id.hashCode())
          }
          if (a.why.isEmpty()) {
            Log.i(TAG, "Bubble: the reply is on its way.")
          } else {
            // **The words the member typed must not vanish silently** — so the
            // reason Rust answered becomes a bubble of this device's own.
            Log.i(TAG, "Bubble: the reply went nowhere: ${a.why}")
            Notices.failed(app, a.why)
          }
        } catch (err: Throwable) {
          NotificationManagerCompat.from(app).cancel(bubble.hashCode())
          Log.i(TAG, "Bubble: the reply could not be queued: $err")
          Notices.failed(app, err.message ?: "the reply could not be queued")
        } finally {
          if (lock != null && lock.isHeld) lock.release()
          pending.finish()
        }
      }
    } catch (err: Throwable) {
      NotificationManagerCompat.from(app).cancel(bubble.hashCode())
      if (lock != null && lock.isHeld) lock.release()
      pending.finish()
      Log.i(TAG, "Bubble: the reply could not be queued: $err")
      Notices.failed(app, err.message ?: "the reply could not be queued")
    }
  }

  companion object {
    private const val TAG = "Talebox"

    /**
     * What a `Reply` action's intent carries ([`Notices.reply`]): the one
     * action this receiver dispatches on. A read carries no action, so the
     * `else` arm keeps it — a stale shade entry from an older build still
     * marks the room read.
     */
    const val ACTION_REPLY = "dev.talebox.app.reply"

    /**
     * The `RemoteInput`'s key: what the shade files the typed text under. The
     * poster builds the input with this and reads the results with it — one
     * spelling, so a rename cannot silently blank a reply.
     */
    const val KEY_REPLY = "dev.talebox.app.reply.text"

    /** The lane a write runs on, for this process's lifetime. */
    private val work: ExecutorService = Executors.newSingleThreadExecutor()

    /**
     * A ceiling, not a plan: `wake::mark_seen`/`wake::reply` give up on the
     * node well before this, and the lock is released the moment they are done
     * either way.
     */
    private const val HELD_MS = 30_000L
  }
}
