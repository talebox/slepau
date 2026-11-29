// The sound, as the phone's own: a media session, and the notification that
// stands for it in the shade.
//
// A browser already has this half. `stores/sound.js` speaks
// `navigator.mediaSession` — metadata, a throttled position, five transport
// actions — and Chrome turns that into a lock screen, media keys, and the
// shade's own player. Android's WebView has no media-session surface at all:
// the same calls there are a page talking to nobody, and a sound playing from
// the app is invisible to the system. So this is the surface, spelled out.
//
// Three pieces, one each:
//
//   - `NowPlaying`, the Tauri plugin: the door Rust reaches
//     (`commands::now_playing`, from `bridge.js`'s `now_playing`). It decides
//     nothing — every word is the page's (`stores/sound.js`'s state).
//   - `Playing`, the engine: one `android.media.session.MediaSession` and the
//     `Notification.MediaStyle` that draws it, plus the artwork cache. There
//     is exactly one sound in the app (`sound.js`: one element, one item), so
//     there is exactly one session, for the life of the process.
//   - `NowPlayingService`, the foreground service: **a cached app is a frozen
//     app**, and a frozen app's WebView is a paused sound. While a sound is
//     out the process is playing, and the system must be told so
//     (`mediaPlayback`) or it will take the process back a few minutes into
//     the first song. `startForeground` is the *first* thing it does — the
//     system gives a `startForegroundService()` about five seconds and then
//     kills the process — and **the card it raises is the page's own**
//     (`Playing.notification`, the one id): a claim never passes through a
//     smaller card, so a key pressed in the shade repaints nothing. A held
//     sound holds the process; only the sound being over lets it go.
//
// **The transport keys go back to the page**, never pressed here: the page
// owns the element, the seek rule, and the one handler table
// `session_wire()` builds for `navigator.mediaSession` — the notification must
// press *that* table or the two worlds drift (a seek that clamps differently,
// a pause that leaves the pill lying). A key travels `MediaSession.Callback` →
// `Playing.report` (JNI, `commands::media`) → `talebox://media` →
// `bridge.js`'s `on_media` → `sound.js`. `evaluateJavascript` would have done
// it too (`Downloads.kt` does), but the event road is the app's own
// (`notify::open`): it reaches a page that is mounted, it needs no WebView
// handle on this side, and it is the one road every other shell→page edge
// already takes.
//
// **The card is the room's, not one element's.** The words are
// `web/common/stores/card.js::card_of`'s fold — the bar while a screen stands
// (the song, the film, the picture over either), the hand's own element when
// none does — and the arrows it offers are the bar's own presses: a session's
// previous/next item, a film's ±10 s, a lone sound's start and no next. That is
// why the button row **and the session's own action mask** are built from
// `can_prev`/`can_next` and not from a constant three (`Playing.actions_for`): a
// media notification must never draw a dead button, and the shade's and the lock
// screen's controls are the session's mask, not our row.
//
// Only platform classes (`android.media.session`, `android.app.Notification`)
// — no `androidx.media`: `MediaStyle` and `MediaSession` are both in the
// framework, and the release APK grows no dependency for this.
package dev.talebox.app

import android.Manifest
import android.app.Activity
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.pm.ServiceInfo
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.drawable.Icon
import android.media.MediaMetadata
import android.media.session.MediaSession
import android.media.session.PlaybackState
import android.os.Build
import android.os.IBinder
import android.util.Log
import android.util.LruCache
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.Plugin
import androidx.core.app.NotificationManagerCompat
import java.io.ByteArrayOutputStream
import java.net.HttpURLConnection
import java.net.URL
import java.util.concurrent.Executors

/**
 * One sound, as `stores/sound.js` holds it — the page's own state, carried
 * whole. `key` is the item's identity (the record's id, or the `src` when a
 * body names no record): the same key is the same sound and updates in place,
 * a new one is a new sound.
 *
 * `artwork` is an absolute URL this side can fetch with no credential, or ""
 * — the page composes it (`stores/bridge.ts`), because only the page knows
 * whether the shell has a credential-free origin to offer.
 */
@InvokeArg
class PlayingArgs {
  var key: String = ""
  var title: String = ""
  var artist: String = ""
  var album: String = ""
  var artwork: String = ""
  var playing: Boolean = false
  var position: Double = 0.0
  var duration: Double = 0.0

