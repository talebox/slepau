# TO_FIX.md — lasna

Known issues found during review (2026-08). Lasna is currently **dormant**
(not deployed on devices), so nothing here was urgent — fix before ever
re-enabling the tunnel.

**Status: items 1–6, the nits, and the repo-actionable follow-ups are
fixed** (see notes under each). What's left is clearly marked below and all
of it needs the deployed boxes: the repo ↔ device nginx drift, flipping the
units to `LASNA_TLS=require`, and real-network validation. Env vars and the
deploy recipe are documented in `readme.md`.

## Critical (before exposing `:7000` to the internet)

### 1. No authentication or encryption on the tunnel ports — FIXED

`device.rs` (`handle_device_connection`): anyone who can reach `:7000` could:

- send `DEVICE <any-id>` and hijack that device's subdomain traffic, and
- send `SESSION <id>` and steal a pending client's request/response stream
  (socket was handed over with zero verification).

Session IDs are random 32-bit (`Proquint::default()`), so not trivially
guessable, but the `DEVICE` registration was completely open.

**Fixed:** handshake lines are now `DEVICE <id> <secret>` /
`SESSION <id> <secret>`, where `<secret>` is the 256-bit `LASNA_SECRET`
shared by both ends (`handshake.rs::parse_handshake`, verified with the
constant-time `secret_matches` — hand-rolled XOR accumulate, no new crate).
The secret is checked *before* the id is decoded, so a peer without it can't
probe which ids exist; rejections log the peer address
(`device.rs::accept_device_connections`). Server and device mode both refuse
to start when `LASNA_SECRET` is unset (`main.rs::secret` + `fatal`) — a
silently unauthenticated tunnel was the bug.

**Fixed (encryption part), chapter 3:** the device leg wraps in rustls
(`tls.rs`), keyed by doc-delivered node keys. Both ends present their
Ed25519 node key (`<home>/node.k`) as an RFC 7250 raw public key and admit
the other only if that key is enrolled in the root-signed placement doc —
the doc is the CA, there is no WebPKI on this plane, and a doc at epoch+1
that drops a node is re-read without a restart. `LASNA_SECRET` **demotes**:
it still says which id an enrolled peer may claim, it is no longer the only
thing between the tunnel and the internet, and WireGuard is no longer the
documented confidentiality stopgap.

The switch is `LASNA_TLS` (`off` / `auto` / `require`, default `auto`),
logged at boot by both halves. `auto` decides from local configuration only
— a box with no doc keeps chapter 2's plaintext tunnel exactly, loudly
logged, because a relay that refuses to boot on an unfederated box would be
a regression. Because a TLS record starts `0x16` and a handshake line starts
`D`/`S`, `auto` accepts both, so a relay can be upgraded before its devices;
`require` closes that door. Covered by `src/tests/tls.rs`, including a
loopback round trip through the relay's own listener.

