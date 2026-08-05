# lasna ☄️

Reachability. A device behind NAT dials the relay once and keeps that
control channel open; world traffic hitting the relay's `:7001` (from Nginx,
matched by the device's proquint subdomain) makes the relay ask the device
over that channel to open a fresh stream back, which then gets spliced to
the client. Pure connectivity — lasna stores nothing.

Two halves of one binary:

- **server** — `:7000` for devices, `:7001` for clients, plus an
  authenticated status API (`GET /` lists connected device ids).
- **device** — dials `<host>:7000`, forwards each session to `LOCAL_ADDR`
  (the device's own Nginx).

## Handshake

The first line on `:7000` is one of:

```
DEVICE <device_id> <secret>\n     # register the control channel
SESSION <session_id> <secret>\n   # claim a client waiting on that session
```

The line is read a byte at a time, capped at 256 bytes with a 10s deadline,
and nothing past the `\n` is consumed (the socket is handed straight to the
waiting client). `<secret>` is `LASNA_SECRET`, compared in constant time;
a missing or wrong secret closes the connection and logs the peer address.

The secret is the MVP mechanism — it authenticates, it does not encrypt.
Confidentiality is still WireGuard's job until the device leg is wrapped in
TLS with doc-delivered node keys (chapter 3; see the `TODO(ch3)` in
`src/device.rs`).

## Configuration

lasna has no `config/lasna/*.toml`; it reads plain environment variables.

| Variable | Modes | Meaning |
|---|---|---|
| `LASNA_MODE` | all | `server`, `device:<host>` or `none`/unset (idle). A bare `<host>` still works but warns. |
| `LASNA_SECRET` | server, device | Shared secret, same value on both ends. **Required** — lasna exits with an error without it, because an open `:7000` lets anyone claim a device's subdomain or steal a pending session. |
| `DEVICE_ID` | device | This device's proquint (e.g. `lasob`). Required; no default. |
| `LOCAL_ADDR` | device | Where sessions are forwarded, default `127.0.0.1:80`. |
| `SOCKET`, `URL` | server | Status API, as in every slepau. |

Generate a secret:

```sh
openssl rand -hex 32
```

Keep it in `keys/` (gitignored) or the deploy environment — never in the
repo. Deploy plumbing that starts lasna (`scripts/docker.nu`, systemd units
on devices) has to pass `LASNA_SECRET` through now, or the process exits.