  /**
   * **May the card's ⏮/⏭ act?** — the page's fold decides
   * (`web/common/stores/card.js`): a session steps an item, a film steps its own
   * ten seconds, a still over a stopped room has neither, and a lone sound has
   * its start and no next. The names are the wire's (`stores/bridge.ts`'s
   * `NowPlaying`), and `true` is what a state that does not carry them means: the
   * pair of arrows every card drew before they existed.
   */
  var can_prev: Boolean = true
  var can_next: Boolean = true
}

/**
 * The door (`commands::now_playing`). Rust-only in the sense that matters: the
 * webview reaches it through the shell's own command (which is in the app's
 * `invoke_handler`, not a plugin door), so the ACL stays `core:default`.
 *
 * A refusal is a sentence and never a stopped sound: the notification is the
 * accessory, the page is the player. Everything here is called off the main
 * thread (Tauri's IPC thread) and touches no UI of ours, so it does its work
 * where it is called.
 */
@TauriPlugin
class NowPlaying(private val host: Activity) : Plugin(host) {
  @Command
  fun update(invoke: Invoke) {
    val args = try {
      invoke.parseArgs(PlayingArgs::class.java)
    } catch (err: Throwable) {
      invoke.reject("The notification's arguments made no sense: $err")
      return
    }
    try {
      Playing.show(host, args)
      invoke.resolve()
    } catch (err: Throwable) {
      invoke.reject("The sound plays, but its notification would not go up: $err")
    }
    ask()
  }

  @Command
  fun clear(invoke: Invoke) {
    try {
      Playing.clear(host)
    } catch (err: Throwable) {
      Log.d(TAG, "NowPlaying: couldn't take the notification down ($err)")
    }
    invoke.resolve()
  }

  /**
   * **Android 13 and up shows nothing that wasn't asked for**, the media card
   * included. Asked when a sound first needs one — the member pressed play, so
   * they are looking at the app — and once per process: a refusal is an
   * answer, and a sheet about nothing is worse than a card that never came.
   *
   * `MainActivity.askToSpeak` asks the same permission for bubbles, but only
   * once a UnifiedPush distributor exists; somebody with none is still owed
   * their transport.
   */
  private fun ask() {
    if (asked || Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) return
    asked = true
    val allowed = host.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS)
    if (allowed == PackageManager.PERMISSION_GRANTED) return
    host.runOnUiThread {
      try {
        host.requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), ASKED)
      } catch (err: Throwable) {
        Log.d(TAG, "NowPlaying: couldn't ask for the notification ($err)")
      }
    }
  }

  private var asked = false

  companion object {
    private const val TAG = "Talebox"
    private const val ASKED = 8211
  }
}

/**
 * One session, one notification, one sound.
 *
 * **Idempotent by `key`**: a tick of the clock is the same sound again and
 * must not rebuild the world; a new key resets the session (no artwork, the
 * page's position, the page's length). The notification itself is only posted
 * when what it draws changes (`face`) — a position tick is a `PlaybackState`
 * write and nothing else, so a phone in a pocket is not redrawing a
 * notification every second.
 *
 * State is written by the IPC thread, the artwork thread, and the session's
 * own callbacks, so each field below is `@Volatile` and nothing is read twice
 * across a check.
 */
object Playing {
  private const val TAG = "Talebox"

  /** What every card offers, whatever it plays. There is no `onSeekForward` on
   *  the platform's `Callback` (only `onFastForward` and `onRewind`), so a
   *  headset's ±10 s keys are declared as those two and the page is what makes
   *  each step ten seconds. These three are not gated: the fact that gates them
   *  on the page is the bar's `transport` (`stores/sound.js::rewind`/`jump`),
   *  which the card does not carry — and a card with no transport has a duration
   *  of `0` (`stores/card.js::clock_of`), so the shade draws no scrubber for
   *  `SEEK_TO` to be dead in — and a headset key that presses nothing is quieter
   *  than a button that draws nothing. */
  private const val ALWAYS = PlaybackState.ACTION_PLAY or
    PlaybackState.ACTION_PAUSE or
    PlaybackState.ACTION_PLAY_PAUSE or
    PlaybackState.ACTION_FAST_FORWARD or
    PlaybackState.ACTION_REWIND or
    PlaybackState.ACTION_SEEK_TO