Still true, and only a real deployment can close it: the doc's `addrs` vs.
NAT (`docs/family.md`'s Honesty — replication removes homing, not NAT) is
untested off localhost.

### 2. Panic on single-label Host headers — FIXED

`client.rs` (`decode_device_id_from_subdomain`): the `!parts.is_empty()`
check was always true (`split` yields ≥ 1 element), and the fallback
`DeviceId::from_quint(parts[1])` indexed out of bounds when the host had no
second label (e.g. `Host: localhost`).

**Fixed:** iterates the labels and uses the second one only if it's there,
returning `Error::InvalidHostFormat` otherwise. Covered by
`tests::bad_hosts_are_errors_not_panics` (`""`, `localhost`, `x`, `nope`,
`not.aquint`).

## Should fix

### 3. `PENDING_CONNECTIONS` leaks entries — FIXED

The pending entry used to be removed only when a `SESSION` arrived, so a
device that never called back (30s `timeout`) or a failed `NEW_CONNECTION`
write left the `tx` in the map forever.

**Fixed:** `client.rs::Pending` owns the entry and removes it in `Drop`, so
every exit path from `handle_client_connection` cleans up. `Drop` can't
await, so `PENDING_CONNECTIONS` is now a `std::sync::RwLock` (map ops are
synchronous and nothing is awaited under it). Covered by
`tests::pending_sessions_dont_leak`.

### 4. Unbounded `read_line` on the handshake — FIXED

`BufReader::read_line` into a `String` with no cap — a peer could send
unbounded data without a newline and exhaust memory.

**Fixed:** `handshake.rs::read_handshake_line` stops at `HANDSHAKE_MAX`
(256 bytes) with `Error::HandshakeTooLong`, and `device.rs` wraps the read in
a `HANDSHAKE_TIMEOUT` (10s) so a silent peer can't park a task either.
Covered by `tests::oversize_handshake_is_refused`.

### 5. Hacky disconnect detection on the control channel — FIXED

The monitor loop polled `try_read` every 1s while holding the `write()` lock
on the shared `RwLock<TcpStream>`, silently discarding anything the device
sent.

**Fixed:** the socket is split (`TcpStream::into_split`). The map now holds
`Arc<RwLock<OwnedWriteHalf>>` (`DeviceConnection` in `main.rs`) — client
handlers only ever write — and the monitoring task keeps the read half, so
disconnect detection is a real awaited `read` with no lock and no polling.
Unexpected bytes are logged instead of dropped, and the map entry is only
removed if it's still ours (`Arc::ptr_eq`), so a reconnect isn't clobbered.

### 6. Fragile `BufReader` buffering on the handshake — FIXED

The first line was read through a `BufReader` over `&mut socket` and then the
raw `socket` was moved onward, so anything buffered past the newline would be
silently dropped.

**Fixed:** `read_handshake_line` reads one byte at a time and stops at `\n`,
so the socket handed to the waiting client still holds every byte the peer
pipelined. One syscall per byte is fine for a ≤256 byte line that happens
once per connection. Covered by
`tests::handshake_read_stops_at_the_newline`.

## Nits

- `get_device_id` had a literal "WARNING we need to change this later" and
  silently defaulted to a random id. **Fixed:** `main.rs::device_id` returns
  `MissingDeviceId` / `InvalidDeviceId` and device mode exits with that
  message.
- `LASNA_MODE` dispatch by `contains(".")`. **Fixed:** explicit `Mode` enum
  with `FromStr` — `server`, `device:<host>`, `none`/`idle`/empty. A bare
  `<host>` is still accepted (deploy scripts are outside this change's
  scope) but logs a warning pointing at `device:<host>`.
- `error.rs` unused `Utf8`/`Join` variants and commented-out code.
  **Fixed:** deleted, along with the commented-out blocks in `client.rs`,
  `device.rs` and `error.rs`. New variants cover the handshake/config
  failures instead of ad-hoc boxing.
- **Deferred — repo ↔ device drift:** `/etc/nginx/sites/` on deployed
  devices contains `gibos.conf`/`monolithic.conf` not present in
  `config/nginx/sites/`. Untouched here: the fix lives in `config/nginx/` and
  the deploy scripts, outside lasna's own tree, and needs the deployed boxes
  inspected to know which file is authoritative.

## Follow-ups this change creates

- The device's control channel read (`run_device_client`, `read_line` on
  server-sent `NEW_CONNECTION` lines) was still uncapped. **Fixed:** it now
  goes through the same bounded, byte-at-a-time `read_handshake_line`
  (256-byte cap) the `:7000` handshake got; the `BufReader` is gone. No
  timeout on purpose — the control channel legitimately idles between
  sessions.
- `tls.rs` inlined two things that belong in `common`. **Half done, half
  refused:** `DocSource` moved to `common::federation::doc_source` (a
  mechanical move — it only needed `Fed`, `pool` and `log`, all already
  `common` deps; `tls.rs` re-exports it so nothing else changed).
  `TunnelKey` **stays here deliberately**: its types are rustls's
  (`CertifiedKey`, `CryptoProvider`, `CertificateDer`), so moving it means
  adding `tokio-rustls` to `common` — and `common` is a dependency of every
  crate in the tree, which would put rustls in all of them for one
  tunnel-only newtype. If a second rustls plane ever appears, that's the
  day it moves.
- Deploy plumbing should move relays and devices to `LASNA_TLS=require`
  once both ends hold a doc. **Repo half done, box half deferred:** nothing
  in this repo starts lasna in production (no systemd units, no `LASNA_*`
  in `config/`, the container doesn't run it), so what the repo can hold is
  the recipe — `readme.md`'s "Deploying" section now spells out secret
  generation, the no-flag-day order, and the `require` flip. **Deferred, on
  the boxes:** edit the actual units to pass `LASNA_SECRET`, then flip both
  ends to `LASNA_TLS=require` once every box logs `over TLS as node …`.
- **Wrapped-or-not was decided once, at boot.** The wrong shape for a
  device that gets its doc from the join ceremony while lasna is already
  running. **Fixed (device side):** the reconnect backoff calls
  `Tls::upgraded_from_env` — re-runs `Tls::open` once `<pool>/fed/doc.json`
  exists and swaps the leg in when it comes up wired. Never a downgrade, and
  quiet until the doc actually lands on disk. Covered by
  `tests/tls.rs::a_doc_arriving_mid_run_upgrades_the_device_leg`. The
  *relay* still decides at boot, which is the right shape there: a relay is
  enrolled long before it is deployed.
- **Only a real network can confirm the rest — still deferred, needs a
  deployment.** Everything here was tested on loopback. What is untested:
  two households behind NAT reaching each other through the relay,
  MTU/keepalive behaviour of a long-lived TLS control channel over a real
  link, and the doc's `addrs` matching what a peer can actually dial
  (`docs/family.md`'s Honesty — replication removes homing, not NAT).
