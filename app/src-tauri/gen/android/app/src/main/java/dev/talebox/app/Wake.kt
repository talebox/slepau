package dev.talebox.app

/**
 * The core's door, for the threads that have no webview.
 *
 * A push arrives in a service, and a service has no activity, no window
 * and nothing of Tauri's in its hand — but all the network in this app
 * belongs to the core, and the core is Rust. So these are the whole
 * conversation: wake and look, remember an address, open a path, mark
 * a room read from its bubble, and answer a room from one.
 *
 * Nothing here decides anything. The sentences come back composed
 * (`notify::compose`), in the same JSON lines the headless test lane
 * already reads, so the phone and the lane can never drift into two
 * vocabularies.
 */
object Wake {
  init {
    // The same library the activity loads. Asking twice costs nothing, and
    // a push can start this process with no activity in it at all.
    System.loadLibrary("talebox_app_lib")
  }

  /**
   * One pass: connect, wait for the node, re-read the views, diff, and
   * answer with what is worth saying — a JSON list of notices. `[]` for
   * every way this can come to nothing (no node, signed out, nobody
   * answering), because failures say nothing, ever.
   *
   * `inFront` is the member actually looking at the app: then the pass
   * still remembers what it found, and says none of it.
   *
   * Blocks for as long as the look takes. Never call it on the main
   * thread.
   */
  @JvmStatic external fun pass(data: String, inFront: Boolean): String

  /**
   * A distributor handed this phone an address to be woken at — or took
   * one away, which is an empty [endpoint]. Told to the node right away
   * when there is a session to tell it with; otherwise the next time the
   * app opens carries it.
   */
  @JvmStatic external fun endpoint(data: String, kind: String, endpoint: String)

  /** A notice was tapped: one of the shell's own paths, opened. */
  @JvmStatic external fun open(path: String)

  /**
   * **A room was read from its bubble** — the bubble's `Mark as read`, and
   * the same write the UI makes when a room is read. `bubble` is the
   * record's own id and `node` the newest line the bubble drew; the core
   * derives the room from the id, so nothing here composes or parses one.
   *
   * Answers the door's own JSON object (`wake::answer`): `why` is `""` when
   * the node took the mark, or the reason it didn't — `Bubbles` logs it,
   * because a bubble tap has no other witness — and `clear` is the record ids
   * to take down besides the bubble (the group's header, when this room was
   * the last one announced). Blocks for as long as the write takes. Never
   * call it on the main thread.
   */
  @JvmStatic external fun seen(data: String, bubble: String, node: String): String

  /**
   * **A room was answered from its bubble** — the bubble's `Reply`, and the
   * same plain message the UI sends. `bubble` is the record's own id, `node`
   * the newest line the bubble drew, and the room is derived from the id in
   * the core; `text` is the member's typed words, which Rust queues durably
   * before it tries the wire (`wake::reply`), so a reply typed with no signal
   * still lands on the next `Online`. Nothing here composes a room or a
   * sentence.
   *
   * Answers the door's own JSON object (`wake::answer`): `why` is `""` when
   * the reply landed or is queued (a durable queue is not a failure), or the
   * reason it could not even be queued — `Bubbles` logs it and posts it back at
   * the member — and `clear` is the record ids to take down. Blocks for as long
   * as the write takes. Never call it on the main thread.
   */
  @JvmStatic external fun reply(data: String, bubble: String, node: String, text: String): String
}
