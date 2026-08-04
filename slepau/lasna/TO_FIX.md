# TO_FIX.md — lasna

Known issues found during review (2026-08). Lasna is currently **dormant**
(not deployed on devices), so nothing here is urgent — fix before ever
re-enabling the tunnel.

## Critical (before exposing `:7000` to the internet)

### 1. No authentication or encryption on the tunnel ports

`device.rs` (`handle_device_connection`): anyone who can reach `:7000` can:

- send `DEVICE <any-id>` and hijack that device's subdomain traffic, and
- send `SESSION <id>` and steal a pending client's request/response stream
  (socket is handed over with zero verification, `device.rs:118-138`).

Session IDs are random 32-bit (`Proquint::default()`), so not trivially
guessable, but the `DEVICE` registration is completely open.

**Fix:** add a shared-secret/PASETO token to the `DEVICE` and `SESSION`
handshake lines (consistent with the rest of the stack), or wrap the device
leg in TLS.

### 2. Panic on single-label Host headers

`client.rs:125-135` (`decode_device_id_from_subdomain`): the
`!parts.is_empty()` check is always true (`split` yields ≥ 1 element), and
the fallback `DeviceId::from_quint(parts[1])` indexes out of bounds when the
host has no second label and `parts[0]` isn't a valid quint
(e.g. `Host: localhost`). Panic kills the connection task.

**Fix:** use `parts.get(1)` and return `Error::InvalidHostFormat` when absent.

## Should fix

### 3. `PENDING_CONNECTIONS` leaks entries

`client.rs` (`handle_client_connection`): the pending entry is only removed
when a `SESSION` arrives (`device.rs:124`). If the device never calls back,
the 30s `timeout` fires and the handler errors out — but the `tx` stays in
the map. Same if writing `NEW_CONNECTION` fails after the insert. The map
grows with every failed session.

**Fix:** remove the entry on all error paths after insertion (or add an
expiry sweep).

### 4. Unbounded `read_line` on the handshake

`device.rs:51`: `BufReader::read_line` into a `String` with no cap — a
client of `:7000` can send unbounded data without a newline and exhaust
memory.

**Fix:** cap the read (e.g. `.take(256)` before `read_line`, or
`AsyncReadExt::take`).

### 5. Hacky disconnect detection on the control channel

`device.rs:82-111`: the monitor loop polls `try_read` every 1s while holding
the `write()` lock on the shared `RwLock<TcpStream>`, silently discarding
any bytes the device sends. Works, but couples the control-channel lock to a
polling loop and would eat protocol data if the device ever legitimately
wrote.

**Fix:** split the stream (read/write halves) so reads don't need the write
lock, or use `readable()` + `peek`.

### 6. Fragile `BufReader` buffering on the handshake

`device.rs` (`handle_device_connection`): the first line is read through a
`BufReader` over `&mut socket`, then the raw `socket` is moved onward — any
bytes buffered past the newline would be silently dropped. Not triggerable
with the current client (flushes the line alone), but a latent footgun if
the device ever pipelines.

**Fix:** read the line byte-by-byte without buffering past `\n`, or pass the
`BufReader` (with its buffer) along with the socket.

## Nits

- `main.rs:36-42` (`get_device_id`): has a literal "WARNING we need to
  change this later" — silently defaults when `DEVICE_ID` is unset/invalid.
  Should fail loudly in device mode.
- `main.rs:50`: `LASNA_MODE` dispatch by `contains(".")` is obscure; use an
  explicit enum/`--mode` flag.
- `error.rs`: unused `Utf8`/`Join` variants and commented-out code.
- Repo ↔ device drift: `/etc/nginx/sites/` on deployed devices contains
  `gibos.conf`/`monolithic.conf` not present in `config/nginx/sites/`.
