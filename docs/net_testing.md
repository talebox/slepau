# Network weather — one instrument for every lane

Status: **built** (swept 2026-09-12; steps 1–4 and 6 of the build order
below; step 5's app-lane door variants are now built too, riding the
headless shell). What exists:

- **Instrument 1** — `slepau/talebox/src/fed/weather.rs` (the vocabulary,
  the seeded interposer, `Link::weathered`, `Sky::{Steady, Flap, Dial}`),
  the connector seam on `Node` (test-only field; the dialer's one escape
  into TCP is `connect_link`), and the weathered suite + `the_seed_soak`
  in `fed/tests.rs` — all under `#[tokio::test(start_paused = true)]`,
  virtual hours for real milliseconds.
- **Instrument 2** — the `tcima/` workspace crate (the shim bin, control
  API, in-crate tests), `scripts/weather.nu`, `fed up --weather` +
  `fed weather` (the doc's addrs point at the shim, both planes degraded
  per direction), and `stack up --weather` (a weathered twin of the door,
  `E2E_BASE` through it is one env var).
- The promotion convention (seed → named test → `Vec<Wire>` fixture) is in
  docs/testing.md, with the soak's invocation.
- **Step 5** — `web/e2e/shell_weather.test.js` + `web/e2e/weather.mjs`:
  the shell against the weathered twin of the door (`test app` boots
  `stack up --weather`; `E2E_WEATHER_BASE`/`_CONTROL`), storm / silent /
  clear-recovery / flap scenarios beside `shell.test.js`'s dark/stalled.

Still open, deliberately: scripted lane *checks* under weather (half-open
recovery, ping-vs-proxy under storm — today those are by-hand
`fed weather` sessions), and `fed link down` absorbing into
`weather refuse`. Both are now owned by docs/matrix.md's floor B catalog
(`half_open_recovery`, `ping_vs_proxy`), where this plan's successor
lives.

And the instrument's first catch, hours old: one-way silence starves head
delivery **both** ways — a head's body is pushed by its owner on seeing
the receiver's beacon fall behind, and that trigger rides the dead
direction. Beacon metadata still flows on the live one. Pinned in
`an_asymmetric_silence_starves_both_head_directions`, which had to be
renamed from what the plan assumed. (The three-node suite later sharpened
the moral: *any holder* pushes a head it stores — `Node::heard` has no
ownership check — so heads and docs both relay through a middleman, and
the starvation is a fact about pairs, not the protocol. Pinned in the
`three in a triangle` section of `fed/tests.rs`.)

The second catch came from step 5, day one: a write whose reply died in a
**short** silence was stranded forever. `client/src/conn.rs`'s
`REPLY_TIMEOUT` arm left the op journal-marked `is_sent` and only a
reconnect (`WIRE_SILENT`, 45 s of *no* frames, or a socket error) cleared
the marks — so a sub-45 s stall, or a flap whose clear halves keep the
node's 20 s pings flowing, never redelivered. Fixed where it lived: the
timed-out op arm now un-marks the entry and re-arms the drain, and the
client-minted op id is what makes the re-send safe against a late reply.
The pin lives at the cheap layer too — `conn` grew the same connector
seam `fed::Node` has (`Config::connector`, test-only), and its
paused-time stall/flap tests re-send in milliseconds — with
`shell_weather.test.js`'s "the sky clears" and "flapping door" green as
the stack-level confirmation.

The analysis below is kept as written (it is the map the build followed).
It is the network sibling of docs/app_testing.md and assumes
docs/testing.md's doctrine throughout.

## Why

Every lane in the repo models the network as **binary** — reachable or
gone:

- `fed link down` kills a household's nginx: south's dialer sees an
  instant, clean *connection refused* (scripts/fed.nu, ~L882).
- `core.test.js`'s airplane mode is a signed record whose box sits at
  `http://127.0.0.1:1` (`E2E_DEAD_RECORD`) — a client *born* offline,
  never degraded mid-session.
- docs/app_testing.md's "door dark" is *stop nginx* — same refused, seen
  from the shell.
- `fed box down` is a SIGTERM — a death, not an outage.

Real federation lives in the third state: **up but bad**. A DSL uplink
with 2% loss, a campsite hotspot at 400 ms, a wifi that flaps every
minute, a router that half-opens — accepts the SYN and then says nothing
forever. *Refused* is the kindest failure a network has, and it is the
only one we test. The bug classes only the third state can catch:

- a dial that hangs to `CONNECT_SECS` on a half-open door, serially, per
  address — while the backoff math assumed instant refusals;
- nginx's proxy timeouts racing the 20 s ping under latency, killing a
  stream that both ends believe is alive;
- `SocketDB`'s 15 s timeout against a *stalled* (not refused) door — the
  exact smell of the app's "media stuck loading" family, one network
  state over from the one docs/app_testing.md reproduces;
