package dev.talebox.app

import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.res.Configuration
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.DashPathEffect
import android.graphics.Matrix
import android.graphics.Paint
import android.graphics.Path
import android.graphics.PorterDuff
import android.graphics.PorterDuffXfermode
import android.net.Uri
import android.os.Build
import android.util.Log
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.app.Person
import androidx.core.app.RemoteInput
import androidx.core.content.FileProvider
import androidx.core.graphics.PathParser
import androidx.core.graphics.drawable.IconCompat
import org.json.JSONArray
import org.json.JSONObject
import java.io.File

/**
 * The bubble, and the one channel it stands in.
 *
 * Every word was written on the other side of the door (`notify::compose`)
 * — this hands it to the OS and nothing more. There is one vocabulary for
 * a notice and it lives in one place; a second one written here would
 * drift the first week.
 *
 * The record grew a few fields this round (`notify::Notice::record`), and
 * this reads them: `group` is the kind a bubble compresses with, `room` and
 * `tail` are the conversation a chat bubble expands into, `summary` is the
 * group's own header, `image` is a picture the wake already fetched to disk,
 * `face` is a sender's picture for a `Person` to wear and `mark` is what that
 * sender's face is where there is no photo (`notify::marks`) — a disc the web
 * draws, or the box's own lyre, which is a drawing and not a plate — one
 * route, three answers (`face`), the photo first. **`me`, `me_face` and
 * `me_mark` are the member's own** (`notify::Notice::me`): the
 * `MessagingStyle`'s user person is the phone's owner, never the newest
 * speaker. `node` is the newest line a room's bubble drew — the one field that
 * gates both of its actions, `Reply` and `Mark as read` (`Bubbles`). Not one of
 * those is a sentence — the sentences still arrive made.
 */
object Notices {
  /** The log tag this side of the door writes under (`crate::init_logging`). */
  private const val TAG = "Talebox"

  /** Where a tap tells the shell to go: one of its own paths. */
  const val EXTRA_PATH = "dev.talebox.app.path"

  /**
   * What a `Mark as read` action carries back: the record's own `id` and the
   * newest node it drew ([`notify::Notice::node`]). **The id is opaque and the
   * room is derived from it in the core** (`notify::chat_room_of_bubble`), so
   * no room is ever composed or parsed here.
   */
  const val EXTRA_BUBBLE = "dev.talebox.app.bubble"
  const val EXTRA_NODE = "dev.talebox.app.node"

  private const val CHANNEL = "talebox"

  /**
   * The follow-up bubble a *reply* that could not even be queued earns: one
   * stable id, so a second failure replaces the first rather than stacking.
   * Named for the act, never a room — this device is talking about itself.
   */
  private val REPLY_FAILED = "talebox-reply".hashCode()

  /**
   * One channel, so a person turning Talebox down has one switch to find
   * rather than five.
   *
   * A **per-kind channel** would fall out of the grouping for free only if
   * the names came free too; they do not (`docs/notifications.md`, "The
   * phone"). The owner deferred channels unless they were on our path and
   * easy, so this stays one switch and the groups do the compressing.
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
   * **What a bubble action's door answered** (`wake::answer`): `why` is `""`
   * when the act landed, or the reason it didn't, and `clear` is the record ids
   * this device must cancel as a consequence of it (the chat group's header,
   * when the room was the last one announced).
   */
  data class Answer(val why: String, val clear: List<String>)