  /** **What this card may offer, off the two facts it is drawn from** —
   *  `docs/vidni.md` §7.3: the bar's one pair, whichever word the system called
   *  it by, and only where the page's fold says the press can act. The session's
   *  state (`paint`) and the notification's own row (`notification`) both ask
   *  this and nothing else, so the shade's and the lock screen's arrows are the
   *  row's arrows: a row built from the flags beside a mask built from a
   *  constant is how the shade came to draw two buttons the card did not have. */
  private fun actions_for(can_prev: Boolean, can_next: Boolean): Long =
    ALWAYS or
      (if (can_prev) PlaybackState.ACTION_SKIP_TO_PREVIOUS else 0L) or
      (if (can_next) PlaybackState.ACTION_SKIP_TO_NEXT else 0L)

  /** Does a mask carry this word? — the row's one question of the state. */
  private fun offers(mask: Long, what: Long): Boolean = (mask and what) != 0L

  /** What a cover may weigh before it is not worth decoding (a poster, not a
   *  record: the shade draws it at 512 px). */
  private const val ART_BYTES = 8 * 1024 * 1024
  private const val ART_MAX = 512

  init {
    // The same library the activity loads (`Wake`'s reason): this object may
    // be touched before the activity ever calls it.
    System.loadLibrary("talebox_app_lib")
  }

  @Volatile private var session: MediaSession? = null
  @Volatile private var row: PlayingArgs? = null
  @Volatile private var art: Bitmap? = null
  @Volatile private var art_url: String = ""
  @Volatile private var face: String = ""

  /** The service was asked for and has not said it is gone. Set before the
   *  `startForegroundService` call returns, cleared in the service's
   *  `onDestroy`: one ask per sound, never one per tick. */
  @Volatile private var running = false

  /** The platform said no to the foreground claim for *this* sound. Asking
   *  again a second later is the same no, and a loop of refused starts is
   *  its own way to lose the process. A new sound asks again. */
  @Volatile private var refused = false

  /** `serve` (IPC thread) and `foreground`/`hush` (main thread) both write
   *  the two flags above; this is what keeps them one story. */
  private val hold = Any()

  /** The last few covers, by URL: a replay of the same record asks the
   *  loopback origin for nothing, and a scrub back to a picture costs nothing. */
  private val art_cache = LruCache<String, Bitmap>(4)

  /** Cover fetches, one at a time and off the IPC thread. */
  private val artwork = Executors.newSingleThreadExecutor()

  // ── the door ───────────────────────────────────────────────────────────
  /** The page says what the sound is now. */
  fun show(context: Context, args: PlayingArgs) {
    try {
      follow(context, args)
    } catch (err: Throwable) {
      // The card is the accessory and the page is the player: a card that
      // would not follow the sound must not come back through the door as a
      // refusal (the page ticks about once a second — that would be one
      // rejection a second), and it must never be a reason to stop the sound.
      Log.w(TAG, "NowPlaying: the card would not follow the sound ($err)")
    }
  }

  private fun follow(context: Context, args: PlayingArgs) {
    val same = row?.key == args.key
    row = args
    if (!same) {
      art = null
      art_url = ""
      // A new sound is a new question: a refusal belongs to the sound it
      // refused, not to this one.
      synchronized(hold) { refused = false }
    }
    val live = session(context)
    describe(live, args)
    paint(live, args)
    val now = drawn(args)
    val redraw = now != face
    if (redraw) face = now
    // **One claim per sound, and a pause does not let it go.** The service
    // raises this very card (the page's state is already `row`), and a held
    // sound holds the process either way — so a pause is an *update* of the
    // notification already standing (`post` below, same id), never a stop and
    // a re-raise. Stopping here was the flicker: `onDestroy` detached the
    // card and the next play re-raised one the shade had to lay out again.
    if (args.playing) serve(context)
    if (redraw) post(context)
    // The face last: it arrives from the network and repaints on its own.
    fetch(context, args.artwork)
  }

  /** The sound is over (the page stopped it, or it played to its end) — the
   *  one thing that lets the process go (`hush`). */
  fun clear(context: Context) {
    row = null
    art = null
    art_url = ""
    face = ""
    synchronized(hold) { refused = false }
    session?.let { session ->
      try {
        session.isActive = false
        session.release()
      } catch (err: Throwable) {
        Log.d(TAG, "NowPlaying: the session would not let go ($err)")
      }
    }
    session = null
    try {
      NotificationManagerCompat.from(context).cancel(NowPlayingService.NOTICE)
    } catch (err: Throwable) {
      Log.d(TAG, "NowPlaying: nothing in the shade to take down ($err)")
    }
    hush(context)
  }