- a doc handover interleaved with a flap — delivered, but the ack lost;
- convergence math that is right for drop/reorder/duplicate (pinned once,
  see below) but was never run against a *stream* of them under time.

And the wire's own design claim — "dropped, reordered and duplicated
messages all land in the same place" — is currently pinned by **one test
that bypasses the wire**: `dropped_reordered_and_duplicated_messages_converge`
(slepau/talebox/src/fed/tests.rs ~L810) hand-builds a `Vec<Wire>` and
feeds `inbound` directly. Honest, and deliberately so per testing.md's
gap note — but it is a fixture, not an instrument. A design claim this
central deserves an instrument.

## What exists already — the seams are all there

The survey, so nobody re-derives it. Nothing below needs inventing;
every seam is in the tree and shaped to receive this.

| seam | where | what it already says |
|---|---|---|
| `Link` — the wire reduced to two `mpsc<String>` channels | `slepau/talebox/src/fed/transport.rs` ~L136; `Link::pair()` is the test seam | handshake refusal, dial rules, session lifetime — over channels, no socket |
| `Box_` / `open` / `serve` / `wire_to` / `until` | `fed/tests.rs` | two real `Node`s over loopback TCP, in-process, ~1 s |
| the doc's `addrs` | `config` via the ceremony; `should_dial` reads it | the **only** thing south uses to find north — a one-line interposition point |
| `fed box up/down`, `fed link up/down`, the Pi | `scripts/fed.nu` | death and refusal, per box, mid-lane |
| walkthroughs 1–5 | `scripts/test.nu` (`test fed`, ~7 min) | disk death, auth death, link drop, owner return, camping trip |
| `stack up` + `client_headless` | `scripts/{stack,test}.nu`, `web/e2e/` | the one-box stack behind rendered nginx |
| `SocketDB(url, make_socket)` | `web/common/stores/socket.ts` | injectable transport on the JS side |
| `app_headless` (planned) | docs/app_testing.md | the shell minus the webview, door-dark as a scenario step |

None of these can say *slow*, *lossy*, *silent*, or *flapping*. That is
the whole gap, and it is one gap, not five — which is why this is one
instrument with one vocabulary, not a per-lane bolt-on.

## The vocabulary: weather

A link has weather. Both instruments below, Rust and nu, speak these
names — a profile is a named thing a test reads like prose, never a soup
of numbers at the call site:

| profile | means | stands for |
|---|---|---|
| `clear` | perfect link | the loopback we test on today |
| `rain` | ~40 ms, 1% loss, jitter | a domestic uplink on a normal day |
| `storm` | ~300 ms, 5% loss, reorder, dup | the campsite hotspot |
| `silent` | accepts, delivers nothing, never closes | the half-open router — the failure *refused* never rehearses |
| `refuse` | listener closed | what `fed link down` does today, absorbed |
| `flap` | alternates `clear`/`silent` on a cadence | the wifi at the edge of the yard |

Weather is **per direction**. Asymmetry is not an option, it is the
point: "north hears south, south doesn't hear north" is where the
nastiest federation bugs live, and a symmetric instrument cannot express
it.

## Instrument 1 — weather on a `Link` (in-process, seconds)

The protocol under weather. Lives beside the existing harness in
`fed/tests.rs` (or a `#[cfg(test)] mod weather` next to it).

**The interposer.** `Link` is two channels of `String`; weather is a
task between two `Link::pair()`s that, per frame and per direction,
consults a seeded RNG against a profile: drop it, hold it (delay),
send it twice, or release held frames out of order. ~60 lines.

```rust
let weather = Weather::seeded(seed).a_to_b(Profile::STORM).b_to_a(Profile::RAIN);
let (a, b) = Link::weathered(weather);
```

**The connector seam.** Today `dialer` calls `dial(addr)` directly
(transport.rs ~L582) — the one place the transport escapes the `Link`
abstraction into real TCP/TLS. Make the connector a field on `Node`:
default is the real `dial`, tests hand in a registry mapping addr → a
weathered `Link` into the peer node's accept path. Then `spawn()`'s
**whole loop** — supervisor, dialers, beacons, sessions — runs two (or
five) full nodes in one test process, under weather, with nothing
mocked but the socket. Today's `wire_to` hand-dials around that loop;
this retires the workaround.

**Time.** Every fed cadence is `tokio::time`
(`interval`/`sleep`/`timeout` — `BEACON_SECS`, `CONNECT_SECS`, the
backoff), so `#[tokio::test(start_paused = true)]` makes them free: the
clock auto-advances when the runtime idles, and a "40 s" convergence
runs in milliseconds. Weather's delays cost nothing for the same
reason. Nothing in the tree uses `start_paused` yet — this is the
single biggest speed lever in the plan.

