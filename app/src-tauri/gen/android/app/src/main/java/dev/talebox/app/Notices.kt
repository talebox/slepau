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
   * Says everything one pass composed. Anything that isn't a list of
   * notices is nothing at all — a wake that came back confused is our
   * plumbing, not news.
   */
  fun sayAll(context: Context, said: String) {
    val rows = try {
      JSONArray(said)
    } catch (err: Throwable) {
      return
    }
    if (rows.length() == 0) return
    channel(context)
    for (i in 0 until rows.length()) {
      say(context, rows.optJSONObject(i) ?: continue)
    }
  }

  private fun say(context: Context, row: JSONObject) {
    val title = row.optString("title")
    if (title.isEmpty()) return
    val body = if (row.isNull("body")) null else row.optString("body")
    // One stable id per kind, so a second bubble **replaces** the first
    // instead of stacking behind it — the same rule `notify::Kind::id`
    // keeps on the desktop, and half of the whole budget.
    val id = row.optString("id", CHANNEL).hashCode()
    val bubble = NotificationCompat.Builder(context, CHANNEL)
      .setSmallIcon(R.drawable.ic_notice)
      .setContentTitle(title)
      .setAutoCancel(true)
      .setCategory(NotificationCompat.CATEGORY_SOCIAL)
      .setContentIntent(tap(context, row.optString("path"), id))
    if (!body.isNullOrEmpty()) bubble.setContentText(body)
    try {
      NotificationManagerCompat.from(context).notify(id, bubble.build())
    } catch (err: SecurityException) {
      // Notifications turned off, or never allowed. That is an answer, not
      // an error, and nothing is said about it.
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