  /** Is a sound held — playing or paused? A held sound holds the process, and
   *  only a cleared one lets it go. */
  fun held(): Boolean = row != null

  /**
   * The service's word about itself: `up` while it holds the process, and
   * `denied` when the platform would not let it. A state and not an
   * exception, because the next tick must not ask again.
   */
  fun foreground(up: Boolean, denied: Boolean = false) {
    synchronized(hold) {
      running = up
      if (denied) refused = true
    }
  }

  /**
   * **A transport key, from the shade or a headset or the lock screen.** The
   * page presses it (`commands::media` → `talebox://media`): it owns the
   * element and the one handler table, and two transports that each seeked
   * their own way would be two players by the end of the week.
   */
  fun transport(action: String, position: Double = 0.0) {
    try {
      report(action, position)
    } catch (err: Throwable) {
      Log.d(TAG, "NowPlaying: the page won't hear $action ($err)")
    }
  }

  /** `commands::media`'s other end: one action, and where a scrub landed. */
  @JvmStatic private external fun report(action: String, position: Double)

  // ── the session ────────────────────────────────────────────────────────
  private fun session(context: Context): MediaSession {
    session?.let { return it }
    val made = MediaSession(context.applicationContext, TAG)
    made.setCallback(
      object : MediaSession.Callback() {
        override fun onPlay() = transport("play")
        override fun onPause() = transport("pause")
        override fun onFastForward() = transport("seekforward")
        override fun onRewind() = transport("seekbackward")
        override fun onSkipToPrevious() = transport("previoustrack")
        override fun onSkipToNext() = transport("nexttrack")
        override fun onSeekTo(position: Long) = transport("seekto", position / 1000.0)
      }
    )
    // Required on 24–25 for media buttons to be routed at all; a no-op from
    // 26 (where the session's playback state says what it takes).
    @Suppress("DEPRECATION")
    made.setFlags(
      MediaSession.FLAG_HANDLES_MEDIA_BUTTONS or MediaSession.FLAG_HANDLES_TRANSPORT_CONTROLS
    )
    made.isActive = true
    session = made
    return made
  }

  /** What the system draws: the words, and how long the sound is. */
  private fun describe(session: MediaSession, args: PlayingArgs) {
    val meta = MediaMetadata.Builder()
      .putString(MediaMetadata.METADATA_KEY_TITLE, args.title)
      .putString(MediaMetadata.METADATA_KEY_ARTIST, args.artist)
      .putString(MediaMetadata.METADATA_KEY_ALBUM, args.album)
      .putLong(MediaMetadata.METADATA_KEY_DURATION, millis(args.duration))
    art?.let { bitmap ->
      // Both keys: the lock screen reads `ART`, some shades read `ALBUM_ART`
      meta.putBitmap(MediaMetadata.METADATA_KEY_ART, bitmap)
      meta.putBitmap(MediaMetadata.METADATA_KEY_ALBUM_ART, bitmap)
    }
    session.setMetadata(meta.build())
  }

  /** Where the sound is — and it is the only thing written on a tick. A paused
   *  state that claimed speed 1 would keep the shade's clock running. The mask
   *  is the card's (`actions_for`): a state that carried every action is a lock
   *  screen offering presses the page will not take. */
  private fun paint(session: MediaSession, args: PlayingArgs) {
    val state = PlaybackState.Builder()
      .setActions(actions_for(args.can_prev, args.can_next))
      .setState(
        if (args.playing) PlaybackState.STATE_PLAYING else PlaybackState.STATE_PAUSED,
        millis(args.position),
        if (args.playing) 1f else 0f,
      )
      .build()
    session.setPlaybackState(state)
  }

