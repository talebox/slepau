# TO_FIX.md — lasna

Known issues found during review (2026-08). Lasna is currently **dormant**
(not deployed on devices), so nothing here was urgent — fix before ever
re-enabling the tunnel.

**Status (2026-08): items 1–6 and the nits are fixed** (see notes under each).
Deferred, clearly marked below: TLS on the device leg, and the repo ↔ device
nginx drift. Env vars are documented in `readme.md`.

## Critical (before exposing `:7000` to the internet)

### 1. No authentication or encryption on the tunnel ports — FIXED (auth part)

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

**Deferred — TLS (rustls) on the device leg.** Not added here: it is a large
dependency addition, and `LASNA_SECRET` authenticates while WireGuard remains
the documented stopgap for confidentiality. The right shape is TLS keyed by
doc-delivered node keys, which is a chapter-3 change — marked in the code
with `TODO(ch3)` at the top of `device.rs::handle_device_connection`.
Doc-verified node keys / PASETO deliberately **not** implemented here.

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

- Anything that starts lasna in `server` or `device` mode must now pass
  `LASNA_SECRET` (`scripts/docker.nu` sets `LASNA_MODE=server` /
  `LASNA_MODE=talebox.dev` without one) or the process exits with a clear
  error. Deploy plumbing is outside lasna's tree, so it wasn't touched.
- The device's control channel read (`run_device_client`, `read_line` on
  server-sent `NEW_CONNECTION` lines) is still uncapped. The server is the
  authenticated peer there, so it's a much smaller surface than `:7000` was,
  but it could get the same treatment.