  /**
   * Reads a door's answer (`Wake.seen`, `Wake.reply`). The two field names are
   * the record's own — this parses its own door, it does not compose a
   * sentence. A null, blank or garbled answer is a failure with a reason of its
   * own: never a crash, and never a silent success a spinning shade would
   * trust.
   */
  fun answer(raw: String?): Answer {
    if (raw.isNullOrBlank()) return Answer("the door said nothing", emptyList())
    return try {
      val row = JSONObject(raw)
      val clear = row.optJSONArray("clear")
      Answer(
        row.optString("why"),
        if (clear == null) {
          emptyList()
        } else {
          (0 until clear.length()).map { clear.optString(it) }.filter { it.isNotEmpty() }
        },
      )
    } catch (err: Throwable) {
      Answer("the door's answer made no sense", emptyList())
    }
  }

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
      val row = rows.optJSONObject(i) ?: continue
      // **One row the platform refuses must not silence the rest.** A bubble
      // the shade cannot build (androidx answering "User's name must not be
      // empty" for a nameless `Person`, 2026-10-09) used to take the whole
      // pass with it: the doorbell logged one failure and *every* bubble in
      // that wake died unseen. The row's own id says which one, and the pass
      // carries on — the core's rule ("a failure is never silent"), said on
      // this side of the door.
      val went = try {
        say(context, row)
      } catch (err: Throwable) {
        Log.i(TAG, "A notice went nowhere: ${row.optString("id")}: $err")
        false
      }
      if (went) posted += 1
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
    // **One group per kind** (`notify::Kind::group`): every room shares
    // `talebox:chats`, and every other kind has its own key — so a burst of
    // chats compresses together and an update bubble can never be swallowed
    // by it. Compressed and expanded are both the platform's now.
    val group = word(row, "group")
    if (group.isNotEmpty()) bubble.setGroup(group)
    // **The group's header** (`notify::chat_summary`): a header, not a bubble
    // — its own `alert` is already false, so it never buzzes twice for one
    // spell. Android wants it posted and cancelled along with its children.
    if (row.optBoolean("summary", false)) bubble.setGroupSummary(true)
    // **The room's tail**, when the wake fetched one: a `MessagingStyle` that
    // expands into the last few messages. Without it the bubble is the one
    // sentence every other row is.
    val tail = row.optJSONArray("tail")
    if (tail != null && tail.length() > 0) {
      bubble.setStyle(conversation(context, row, tail))
      // **The bubble's own face is its newest speaker's** (`notify::Notice::face`
      // and `::mark`): the shade's large icon. It cannot be the style's user
      // person any more — that is the member holding the phone
      // (`conversation`), which is exactly the bug this round fixes — and it is
      // the lyre where the newest line is the box's own.
      bubble.setLargeIcon(face(context, row).toIcon(context))
    } else if (!body.isNullOrEmpty()) {
      bubble.setContentText(body)
    }
    // **Buzz once per unread spell** (`notify::Item::alert`): only the spell's
    // first bubble makes a sound. A later message in the same spell — and a
    // re-post after the member swiped it away, which the shade must still
    // show — is delivered **silently**; `setOnlyAlertOnce` is the belt under
    // that, so even an update the member never touched does not sound twice.
    val alert = row.optBoolean("alert", true)
    bubble.setOnlyAlertOnce(!alert)
    if (!alert) bubble.setSilent(true)
    // **A room's own bubble offers to answer it and to read it.** `node` is
    // the newest line the bubble drew and is present on a room's bubble alone —
    // never the group's header, never a clear — so both actions appear exactly
    // where there is something to answer. **Reply first**: the first action is
    // the one the shade shows, and answering is what a bubble is for. The
    // labels are resources, and the id and the node ride the intents: the core
    // derives the room and owns both writes (`wake::reply`, `wake::mark_seen`).
    val node = word(row, "node")
    if (node.isNotEmpty()) {
      val bubbleId = row.optString("id", CHANNEL)
      bubble.addAction(reply(context, bubbleId, node, id))
      bubble.addAction(
        NotificationCompat.Action(
          R.drawable.ic_read,
          context.getString(R.string.notice_read),
          read(context, bubbleId, node, id),
        ),
      )
    }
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
   * **The room as a conversation** (`notify::Bubble`): the last few messages,
   * each under its speaker's own name and the room's own name as the
   * conversation title. Every word was written on the other side of the door;
   * this only places it in the style.
   *
   * **The user person is the member holding the phone** (`notify::Notice::me`),
   * and never the newest speaker. Android's `MessagingStyle` reads its user
   * person as the phone's own owner: every message that carries no person, and
   * the reply the shade lets a member type, is drawn as *that* person's — so
   * naming the sender there put the member's own words under somebody else's
   * name and face. The name is the one `/auth/user` gave this device
   * (`notify::member`), the app's own name only when the box never said who
   * (androidx refuses an empty one); the face is the member's own — their
   * picture where the record carries one, else the disc their own name
   * derives (`me_face`/`me_mark`).
   *
   * The **sender** is each message's own `Person` — its name and its face in
   * the route's own order (`face`): the sender's own picture where the record
   * points at one, else the mark the core derived for a name with no photo
   * (`disc`, or her lyre for the box's own words), else our bundled neutral
   * default. **Every sender `Person` here wears a face**
   * (`notify::Bubble::face`): an iconless `Person` is the letter chip Android
   * invents, and none is left. The **notification's own face** — the bubble's
   * one face on the collapsed shade — is the newest speaker's, drawn as the
   * large icon in `say` (`notify::Notice::face`/`::mark`), because the style's
   * own person is the member's now.
   */
  private fun conversation(
    context: Context,
    row: JSONObject,
    tail: JSONArray,
  ): NotificationCompat.Style {
    val style = NotificationCompat.MessagingStyle(member(context, row))
    val room = word(row, "room")
    if (room.isNotEmpty()) style.setConversationTitle(room)
    for (i in 0 until tail.length()) {
      val line = tail.optJSONObject(i) ?: continue
      val text = line.optString("text")
      if (text.isEmpty()) continue
      // **Each line keeps its own sender and its own face** (`notify::Bubble`):
      // a line with no `who` is the `null` person androidx accepts inside a
      // message, and never an invented sender.
      val who = word(line, "who")
      val person = if (who.isEmpty()) null else Person.Builder().setName(who)
        .setIcon(face(context, line)).build()
      // The view stamps a message in unix seconds; the shade wants millis.
      val at = line.optLong("at", 0L)
      val message = NotificationCompat.MessagingStyle.Message(
        text,
        if (at > 0) at * 1000L else System.currentTimeMillis(),
        person,
      )
      // **The message's own picture** — a photo, or a video's own still: a
      // poster the wake fetched to disk (`notify::Media::poster_key`,
      // `notify::blob`), shown on the message itself. This is the platform's
      // inline-image road (`Notification.MessagingStyle.Message.setData`,
      // API 24 through androidx's compat), and **it rides the member's
      // lock-screen privacy setting**, not ours: the owner is fine with
      // pictures there, and a member who has turned lock-screen content off
      // sees none. No `BigPictureStyle` fallback is wanted: it would replace a
      // room's whole conversation with its newest picture, and where a shade
      // declines the image the words the wake composed ("sent you a photo")
      // still stand.
      val image = word(line, "image")
      if (image.isNotEmpty()) message.setData("image/*", picture(context, image))
      style.addMessage(message)
    }
    return style
  }

  /**
   * **The member's own `Person`** (`notify::Notice::me`): the phone's owner,
   * who a `MessagingStyle` shows a shade-typed reply as. The name is the
   * record's own — the one `/auth/user` handed this device — and the app's own
   * name only when the box never said who (`androidx` refuses an empty one,
   * and a nameless user person would cost the whole bubble). The face is their
   * own, in the same order every other person's is (`face`): their picture
   * where the record carries one, else the disc their own name derives, else
   * none — a member the box never named is one this device cannot draw a face
   * for, and their name alone is the honest answer.
   */
  private fun member(context: Context, row: JSONObject): Person {
    val name = word(row, "me")
    val builder = Person.Builder()
      .setName(if (name.isEmpty()) context.getString(R.string.app_name) else name)
    val face = word(row, "me_face")
    val mark = row.optJSONObject("me_mark")
    if (face.isNotEmpty()) {
      builder.setIcon(IconCompat.createWithContentUri(picture(context, face)))
    } else if (mark != null) {
      builder.setIcon(mark_icon(context, mark))
    }
    return builder.build()
  }

  /**
   * **A picture off the local disk**: the path `notify::picture` left behind,
   * turned into the content URI the shade can read by the FileProvider the
   * manifest already declares (`file_paths.xml` grants the data dir).
   */
  private fun picture(context: Context, path: String): Uri {
    return FileProvider.getUriForFile(
      context,
      "${context.packageName}.fileprovider",
      File(path),
    )
  }

  /**
   * **A person's face** (`notify::Bubble::face`, `notify::Notice::face`), in
   * the order the web's `UserImg.svelte` branches in:
   *
   *  1. their own picture, where the record points at one on this disk — the
   *     same content URI a message image rides (`picture`);
   *  2. else **the mark** the core's own rule gave their name
   *     (`notify::Bubble::mark`, `notify::marks::worn`): a person's disc, cut
   *     out of the name's own hue (`disc`, the web's own drawing), or **the
   *     box's lyre** (`lyre`, a drawing and never a plate — the record's `mark`
   *     says which with its `kind`);
   *  3. else our bundled neutral default (`res/drawable/ic_face.xml`).
   *
   * A photo still wins, so a person who has one wears it in the shade exactly
   * as they do in the app. **Every sender `Person` this app builds wears one**
   * of the three: an iconless `Person` is the letter chip Android invents.
   */
  private fun face(context: Context, row: JSONObject): IconCompat {
    val path = word(row, "face")
    if (path.isNotEmpty()) return IconCompat.createWithContentUri(picture(context, path))
    val mark = row.optJSONObject("mark")
    if (mark != null) return mark_icon(context, mark)
    return IconCompat.createWithResource(context, R.drawable.ic_face)
  }

  /**
   * **One `mark` object, drawn** (`notify::marks::Mark`): the box's own lyre
   * where the core's rule called the speaker the box, else a person's disc —
   * and the bundled default where a disc's tint or glyph id is one this build
   * does not know, so an older or a newer core is a fallback and never a throw.
   */
  private fun mark_icon(context: Context, mark: JSONObject): IconCompat {
    if (word(mark, "kind") == "lyre") return IconCompat.createWithBitmap(lyre(context))
    val drawn = disc(mark.optInt("mark", -1), word(mark, "tint"))
    if (drawn != null) return IconCompat.createWithBitmap(drawn)
    return IconCompat.createWithResource(context, R.drawable.ic_face)
  }

  /**
   * **Her lyre, stroked** (`web/apps/tavla/LyraMark.svelte`): the box's own
   * mark, and the one face on this path that is **ink, not a plate** — the
   * owner's ruling (2026-09-28: *can we make lyra's icon not be filled with a
   * color*) took her disc away. The six paths below are the web's own `d`
   * strings, verbatim, in its own 24-box; `scripts/gates/marks_draw.py` reads
   * them against the file so the two drawings cannot drift apart in silence.
   *
   * **A bitmap, like `disc`, and for the same reason**: `IconCompat` cannot
   * tint — and here it is not a name's hue but the shade's *own ink* the stroke
   * needs, decided at draw time (`ink`). A bundled vector drawable would bake
   * one colour into the APK and draw it on a surface of the other shade.
   *
   * **The ink is the shade's own foreground** (`currentColor`, the colour the
   * web strokes her with): the system's night mode says which it is — white on
   * the dark shade, black on the light one — the same reading `MainActivity`
   * makes for the webview's ground. Reading it beats both a baked white (gone
   * on the light shade) and the bundled default's mid neutral (chosen for a
   * *filled* avatar, too faint for a 1.7 stroke).
   */
  private fun lyre(context: Context): Bitmap {
    // 96 px is the web's own `viewBox="0 0 24 24"` at 4× — the same avatar size
    // `disc` draws at, so the two sit together in the shade.
    val size = 96
    val scale = size / 24f
    val bitmap = Bitmap.createBitmap(size, size, Bitmap.Config.ARGB_8888)
    val canvas = Canvas(bitmap)
    val paint = Paint(Paint.ANTI_ALIAS_FLAG)
    paint.style = Paint.Style.STROKE
    paint.strokeWidth = 1.7f * scale
    paint.strokeCap = Paint.Cap.ROUND
    paint.strokeJoin = Paint.Join.ROUND
    paint.color = ink(context)
    for (line in LYRE) {
      // A path is not a number, so one matrix carries the box's units to this
      // canvas — the web's own path data, scaled once.
      val path = PathParser.createPathFromPathData(line)
      path.transform(Matrix().apply { setScale(scale, scale) })
      canvas.drawPath(path, paint)
    }
    return bitmap
  }

  /**
   * `LyraMark.svelte`'s own paths, verbatim — six of them (the file's comment
   * calls the shape the lyre; the lane counts what it draws, not what it says).
   */
  private val LYRE = arrayOf(
    "M8.6 17.4C6.4 15.8 5.2 13.4 5.2 10.8 5.2 8.6 6 6.6 7.4 5.2",
    "M15.4 17.4c2.2-1.6 3.4-4 3.4-6.6 0-2.2-.8-4.2-2.2-5.6",
    "M6.6 6.6h10.8",
    "M9.2 6.6l.9 10.6",
    "M14.8 6.6l-.9 10.6",
    "M8.6 17.4c.7 1.6 2 2.6 3.4 2.6s2.7-1 3.4-2.6",
  )

  /**
   * **The shade's own ink**, where the web draws `currentColor`: the system's
   * night mode decides, exactly as it does for the webview's ground
   * (`MainActivity.onWebViewCreate`). A notification's surface is the system's
   * — dark shade, white ink; light shade, black — so the one reading a bitmap
   * can honestly make is the one the configuration already carries.
   */
  private fun ink(context: Context): Int {
    val night = context.resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK
    return if (night == Configuration.UI_MODE_NIGHT_YES) Color.WHITE else Color.BLACK
  }

  /**
   * **The mark, drawn** (`web/common/comps/UserImg.svelte`; which glyph and
   * which hue are `mark_of`/`hue_of` in `web/common/utils/identity.js`): one of
   * four glyphs — atoms, an orbit, a gear, a wave — cut out of a disc filled
   * with the tint the browser resolved for the name. There is no SVG engine on
   * this path and none is needed: a glyph is a handful of numbers, and they are
   * the web's own. The four arms below carry a `// mark N` comment each because
   * `scripts/gates/marks_draw.py` reads those four anchors against the four
   * `{#if mark === N}` arms there — the two drawings may not drift apart.
   *
   * **Why a bitmap.** `IconCompat.createWithResource` cannot tint: a drawable
   * is the APK's colour, and this colour is a fact about one *name* — a hundred
   * people are a hundred hues — so the disc is drawn here instead.
   *
   * **Cut out, not drawn on.** In the web the motif's paint is `--background`,
   * which reads as a hole through the disc into the page's ground; here the
   * glyph is drawn with the same paint switched to `PorterDuff.Mode.CLEAR`, so
   * the shade's own ground shows through it — the machine's engraving's move.
   *
   * **A bad cache is a fallback, never a throw.** A `tint` that
   * `Color.parseColor` refuses, or a glyph id outside 0–3 (a row from an older
   * or a newer core), answers `null` and `face` wears the bundled disc instead.
   * This runs on the way to a notification, where an exception costs the whole
   * bubble.
   */
  private fun disc(mark: Int, tint: String): Bitmap? {
    if (mark !in 0..3) return null
    val colour = runCatching { Color.parseColor(tint) }.getOrNull() ?: return null
    // 96 px is the web's own `viewBox="0 0 48 48"` at 2×, and every number
    // below is that box's: one `scale` is the whole conversion.
    val size = 96
    val scale = size / 48f
    val bitmap = Bitmap.createBitmap(size, size, Bitmap.Config.ARGB_8888)
    val canvas = Canvas(bitmap)
    val paint = Paint(Paint.ANTI_ALIAS_FLAG)
    // The disc is the whole box: centre (24,24), r 24.
    paint.color = colour
    paint.style = Paint.Style.FILL
    canvas.drawCircle(24f * scale, 24f * scale, 24f * scale, paint)
    paint.xfermode = PorterDuffXfermode(PorterDuff.Mode.CLEAR)
    when (mark) {
      0 -> {
        // mark 0 — **atoms**: three dots, filled; the paint is already filled.
        canvas.drawCircle(18.5f * scale, 21f * scale, 6.5f * scale, paint)
        canvas.drawCircle(31f * scale, 16.5f * scale, 3.5f * scale, paint)
        canvas.drawCircle(27.5f * scale, 31.5f * scale, 4.5f * scale, paint)
      }
      1 -> {
        // mark 1 — **orbit**: a stroked ring, and one filled moon riding it.
        paint.style = Paint.Style.STROKE
        paint.strokeWidth = 2.5f * scale
        canvas.drawCircle(24f * scale, 24f * scale, 10f * scale, paint)
        paint.style = Paint.Style.FILL
        canvas.drawCircle(29.7f * scale, 15.8f * scale, 3.5f * scale, paint)
      }
      2 -> {
        // mark 2 — **gear**: a serrated ring around a hub. The web's
        // `stroke-dasharray="3.73"` is one value, so the dash and the gap are
        // both 3.73 box units — the dashes are the teeth — and they scale with
        // the stroke they are cut into.
        val dash = 3.73f * scale
        paint.style = Paint.Style.STROKE
        paint.strokeWidth = 5f * scale
        paint.pathEffect = DashPathEffect(floatArrayOf(dash, dash), 0f)
        // A path, not `drawCircle`: Skia's plain circle is free to skip the
        // paint's path effect, and it would draw a smooth ring with no teeth.
        val ring = Path()
        ring.addCircle(24f * scale, 24f * scale, 9.5f * scale, Path.Direction.CW)
        canvas.drawPath(ring, paint)
        paint.pathEffect = null
        paint.style = Paint.Style.FILL
        canvas.drawCircle(24f * scale, 24f * scale, 3.75f * scale, paint)
      }
      3 -> {
        // mark 3 — **wave**: the web's own path data, stroke width and round
        // cap. A path is not a number, so one matrix carries the box's units to
        // this canvas — the only place `scale` is not a multiplication.
        paint.style = Paint.Style.STROKE
        paint.strokeWidth = 3f * scale
        paint.strokeCap = Paint.Cap.ROUND
        val wave = PathParser.createPathFromPathData("M 9 26 q 5 -11 10 0 t 10 0 t 10 0")
        wave.transform(Matrix().apply { setScale(scale, scale) })
        canvas.drawPath(wave, paint)
      }
    }
    return bitmap
  }

  /**
   * A record's own string field, or `""` when it is absent **or null** —
   * `optString` turns a JSON null into the word "null", which would be a lie
   * told by our own plumbing.
   */
  private fun word(row: JSONObject, name: String): String {
    if (row.isNull(name)) return ""
    return row.optString(name)
  }

  /**
   * **The bubble's read action**: a broadcast an explicit intent reaches by
   * class name, so the manifest declares the receiver and no filter is needed.
   * It carries the record's own id and the node the bubble drew — and nothing
   * else, because the sentence and the room are the core's
   * (`notify::chat_room_of_bubble`).
   */
  private fun read(context: Context, bubble: String, node: String, id: Int): PendingIntent {
    val intent = Intent(context, Bubbles::class.java)
      .putExtra(EXTRA_BUBBLE, bubble)
      .putExtra(EXTRA_NODE, node)
    return PendingIntent.getBroadcast(
      context,
      id,
      intent,
      PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
    )
  }

  /**
   * **The bubble's reply action**: a `RemoteInput` the shade opens for typing,
   * aimed at the same receiver ([`Bubbles`]) under `ACTION_REPLY`. **The
   * `FLAG_MUTABLE` is load-bearing** — Android 12+ only attaches a `RemoteInput`'s
   * results to a mutable `PendingIntent`, and an immutable one drops the typed
   * words with no error. The record's own `id` and the node it drew ride it:
   * replying is reading, so the node is what the reply marks the room read to
   * (`wake::reply`), and the room and the sentence stay the core's.
   */
  private fun reply(
    context: Context,
    bubble: String,
    node: String,
    id: Int,
  ): NotificationCompat.Action {
    val input = RemoteInput.Builder(Bubbles.KEY_REPLY)
      .setLabel(context.getString(R.string.notice_reply))
      .build()
    val intent = Intent(context, Bubbles::class.java)
      .setAction(Bubbles.ACTION_REPLY)
      .putExtra(EXTRA_BUBBLE, bubble)
      .putExtra(EXTRA_NODE, node)
    val pending = PendingIntent.getBroadcast(
      context,
      id,
      intent,
      PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_MUTABLE,
    )
    return NotificationCompat.Action.Builder(
      R.drawable.ic_reply,
      context.getString(R.string.notice_reply),
      pending,
    ).addRemoteInput(input).build()
  }

  /**
   * **A reply this device could not even queue**, said in a bubble of its own.
   * The member typed words into the shade and tapped send, and a tap that
   * vanished with no witness is the one silence this app will not keep:
   * docs/notifications.md's *failures say nothing* is about other people's
   * facts, never this device's own act. The reason is Rust's own sentence
   * (`wake::reply`); the title is a resource.
   */
  fun failed(context: Context, reason: String) {
    channel(context)
    val bubble = NotificationCompat.Builder(context, CHANNEL)
      .setSmallIcon(R.drawable.ic_notice)
      .setContentTitle(context.getString(R.string.notice_reply_failed))
      .setContentText(reason)
      .setAutoCancel(true)
      .setCategory(NotificationCompat.CATEGORY_ERROR)
    try {
      NotificationManagerCompat.from(context).notify(REPLY_FAILED, bubble.build())
    } catch (err: SecurityException) {
      // Notifications turned off, or never allowed — an answer for the member,
      // not an error, and the log line beside this call is the other witness.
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