The one leak: `Beacon::now` → `pool::now_secs()` → `SystemTime`
(pool/src/lib.rs ~L1419), and peer aging (`Seen.at`, `PEER_DOWN_SECS`)
reads it too. Paused time doesn't move the wall clock, so **aging
assertions stay on real time until a clock seam lands**. When one is
worth it: a `test_clock` cargo feature on `pool` enabled from
`talebox`'s dev-dependencies — present in test builds, never compiled
into a shipped binary, which keeps faith with
`no_shipped_config_can_turn_a_test_knob_on`. Defer it; say so in the
test that wants it.

**Seeds.** Every weathered test takes a seed and prints it in the
panic message. A failing seed becomes a *named* test — the way
`dropped_reordered_and_duplicated_messages_converge` is already the
pinned form of one bad afternoon. One `#[ignore]`d soak test loops N
random seeds for whoever wants to burn an hour before a release.
Honesty note: tokio's scheduler is not guaranteed-deterministic, so a
seed reproduces with *high probability*, not certainty — a seed that
stops reproducing gets promoted to an explicit `Vec<Wire>` fixture and
stops depending on the scheduler at all.

**What this instrument alone can say** (and the lanes must stop trying
to): convergence under `storm`; a doc handover across a `flap`; the
asymmetric `silent` split; a session under `rain` never wedges; the
dialer's backoff bounds against `silent` — with paused time, even the
20 s cadences are free to assert on.

## Instrument 2 — weather at the door (the shim, lanes, minutes)

The *stack* under weather: real TCP, real TLS, real tungstenite, real
nginx buffering and proxy timeouts, real `SocketDB` — everything
instrument 1 rightfully mocks.

**Why the door, not the socket.** The doc advertises north's *nginx*
address, and everything federated rides it: the `/fed/stream`
websocket, and the blob/union/gossip HTTP hops (`deliver_held`,
`gossip_sweep` — transport.rs ~L698). One shim in front of the door
degrades the entire inter-household link at once, both planes, exactly
as a bad uplink would. Nothing Link-level can make that claim.

**Why userspace TCP, not netem/tc/namespaces.** Kernel shaping needs
root, and *no sudo for local dev* is a repo law worth more than packet
realism. A tokio TCP proxy is ~300 lines, runs anywhere the lane runs,
and covers every condition in the vocabulary. What it forgoes is named
in the limits below.

