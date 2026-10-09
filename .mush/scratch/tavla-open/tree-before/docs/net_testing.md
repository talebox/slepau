# Network weather — one instrument for every lane

Status: **built** (swept 2026-09-12) — both instruments, and the app-lane
door variants riding the headless shell.

What exists: **Instrument 1**, `slepau/talebox/src/fed/weather.rs` (the
vocabulary, the seeded interposer, `Link::weathered`, `Sky::{Steady, Flap,
Dial}`), the connector seam on `Node` (test-only field; the dialer's one
escape into TCP is `connect_link`), and the weathered suite + `the_seed_soak`
in `slepau/talebox/src/fed/tests.rs` — all under
`#[tokio::test(start_paused = true)]`, virtual hours for real milliseconds.
**Instrument 2**, the `tcima/` crate (shim bin, control API, in-crate tests),
`scripts/weather.nu`, `fed up --weather` + `fed weather` (the invite's `at`
points at the shim; both planes degrade per direction), and
`stack up --weather` (`E2E_BASE` through it is one env var). **The app lane**,
`web/e2e/shell_weather.test.js` + `web/e2e/weather.mjs`: the shell against the
weathered twin of the door (`test app` boots `stack up --weather`;
`E2E_WEATHER_BASE`/`E2E_WEATHER_CONTROL`), storm / silent / clear-recovery /
flap scenarios beside `shell.test.js`'s dark/stalled.

Still open, deliberately: scripted lane *checks* under weather (half-open
recovery, ping-vs-proxy under storm — today by-hand `fed weather` sessions),
and `fed link down` absorbing into `weather refuse`. Both are owned by
`docs/matrix.md`'s floor B catalog (`half_open_recovery`, `ping_vs_proxy`).

This is the network sibling of `docs/app_testing.md` and assumes
`docs/testing.md`'s doctrine throughout.

## The vocabulary: weather

A link has weather. Both instruments speak these names — a profile is a named
thing a test reads like prose, never a soup of numbers at the call site:

| profile | means | stands for |
|---|---|---|
| `clear` | perfect link | the loopback we test on today |
| `rain` | ~40 ms, 1% loss, jitter | a domestic uplink on a normal day |
| `storm` | ~300 ms, 5% loss, reorder, dup | the campsite hotspot |
| `silent` | accepts, delivers nothing, never closes | the half-open router — the failure *refused* never rehearses |
| `refuse` | listener closed | what `fed link down` does today, absorbed |
| `flap` | alternates `clear`/`silent` on a cadence | the wifi at the edge of the yard |

Weather is **per direction**. Asymmetry is not an option, it is the point:
"north hears south, south doesn't hear north" is where the nastiest
federation bugs live, and a symmetric instrument cannot express it.

Every other lane models the network as binary — reachable or gone:
`fed link down`'s clean *refused*, a client born offline at
`http://127.0.0.1:1`, `stack pause-door`'s stopped nginx, `fed box down`'s
SIGTERM. Real federation lives in the third state, **up but bad** (loss,
latency, flaps, a router that accepts the SYN and then says nothing), and
that state's bug classes — a dial hanging to `CONNECT_SECS` on a half-open
door, nginx's proxy timeouts racing the 20 s ping, `SocketDB`'s 15 s timeout
against a *stalled* door, a handover whose ack died in a flap — are why the
instrument exists.

## Instrument 1 — weather on a `Link` (in-process, seconds)

The protocol under weather, beside the existing harness. `Link` is two
channels of `String`; the interposer is a task between two `Link::pair()`s
that, per frame and per direction, consults a seeded RNG against a profile —
drop, hold, duplicate, or release held frames out of order — and
`Link::weathered(weather)` hands back the pair. The connector seam makes the
dialer's one escape into real TCP (`dial`) a test-only field on `Node`
(`Config::connector`), so `spawn()`'s whole loop — supervisor, dialers,
beacons, sessions — runs two (or five) full nodes in one process under
weather, with nothing mocked but the socket. The connector folds the dial
count into the seed, so a redial never replays the identical frame fate.
Every fed cadence is `tokio::time`, so `#[tokio::test(start_paused = true)]`
makes a "40 s" convergence run in milliseconds.

The one leak: `Beacon::now` → `pool::now_secs()` and peer aging (`Seen.at`,
`PEER_DOWN_SECS`) read `SystemTime`, which paused time does not move — aging
assertions stay on real time until a `test_clock` cargo feature on `pool`
(present in test builds, never in a shipped binary) is worth its weight.
Defer it; say so in the test that wants it.

**Seeds.** Every weathered test takes a seed and prints it in the panic
message. A failing seed becomes a *named* test — the way
`dropped_reordered_and_duplicated_messages_converge` is the pinned form of one
bad afternoon. One `#[ignore]`d soak (`the_seed_soak`) loops random seeds.
Tokio's scheduler is not guaranteed-deterministic, so a seed reproduces with
*high probability*: one that stops reproducing is promoted to an explicit
`Vec<Wire>` fixture and stops depending on the scheduler — the promotion
convention `docs/testing.md` records.

