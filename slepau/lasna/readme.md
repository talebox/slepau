# lasna ☄️

Reachability. A device behind NAT dials the relay once and keeps that
control channel open; world traffic hitting the relay's `:7001` (from Nginx,
matched by the device's proquint subdomain) makes the relay ask the device
over that channel to open a fresh stream back, which then gets spliced to
the client. Pure connectivity — lasna stores nothing.

Two halves of one binary:

- **server** — `:7000` for devices (TLS, keyed by doc-enrolled node keys),
  `:7001` for clients, plus an authenticated status API (`GET /` lists
  connected device ids).
- **device** — dials `<host>:7000`, forwards each session to `LOCAL_ADDR`
  (the device's own Nginx).

`:7001` is plaintext and stays that way: nginx is the only thing that talks
to it, over loopback, and the browser-facing TLS it terminates is a
different plane with a different trust root.

## Handshake

The first line on `:7000` is one of:

```
DEVICE <device_id> <secret>\n     # register the control channel
SESSION <session_id> <secret>\n   # claim a client waiting on that session
```

The line is read a byte at a time, capped at 256 bytes, and nothing past the
`\n` is consumed (the leg is handed straight to the waiting client).
`<secret>` is `LASNA_SECRET`, compared in constant time; a missing or wrong
secret closes the connection and logs the peer address. The TLS handshake
below and this line share one 10s deadline, so a peer that starts a
handshake and then stalls can't park a task either.

The other direction gets the same cap: the `NEW_CONNECTION <session_id>`
lines the server sends down the control channel are read with the same
bounded, byte-at-a-time read — the server is the authenticated peer there,
but authenticated doesn't mean it may grow the device's buffer without
bound.

## TLS on the device leg — the doc is the CA

On a federated box the whole exchange above happens **inside TLS 1.3**
(`src/tls.rs`). There is no X.509 and no WebPKI: both ends present their
Ed25519 node key as an RFC 7250 raw public key, and each admits the other
only if that key appears in the root-signed placement doc
(`<pool>/fed/doc.json`, verified against the root key `root.pub`). A relay refusing an
unenrolled peer names the key and the doc epoch it looked in.

- **`LASNA_SECRET` demotes.** It still authenticates — it is what says
  *which* device id or pending session an enrolled peer may claim — but it
  is no longer the only thing between the tunnel and the internet.
- **WireGuard retires** as the documented confidentiality stopgap. Keep it
  if you want it; nothing here depends on it any more.
- **The doc is re-read when it changes**, so a doc at epoch+1 that drops a
  node stops that node's next connection without restarting the relay.
- **A box with no doc keeps chapter 2's tunnel**: plaintext, `LASNA_SECRET`
  only, logged loudly at boot. A relay does not refuse to start because the
  box it runs on hasn't been federated.

Because a TLS record starts `0x16` and a handshake line starts `D` or `S`,
one peeked byte tells them apart — so in the default `auto` mode a relay
accepts both and can be upgraded before the devices dialling it are. Flip
to `require` once they have followed.

A refused peer only ever sees a TLS `handshake_failure` alert; the reason is
on the *refusing* side's log, which is where to look when a tunnel won't
come up.

One caveat worth knowing before you debug the wrong thing: **on the relay,
whether the leg is wrapped is decided at boot.** The doc's contents are
re-read live, and a *device* re-decides on every reconnect backoff — so a
device that joins the federation while lasna is running upgrades by itself
the next time it redials (which the relay flipping to `require` forces). A
*relay* that had no doc at boot stays plaintext until restarted; that is
the right shape there, because a relay is enrolled long before it is
deployed.

## Configuration

lasna has no `config/lasna/*.toml`; it reads plain environment variables.

| Variable | Modes | Meaning |
|---|---|---|
| `LASNA_MODE` | all | `server`, `device:<host>` or `none`/unset (idle). A bare `<host>` still works but warns. |
| `LASNA_RELAY_URL` | device | The relay's public base (e.g. `https://relay.example`). The device's own URL is its `DEVICE_ID` in front of the base's host — `https://losab.relay.example` — and that is the word its reach card (`talebox-reach-v1`) carries. |
| `LASNA_SECRET` | server, device | Shared secret, same value on both ends. **Required** — lasna exits with an error without it, because an open `:7000` lets anyone claim a device's subdomain or steal a pending session. |
| `LASNA_TLS` | server, device | `off`, `auto` (default) or `require`. See below. |
| `DEVICE_ID` | device | This device's proquint (e.g. `lasob`). Required; no default. |
| `LOCAL_ADDR` | device | Where sessions are forwarded, default `127.0.0.1:80`. |
| `SOCKET`, `URL` | server | Status API, as in every slepau. |

Nothing above says where the placement doc and the keys are. No environment
does any more: the box has one home (`pool::home`, `TALEBOX_DATA` or the
folder beside the binary) and `auto`/`require` read `<home>/pool/fed/doc.json`,
`<home>/root.pub` and `<home>/node.k` under it.

**Someone must be dialable.** Replication removes homing, not NAT: a box
with no road of its own is reached through the relay, so its composed
public URL is what belongs in the record's `at` (that one is
`TALEBOX_ADDR`'s, at founding) and in the box's reach card when the record
has no address for it. Without a relay or some other door on one end,
nothing on the family plane can find the box.

`LASNA_TLS`, following `TALEBOX_UPDATE` / `TALEBOX_WEB`'s convention:

| Value | Means |
|---|---|
| `off` / `0` / `false` / `no` | Never wrap. Chapter 2's tunnel, byte for byte. |
| *unset* / `auto` | Wrap **if** this box holds a doc that enrolls its own node key. Otherwise plaintext, with a warning saying which piece was missing. The relay accepts plaintext peers too. |
| `require` / `on` / `1` | Wrap, or don't boot. A plaintext peer on `:7000` is refused by name. The intended steady state. |

`auto` decides from **local** configuration only — never from what the peer
answered. A downgrade the far end can trigger is the attack, not a
compatibility feature.

Both halves log which way they came up:

```
Devices on 0.0.0.0:7000 over TLS as node lusab (LASNA_TLS=auto)
Registered over TLS as node lusaf (LASNA_TLS=require)
```

## Deploying

Nothing in this repo starts lasna in production — the systemd units live on
the boxes — so this is the recipe those units must follow, not a script you
can run here.

**`LASNA_SECRET`.** Generate once, same value on both ends:

```sh
openssl rand -hex 32
```

Keep it in `keys/` (gitignored) or the unit's environment — e.g. a
root-owned `EnvironmentFile=` beside the other keys — never in the repo.
Both server and device mode exit with a clear error without it.

**`LASNA_TLS`.** `auto` exists for the transition, not forever. The order
that needs no flag day:

1. Enroll the relay's and each device's node key in the placement doc, and
   get the doc + `root.pub` + `node.k` onto every box (the join ceremony
   does this).
2. Leave everything on `auto`. The relay wraps and still accepts plaintext;
   each device upgrades by itself on its next reconnect — boot order
   doesn't matter.
3. Once every box logs `over TLS as node …`, set `LASNA_TLS=require` in
   the units on **both** ends and restart. From then on a plaintext peer is
   refused by name and a missing doc is a boot failure, which is the point.
