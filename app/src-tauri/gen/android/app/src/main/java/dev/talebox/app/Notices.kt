package dev.talebox.app

import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.os.Build
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import org.json.JSONArray
import org.json.JSONObject

/**
 * The bubble, and the one channel it stands in.
 *
 * Every word was written on the other side of the door (`notify::compose`)
 * — this hands it to the OS and nothing more. There is one vocabulary for
 * a notice and it lives in one place; a second one written here would
 * drift the first week.
 */
object Notices {
  /** Where a tap tells the shell to go: one of its own paths. */
  const val EXTRA_PATH = "dev.talebox.app.path"

  private const val CHANNEL = "talebox"

  /**
   * One channel, so a person turning Talebox down has one switch to find
   * rather than five.
   */
  fun channel(context: Context) {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return
    val manager = context.getSystemService(NotificationManager::class.java) ?: return
    val channel = NotificationChannel(
      CHANNEL,
      context.getString(R.string.notice_channel),
      NotificationManager.IMPORTANCE_DEFAULT,
    )
    channel.description = context.getString(R.string.notice_channel_about)
    manager.createNotificationChannel(channel)
  }

  /**
   * What one pass was worth saying: how many notices the core composed,
   * and how many bubbles actually went up.
   *
   * Two numbers, because the two silences are not the same: a wake that
   * found nothing has `0 to say`, while a member who turned Talebox off
   * in Settings has `3 to say, 0 posted`. A reader who could not tell
   * them apart would go looking in the wrong place.
   */
  data class Said(val notices: Int, val posted: Int)

  /**
   * Says everything one pass composed, and answers how it went. Anything
   * that isn't a list of notices is nothing at all — a wake that came back
   * confused is our plumbing, not news.
   */
  fun sayAll(context: Context, said: String): Said {
    val rows = try {
      JSONArray(said)
    } catch (err: Throwable) {
      return Said(0, 0)
    }
    if (rows.length() == 0) return Said(0, 0)
    channel(context)
    var posted = 0
    for (i in 0 until rows.length()) {
      if (say(context, rows.optJSONObject(i) ?: continue)) posted += 1
    }
    return Said(rows.length(), posted)
  }

  private fun say(context: Context, row: JSONObject): Boolean {
    // One stable id per bubble, and it comes from the core: one per kind
    // (`notify::Kind::id`), and **one per room for the chat row**
    // (`notify::chat_id`) so a second room's bubble never replaces the first
    // and each can be taken down alone. Hashing it to the int Android wants is
    // the only thing left for the platform to decide.
    val id = row.optString("id", CHANNEL).hashCode()
    // **A bubble coming down** (`notify::Notice::clearing`): the room is read,
    // everywhere, so the id is the whole message — no title, nothing to click.
    // A cancellation is not a bubble, but it is the delivery this row asked
    // for, so it counts.
    if (row.optBoolean("clear", false)) {
      NotificationManagerCompat.from(context).cancel(id)
      return true
    }
    val title = row.optString("title")
    if (title.isEmpty()) return false
    val body = if (row.isNull("body")) null else row.optString("body")
    val bubble = NotificationCompat.Builder(context, CHANNEL)
      .setSmallIcon(R.drawable.ic_notice)
      .setContentTitle(title)
      .setAutoCancel(true)
      .setCategory(NotificationCompat.CATEGORY_SOCIAL)
      .setContentIntent(tap(context, row.optString("path"), id))
    // **Buzz once per unread spell** (`notify::Item::alert`): only the spell's
    // first bubble makes a sound. A later message in the same spell — and a
    // re-post after the member swiped it away, which the shade must still
    // show — is delivered **silently**; `setOnlyAlertOnce` is the belt under
    // that, so even an update the member never touched does not sound twice.
    val alert = row.optBoolean("alert", true)
    bubble.setOnlyAlertOnce(!alert)
    if (!alert) bubble.setSilent(true)
    if (!body.isNullOrEmpty()) bubble.setContentText(body)
    return try {
      NotificationManagerCompat.from(context).notify(id, bubble.build())
      true
    } catch (err: SecurityException) {
      // Notifications turned off, or never allowed. That is an answer for
      // the member, not an error — and the count still reports it, so the
      // doorbell can tell this silence from a wake that found nothing.
      false
    }
  }

  /**
   * The whole bubble is the button: tapping it opens the thing it is
   * about. `MainActivity` hands the path to the core, which emits
   * `talebox://open`; `bridge.js` turns that into a click on an `<a href>`
   * so the shell's delegator swaps the island as well as the URL.
   */
  private fun tap(context: Context, path: String, id: Int): PendingIntent {
    val intent = Intent(context, MainActivity::class.java)
      .setAction(Intent.ACTION_VIEW)
      .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP)
      .putExtra(EXTRA_PATH, path)
    return PendingIntent.getActivity(
      context,
      id,
      intent,
      PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
    )
  }
}