  // ── the notification ───────────────────────────────────────────────────
  /** What the shade shows, or null when no sound is held (a service with
   *  nothing to draw must stop, not stand). */
  fun notification(context: Context): Notification? {
    val args = row ?: return null
    NowPlayingService.channel(context)
    val builder = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
      Notification.Builder(context, NowPlayingService.CHANNEL)
    } else {
      @Suppress("DEPRECATION")
      Notification.Builder(context).setPriority(Notification.PRIORITY_LOW)
    }
    builder
      .setSmallIcon(R.drawable.ic_notice)
      .setContentTitle(args.title.ifBlank { context.getString(R.string.app_name) })
      // **The two lines the page gave, never a blank one.** A household record
      // carries a title and often only one of the other two, so the second
      // line is the artist when there is one and the album otherwise, and the
      // album only rides its own line beside an artist.
      .setContentText(
        when {
          args.artist.isNotBlank() -> args.artist
          args.album.isNotBlank() -> args.album
          else -> null
        }
      )
      .setSubText(if (args.artist.isBlank() || args.album.isBlank()) null else args.album)
      // The whole card is the button: tapping it opens the app, and the app is
      // already showing the sound (`sound.js` is the shell's, not a page's).
      .setContentIntent(open(context))
      .setLargeIcon(art)
      .setVisibility(Notification.VISIBILITY_PUBLIC)
      .setCategory(Notification.CATEGORY_TRANSPORT)
      .setShowWhen(false)
      .setOnlyAlertOnce(true)
      .setOngoing(args.playing)
    // **The row is the bar's own** (`docs/vidni.md` §7.3): ⏮  ❚❚/▶  ⏭ — and a
    // glyph is drawn only where its press can act, so a still over a stopped
    // room draws one button, not three that do nothing. The whole row is still
    // one order for every medium. It reads the session's own mask
    // (`actions_for`) rather than the flags beside it: one rule, so the row and
    // the shade cannot disagree about what this card can do.
    val mask = actions_for(args.can_prev, args.can_next)
    val actions = mutableListOf<Notification.Action>()
    if (offers(mask, PlaybackState.ACTION_SKIP_TO_PREVIOUS)) {
      actions.add(
        action(
          context,
          NowPlayingService.ACTION_PREVIOUS,
          android.R.drawable.ic_media_previous,
          R.string.media_previous,
        )
      )
    }
    actions.add(
      if (args.playing) {
        action(
          context,
          NowPlayingService.ACTION_PAUSE,
          android.R.drawable.ic_media_pause,
          R.string.media_pause,
        )
      } else {
        action(
          context,
          NowPlayingService.ACTION_PLAY,
          android.R.drawable.ic_media_play,
          R.string.media_play,
        )
      }
    )
    if (offers(mask, PlaybackState.ACTION_SKIP_TO_NEXT)) {
      actions.add(
        action(
          context,
          NowPlayingService.ACTION_NEXT,
          android.R.drawable.ic_media_next,
          R.string.media_next,
        )
      )
    }
    for (one in actions) builder.addAction(one)
    // The style is what makes this the system's media notification rather than
    // a card with three buttons: the session's own controls (lock screen,
    // quick settings, a watch) are routed from the same token.
    builder.setStyle(
      Notification.MediaStyle()
        .setMediaSession(session(context).sessionToken)
        .setShowActionsInCompactView(*actions.indices.toList().take(3).toIntArray())
    )
    return builder.build()
  }

  private fun post(context: Context) {
    val notice = notification(context) ?: return
    try {
      // The same id the service called `startForeground` with: this is an
      // update of that one notification, never a second card beside it.
      NotificationManagerCompat.from(context).notify(NowPlayingService.NOTICE, notice)
    } catch (err: Throwable) {
      // Turned off in Settings, or never allowed: an answer for the member,
      // not a reason to stop the sound.
      Log.d(TAG, "NowPlaying: no room in the shade ($err)")
    }
  }

  private fun action(
    context: Context,
    what: String,
    icon: Int,
    label: Int,
  ): Notification.Action =
    Notification.Action.Builder(
      Icon.createWithResource(context, icon),
      context.getString(label),
      // `getForegroundService` on O and up: the system knows this intent is a
      // media service talking to itself, so a press in the shade is never
      // refused as a background service start.
      if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
        PendingIntent.getForegroundService(context, what.hashCode(), order(context, what), flags())
      } else {
        @Suppress("DEPRECATION")
        PendingIntent.getService(context, what.hashCode(), order(context, what), flags())
      },
    ).build()

  private fun flags(): Int =
    PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE

  private fun order(context: Context, what: String): Intent =
    Intent(context, NowPlayingService::class.java).setAction(what)

  /** The card's tap: the app, as it stands. No extra to read — the sound is
   *  already the shell's, so being brought forward *is* the whole answer. */
  private fun open(context: Context): PendingIntent =
    PendingIntent.getActivity(
      context,
      0,
      Intent(context, MainActivity::class.java)
        .setAction(Intent.ACTION_VIEW)
        .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP),
      flags(),
    )

  /**
   * **The foreground half, and why there is one.** A cached process is frozen
   * (`ActivityManager`'s cached-app freezer, and Doze before it), and a frozen
   * WebView is a paused sound — the page cannot even see its own clock. With a
   * `mediaPlayback` foreground service the process is playing, which is what
   * the system asks of a player: it is also why Android 14 wants
   * `FOREGROUND_SERVICE_MEDIA_PLAYBACK` in the manifest.
   *
   * `startForegroundService` is only legal from the front (Android 12+), and a
   * sound starts under a hand on the page, so the first `show` is the legal
   * moment. A refusal is logged and not argued with: the notification still
   * stands, and the sound plays for as long as the process lives.
   *
   * **Once per sound, not once per tick.** The page ticks about once a second,
   * and a start per tick is several starts racing one `startForeground` — the
   * ones that lose are the process (`ForegroundServiceDidNotStartInTime`).
   * `running` is set before the call returns, so the next tick is silent; the
   * service clears it in `onDestroy`, and a platform that says no clears it
   * too, with `refused` keeping the next second from asking the same question.
   * A pause is not a stop (`follow`): there is no second claim to race.
   */
  private fun serve(context: Context) {
    synchronized(hold) {
      if (running || refused) return
      if (row?.playing != true) return
      running = true
      try {
        // Nothing but the action: the card the service raises is
        // `Playing.notification`'s, built off `row` — never a title-only one.
        val intent = order(context, NowPlayingService.ACTION_START)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
          context.startForegroundService(intent)
        } else {
          context.startService(intent)
        }
      } catch (err: Throwable) {
        // `ForegroundServiceStartNotAllowedException` (31+, the background
        // case), a `SecurityException` for a type or permission, whatever an
        // OEM has instead: all of them are "not this time". The card stands
        // without the process being held, and a refusal is not retried.
        running = false
        refused = true
        Log.w(TAG, "NowPlaying: the sound plays without a foreground service ($err)")
      }
    }
  }

  /** Let the process go — the sound is over, or the page said nothing is held.
   *  A pause is not this (`follow`). */
  private fun hush(context: Context) {
    synchronized(hold) { running = false }
    try {
      context.stopService(Intent(context, NowPlayingService::class.java))
    } catch (err: Throwable) {
      Log.w(TAG, "NowPlaying: the service wouldn't stop ($err)")
    }
  }

  // ── the face ───────────────────────────────────────────────────────────
  /**
   * Fetch and decode the cover — and **`null` for every way that fails**: no
   * URL (the shell has no credential-free origin to offer: `media_origin` is
   * unset), no answer, a body that is not a picture, a build that refuses
   * cleartext to a loopback address. An ornament is not worth a broken card.
   */
  private fun fetch(context: Context, url: String) {
    if (url.isBlank() || url == art_url) return
    art_url = url
    art_cache.get(url)?.let { cached ->
      art = cached
      repaint(context, url)
      return
    }
    val app = context.applicationContext
    artwork.execute {
      val bitmap = read(url)?.let { decode(it) }
      if (bitmap == null) {
        Log.d(TAG, "NowPlaying: no cover at $url.")
        return@execute
      }
      art_cache.put(url, bitmap)
      // Overtaken while it travelled: the next item's face is already asked for
      if (art_url != url) return@execute
      art = bitmap
      repaint(app, url)
    }
  }

  /** The cover landed for the sound that is still held: redraw. */
  private fun repaint(context: Context, url: String) {
    val args = row ?: return
    if (art_url != url) return
    describe(session(context), args)
    face = drawn(args)
    post(context)
  }

  private fun read(url: String): ByteArray? = try {
    val connection = URL(url).openConnection() as HttpURLConnection
    connection.connectTimeout = 4000
    connection.readTimeout = 8000
    connection.instanceFollowRedirects = true
    try {
      val out = ByteArrayOutputStream()
      val buffer = ByteArray(16 * 1024)
      connection.inputStream.use { input ->
        while (true) {
          val read = input.read(buffer)
          if (read < 0) break
          out.write(buffer, 0, read)
          if (out.size() > ART_BYTES) return null
        }
      }
      out.toByteArray()
    } finally {
      connection.disconnect()
    }
  } catch (err: Throwable) {
    Log.d(TAG, "NowPlaying: couldn't fetch $url ($err)")
    null
  }

  /** Decoded at the shade's size, not the record's: bounds first, then a
   *  sample step, so a 4000 px cover is never 64 MB in a phone's heap. */
  private fun decode(bytes: ByteArray): Bitmap? {
    val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    BitmapFactory.decodeByteArray(bytes, 0, bytes.size, bounds)
    if (bounds.outWidth <= 0 || bounds.outHeight <= 0) return null
    var sample = 1
    while (maxOf(bounds.outWidth, bounds.outHeight) / (sample * 2) >= ART_MAX) sample *= 2
    return BitmapFactory.decodeByteArray(
      bytes,
      0,
      bytes.size,
      BitmapFactory.Options().apply { inSampleSize = sample },
    )
  }

  /** What the notification draws, as one string: a position tick changes none
   *  of it, so a tick repaints no notification — and a capability change does,
   *  because it is a button appearing or going. */
  private fun drawn(args: PlayingArgs): String =
    listOf(
      args.key,
      args.title,
      args.artist,
      args.album,
      args.playing.toString(),
      args.duration.toString(),
      args.can_prev.toString(),
      args.can_next.toString(),
      if (art == null) "-" else "+",
    ).joinToString("\u0000")

  private fun millis(seconds: Double): Long =
    if (!seconds.isFinite() || seconds < 0) 0 else (seconds * 1000).toLong()
}