**The bin.** A small workspace crate — `tcima/` (Lojban for weather;
name is the builder's call) — one binary, house I/O conventions:

- config at start: links as `name = {listen, upstream}` pairs;
- control over loopback HTTP, because nu speaks `http post` natively:
  `POST /link/south_north {"to_upstream": "storm", "to_client": "rain"}`
  — profiles by name, or explicit fields for a test that needs one
  number;
- per direction: latency+jitter, loss (byte-chunk granularity — this is
  TCP, a "lost" chunk is a stall+retransmit simulated as delay),
  bandwidth cap, `silent`, `refuse`, and connection-scoped faults
  (reset after N bytes, stall forever after the headers);
- one JSON line to stdout per state change, so a lane's log reads like
  the weather report it is.

**Wiring, three lanes, one shim:**

1. **fed:** `fed up --weather` puts the shim's port in the doc's
   `addrs` instead of north's 8140 — the ceremony already renders that
   body (`fed_join_body`), so this is one branch, not a harness. A nu
   verb mirrors the existing pair: `fed weather south_north storm`,
   beside `fed link down`. (`fed link down` itself can later become
   `weather refuse` and stop killing nginx — one primitive fewer.)
2. **stack/e2e:** the shim in front of :8123 for the suites that want
   it; `E2E_BASE` through the shim is one env var.
3. **app (docs/app_testing.md):** the planned "nginx stop/start
   primitive" *is* this shim set to `silent`/`refuse` — build it once
   here instead of once there. The four offline bugs then get their
   missing cousins as one-line scenario variants: door **slow** (does
   the cache fallback fire, or does the webview eat the 15 s timeout?),
   door **silent** (is a stall distinguished from offline?), door
   **flapping** (does the drain re-queue cleanly mid-burst?).

**What the lanes alone can say** — and only this; a lane re-proving
instrument 1's convergence buys nothing and is charged in minutes:

- half-open recovery: the dialer against `silent`, through real
  `CONNECT_SECS`, real backoff, and back on `clear` — within a stated
  bound;
- the 20 s ping actually keeps nginx's proxy from reaping the stream
  under `storm` latency (this is an *nginx* claim, untestable anywhere
  else);
- a blob pull / heal hop surviving `rain` (M2's plane, through the
  rendered door);
- the app scenarios above, through the real shell.

**Fixed profiles only in the lanes — no randomness.** A 7-minute lane
that flakes is a lane nobody runs; the lottery belongs in instrument 1
where a ticket costs milliseconds and prints its seed.

## Who asserts what

testing.md's harness table, extended. Same doctrine: **a claim belongs
to the cheapest harness that can make it honestly**, and the expensive
ones stop restating it.

| harness | can only it say it | cost |
|---|---|---|
| `Vec<Wire>` → `inbound` (exists) | the *algebra*: high-water, epoch fence, exact abuse orderings — keep it; it is the reproducibility floor seeds degrade to | ~ms |
| instrument 1, paused time | the *protocol under weather*: convergence, flap-timing, asymmetry, backoff bounds, whole-loop behaviour | ~s, seeded |
| instrument 2 in `test fed` / `test e2e` / `test app` | the *stack under weather*: TCP/TLS/nginx/SocketDB/shell realities | minutes, fixed profiles |

## Build order and effort

| step | what | size | status |
|---|---|---|---|
| 1 | `Weather` + `Link::weathered`, seeded; first weathered session tests; adopt `start_paused` | small, immediately valuable | **done** |
| 2 | connector seam on `Node` (default = real `dial`); two full nodes in one paused-time test; flap/asymmetry/handover suite | the real work of instrument 1 | **done** |
| 3 | `tcima` bin + nu module (`fed weather`, shim in `stack up`) | ~300 lines Rust + scripts | **done** |
| 4 | `fed up --weather`; 2–3 lane checks (half-open recovery, ping-vs-proxy under storm) | scripts + lane checks | **wiring done**; the scripted checks remain |
| 5 | app lane variants (slow/silent/flap door) — lands with app_testing step 3, same primitive | small once 3 exists | **done** (`shell_weather.test.js`, all green — see the second catch above) |
| 6 | seed soak (`#[ignore]`), failing-seed promotion convention written into testing.md | doc + one test | **done** |

One correction the build taught (kept because the table above predates
it): a weathered *redial* must not replay the identical frame fate — the
connector folds the dial count into the seed, or a seed whose opening
pattern kills the handshake kills every handshake forever. Real weather
doesn't rewind.

Steps 1–2 are one coherent PR and pay immediately (the loss claim gets
its instrument). Step 3 is independent of 1–2; step 5 rides
docs/app_testing.md's build order.

## Honest limits (named, per house rule)

- **Seeds reproduce with high probability, not certainty** — tokio's
  scheduler is not deterministic. The promotion rule (seed → fixture)
  is the mitigation, not a hope.
- **TCP-level only.** No packet corruption, no MTU games, no UDP — if
  lasna's device leg ever needs datagram weather, that is a different
  instrument and a different doc.
- **Wall-clock aging** (`pool::now_secs`) escapes paused time; aging
  assertions run real-time until the `test_clock` feature is worth its
  weight.
- **The shim is a loopback hop** — its latency floor is microseconds,
  fine for the ms-scale profiles, meaningless below that.
- **The browser/webview never sees real weather** — instrument 2
  degrades the door, not the client's own radio. Good enough for every
  bug we have met so far; said out loud in case the next one differs.

## Facts verified during this analysis (trust these, skip re-deriving)

- `Link` is two `mpsc::Sender/Receiver<String>`; `pair()` is
  `#[cfg(test)]`; both real transports (axum in, tungstenite out)
  collapse into it via `pump!` (transport.rs ~L127–223).
- `dialer` → `dial(addr)` at transport.rs ~L582 is the **only** escape
  from `Link` into real TCP on the dial side; `supervisor` (~L717)
  spawns dialers; `spawn()` (~L636) is just `beacons` + `supervisor`.
- All fed cadences are `tokio::time`; nothing in the workspace uses
  `start_paused` or `time::pause` yet (grepped).
- `Beacon::now` → `pool::now_secs()` → `SystemTime::now()`
  (pool/src/lib.rs ~L1419); `Seen.at` aging compares against it.
- The loss test (`fed/tests.rs` ~L810) drives `inbound` directly — the
  wire's loss claim has a fixture, not an instrument, and testing.md
  names this gap ("a real socket is the wrong place to inject a drop").
- `fed link down` kills nginx → *refused*, never *silent*; the doc's
  `addrs` (rendered by `fed_join_body`) is the only route south has to
  north, hence the one-line shim interposition.
- Blob heal / union / gossip ride HTTP through the same door the wire's
  websocket uses (transport.rs `beacons`, ~L698–710) — door-level
  weather degrades both planes at once.
- docs/app_testing.md's airplane primitive is "stop nginx" and its
  build-order step 3 asks for exactly the primitive instrument 2
  generalizes.
- No-sudo local dev is a stated repo law (AGENTS.md) — which rules out
  netem/tc/network-namespaces as the lane mechanism.
