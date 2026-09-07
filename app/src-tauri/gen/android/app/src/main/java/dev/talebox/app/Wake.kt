package dev.talebox.app

/**
 * The core's door, for the threads that have no webview.
 *
 * A push arrives in a service, and a service has no activity, no window
 * and nothing of Tauri's in its hand — but all the network in this app
 * belongs to the core, and the core is Rust. So these three are the whole
 * conversation: wake and look, remember an address, open a path.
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
}