/**
 * **The process, held up while a sound is out.** Nothing of the player lives
 * here: the session and the notification are `Playing`'s, because the plugin
 * talks to them from the IPC thread and a service is a lifecycle, not a store.
 * This is the one thing only a service can do — `startForeground`, which is
 * the system's word for "this process is playing, don't freeze it".
 *
 * **`startForeground` is the first statement, and that is the whole point.**
 * Android gives a `startForegroundService()` about five seconds and then
 * throws `RemoteServiceException$ForegroundServiceDidNotStartInTimeException`
 * on the main thread, taking the process with it. So the claim is made before
 * anything else — and **it is made with the page's own card**
 * (`Playing.notification`, the one id the shade already shows): a claim, or a
 * transport key pressed in the shade, is a repaint of the same words and never
 * a smaller card the member watches grow back. Nothing here fetches: the cover
 * is whatever `Playing` has already decoded. A card is an ornament, and it
 * must never be able to kill the sound — so a bare card stands in only when
 * nothing is held at all, and the service stops right after it.
 *
 * Every action it receives comes from a `PendingIntent` of ours: the first
 * `START` (the service was not up: be foreground) or a transport key pressed
 * in the shade (the page answers it; `startForeground` on an
 * already-foreground service is how a `getForegroundService` intent is
 * answered).
 */