**Catches so far.** One-way silence starves head delivery **both** ways — a
head's body is pushed by its owner on seeing the receiver's beacon fall
behind, and that trigger rides the dead direction while beacon metadata still
flows on the live one. Pinned in
`an_asymmetric_silence_starves_both_head_directions`. The three-node suite
sharpened it: *any holder* pushes a head it stores (`Node::heard` has no
ownership check), so heads relay through a middleman and the starvation is a
fact about pairs — the `three in a triangle` section of
`slepau/talebox/src/fed/tests.rs`. The app lane's first catch: a write whose
reply died in a **short** silence was stranded forever — `REPLY_TIMEOUT` in
`client/src/conn/mod.rs` left the op journal-marked `is_sent`, and only a
reconnect (`WIRE_SILENT`, 45 s of *no* frames, or a socket error) cleared it.
Fixed where it lived (the timed-out arm un-marks the entry and re-arms the
drain; the client-minted op id makes the re-send safe against a late reply),
pinned cheaply too via `conn`'s connector seam and its paused-time stall/flap
tests, with `web/e2e/shell_weather.test.js`'s "the sky clears" and "flapping
door" green as the stack-level confirmation.

## Instrument 2 — weather at the door (the shim, lanes, minutes)

The *stack* under weather: real TCP, real TLS, real tungstenite, real nginx
buffering and proxy timeouts, real `SocketDB` — everything instrument 1
rightfully mocks. The invite's `at` is north's *nginx* address, and
everything federated rides it — the `/fed/stream` websocket and the
blob/union/gossip HTTP hops — so one shim in front of the door degrades the
whole inter-household link at once, both planes, exactly as a bad uplink
would. It is userspace TCP, not netem/tc/namespaces: kernel shaping needs
root, and no sudo for local dev is a repo law. What it forgoes is named in
the limits.

`tcima/` — one binary, house I/O conventions: links as `name = {listen,
upstream}` pairs at start; control over loopback HTTP (`POST
/link/south_north {"to_upstream": "storm", "to_client": "rain"}`, profiles by
name or explicit fields for one number); per direction, latency+jitter, loss
(byte-chunk granularity — on TCP a "lost" chunk is a stall+retransmit
simulated as delay), bandwidth cap, `silent`, `refuse`, and
connection-scoped faults; one JSON line to stdout per state change, so a
lane's log reads like the weather report it is.

Wiring, three lanes, one shim:

1. **fed:** `fed up --weather` renders the shim's port into the invite's `at`
   (one branch in `fed_join_body`, not a harness); `fed weather south_north
   storm` mirrors `fed link down`, which can later become `weather refuse` —
   one primitive fewer.
2. **stack/e2e:** the shim in front of :8123 for the suites that want it;
   `E2E_BASE` through the shim is one env var.
3. **app:** `test app` boots `stack up --weather`; the shell's offline
   scenarios get their cousins as one-line variants — door **slow** (does
   the cache fallback fire, or does the webview eat the 15 s timeout?), door
   **silent** (is a stall distinguished from offline?), door **flapping**
   (does the drain re-queue cleanly mid-burst?).

**Fixed profiles only in the lanes — no randomness.** A 7-minute lane that
flakes is a lane nobody runs; the lottery belongs in instrument 1, where a
ticket costs milliseconds and prints its seed.

## Who asserts what

`docs/testing.md`'s harness table, extended. Same doctrine: a claim belongs
to the cheapest harness that can make it honestly, and the expensive ones
stop restating it.

| harness | can only it say it | cost |
|---|---|---|
| `Vec<Wire>` → `inbound` (exists) | the *algebra*: high-water, epoch fence, exact abuse orderings — the reproducibility floor seeds degrade to | ~ms |
| instrument 1, paused time | the *protocol under weather*: convergence, flap timing, asymmetry, backoff bounds, whole-loop behaviour | ~s, seeded |
| instrument 2 in `test fed` / `test e2e` / `test app` | the *stack under weather*: TCP/TLS/nginx/SocketDB/shell realities | minutes, fixed profiles |

## Honest limits (named, per house rule)

- **Seeds reproduce with high probability, not certainty** — tokio's
  scheduler is not deterministic; the promotion rule is the mitigation.
- **TCP-level only** — no packet corruption, MTU games or UDP; a device
  leg's datagram weather would be a different instrument, in a different doc.
- **The shim is a loopback hop** — its latency floor is microseconds, fine
  for the ms-scale profiles, meaningless below that.
- **The browser/webview never sees real weather** — instrument 2 degrades
  the door, not the client's own radio.
- **Wall-clock aging** (`pool::now_secs`) escapes paused time; aging
  assertions run real-time until the `test_clock` feature is worth its
  weight.