class NowPlayingService : Service() {
  override fun onBind(intent: Intent?): IBinder? = null

  override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
    // The deadline first: no cover fetch, no page, no I/O before it.
    val front = front()

    // The shade's keys go to the page, which owns the element and the one
    // handler table.
    when (intent?.action) {
      NowPlayingService.ACTION_PLAY -> Playing.transport("play")
      NowPlayingService.ACTION_PAUSE -> Playing.transport("pause")
      NowPlayingService.ACTION_PREVIOUS -> Playing.transport("previoustrack")
      NowPlayingService.ACTION_NEXT -> Playing.transport("nexttrack")
      else -> {}
    }

    // **Nothing held is nothing to stand for** (the page cleared between the
    // request and here): the claim above already met the deadline, so standing
    // down now is the whole answer. Nothing is raised again here — the claim
    // *was* the page's card, and a key pressed in the shade changed no word of
    // it.
    val held = try {
      Playing.held()
    } catch (err: Throwable) {
      Log.w(TAG, "NowPlayingService: nothing to stand for ($err)")
      false
    }
    // The phone would not hold the process for us either: don't stand as a
    // service that draws a card and protects nothing.
    if (!held || !front) stopSelf()
    return START_NOT_STICKY
  }

  /**
   * The foreground claim itself — the one thing in this class that must never
   * be late — with the card the page's state already draws. `Playing` is
   * initialized before any service of ours can start (`serve` is its own call,
   * and a transport intent comes from a card it built), so reading it here
   * costs a class look, not the native library's first load on a cold one.
   */
  private fun front(): Boolean {
    val notice = claim()
    if (notice == null) {
      Playing.foreground(false, denied = true)
      return false
    }
    return try {
      raise(notice)
      Playing.foreground(true)
      true
    } catch (err: Throwable) {
      // `ForegroundServiceStartNotAllowedException` (31+, the background
      // case), `SecurityException` (a type the manifest does not declare, or a
      // permission the install did not grant), `RemoteServiceException`, and
      // whatever an OEM has instead: one sentence, "not this phone, not this
      // time", and the sound plays on without the claim.
      Log.w(TAG, "NowPlayingService: no foreground claim; the sound plays on ($err)")
      Playing.foreground(false, denied = true)
      false
    }
  }

  /** The page's card and, *only* when no sound is held, a bare one that stands
   *  for nothing but meets the deadline (the caller stops the service at once,
   *  so the member never sees it). */
  private fun claim(): Notification? =
    try {
      Playing.notification(this) ?: bare()
    } catch (err: Throwable) {
      Log.w(TAG, "NowPlayingService: the card would not build; a bare one meets the deadline ($err)")
      bare()
    }

  private fun raise(notice: Notification) {
    // The type must be the one the manifest declares, spelled the same: on
    // Android 14+ a type that is not declared throws `SecurityException`.
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
      startForeground(NOTICE, notice, ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK)
    } else {
      startForeground(NOTICE, notice)
    }
  }

  /** The last resort: one icon and the app's name, no session and no I/O —
   *  what the deadline needs when there is nothing held to draw. */
  private fun bare(): Notification? = try {
    channel(this)
    val builder = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
      Notification.Builder(this, CHANNEL)
    } else {
      @Suppress("DEPRECATION")
      Notification.Builder(this).setPriority(Notification.PRIORITY_LOW)
    }
    builder
      .setSmallIcon(R.drawable.ic_notice)
      .setContentTitle(getString(R.string.app_name))
      .setCategory(Notification.CATEGORY_TRANSPORT)
      .setShowWhen(false)
      .setOnlyAlertOnce(true)
      .setOngoing(true)
      .build()
  } catch (err: Throwable) {
    Log.w(TAG, "NowPlayingService: no card to claim behind ($err)")
    null
  }

  override fun onDestroy() {
    // **A sound still held keeps its card, and that is the whole rule.** No
    // path of ours stops the service while a sound is out (`Playing.hush` is
    // the sound being over), so this is the system taking it back: DETACH
    // leaves the notification standing and the shade's play key — a
    // `getForegroundService` intent — may raise the service again. A cleared
    // sound takes its card with it.
    val held = try {
      Playing.held()
    } catch (err: Throwable) {
      false
    }
    try {
      if (held) {
        stopForeground(STOP_FOREGROUND_DETACH)
      } else {
        stopForeground(STOP_FOREGROUND_REMOVE)
      }
    } catch (err: Throwable) {
      Log.w(TAG, "NowPlayingService: the foreground claim wouldn't let go ($err)")
    }
    Playing.foreground(false)
    super.onDestroy()
  }

  companion object {
    private const val TAG = "Talebox"

    /** The shade's own channel: a media card must never buzz. Defined here
     *  rather than in `Playing` because the claim is raised before anything
     *  else — and `Playing`'s `init` loads the native library, which the
     *  deadline may not wait for. */
    const val CHANNEL = "talebox-media"

    /** One id: the claim, the card, and every tick are one notification, never
     *  two standing side by side. */
    const val NOTICE = 0x7462

    const val ACTION_START = "dev.talebox.app.nowplaying.START"
    const val ACTION_PLAY = "dev.talebox.app.nowplaying.PLAY"
    const val ACTION_PAUSE = "dev.talebox.app.nowplaying.PAUSE"
    const val ACTION_PREVIOUS = "dev.talebox.app.nowplaying.PREVIOUS"
    const val ACTION_NEXT = "dev.talebox.app.nowplaying.NEXT"

    /** The channel, created from a class that loads nothing. */
    fun channel(context: Context) {
      if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return
      val manager = context.getSystemService(NotificationManager::class.java) ?: return
      if (manager.getNotificationChannel(CHANNEL) != null) return
      val made = NotificationChannel(
        CHANNEL,
        context.getString(R.string.media_channel),
        NotificationManager.IMPORTANCE_LOW,
      )
      made.description = context.getString(R.string.media_channel_about)
      made.setShowBadge(false)
      manager.createNotificationChannel(made)
    }
  }
}
