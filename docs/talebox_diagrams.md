Here's the architecture in four views — one overview, then three in-depth cuts (data plane, storage format, and the courier cycle as a sequence).

## 1. General overview — two layers, three tiers

```mermaid
flowchart TD
    subgraph phones["Phone tier — token + identity key, never the family key"]
        PJ["Journal<br/>(own signed entries, D1)"]
        PC["Plaintext cache<br/>(own readable views)"]
        PK["Carried class<br/>(sealed containers + others' entries<br/>verify-without-read)"]
        PB["Budgeted store — one eviction ladder<br/>own unacked > carried > tail > pins > cache"]
        PJ --> PB
        PC --> PB
        PK --> PB
    end

    subgraph nodes["Node tier — full stack, one role-less binary"]
        SJ["Stage journals<br/>(one per user)"]
        POOL["Pool replica<br/>(sealed, compressed,<br/>content-addressed containers)"]
        REG["Registers<br/>(doc epoch, heads, releases,<br/>applied-set, revocation watermark)"]
        KEEP["Keeper loop<br/>(scrub, heal, GC, retention,<br/>repack — one Budget)"]
        POOL --- KEEP
        REG --- KEEP
    end

    subgraph owner["Owner of a dataset — a node holding its pen"]
        PEN["The pen (one per dataset)"]
        APPLY["apply — base compare,<br/>same arithmetic everywhere"]
        SEAL["compress → seal → pool<br/>sign head, bump high-water"]
        PEN --> APPLY --> SEAL
    end

    DOC["Placement doc — root-signed register<br/>who owns what, who may sign, eptalochs fence"]

    phones -- "entry union (D2)<br/>any authenticated edge" --> nodes
    nodes -- "entry union / wire" --> owner
    phones -- "pocket carry:<br/>entries, heads, envelopes (D5–D7)" --> owner
    owner -- "signed heads + applied-set<br/>ride back any path" --> nodes
    nodes -- "views under read rights<br/>grey checks fill" --> phones
    DOC -. "names every edge's endpoint<br/>authority never travels" .-> owner
    DOC -.-> nodes
```

Reading: **facts flow up any edge, authority never moves.** Phones and nodes both run journals (one abstraction); only a doc-listed node holds a pen; the doc is the register that says who signs the other registers.

## 2. In-depth — the life of a write (data plane)

```mermaid
flowchart TD
    K["Keystroke — Anna edits the packing list"]
    E["Entry {op, resource, value, base}<br/>signed by device key (D1)<br/>base = hash-chain, runs coalesce (D4)"]
    OV["Optimistic overlay renders instantly<br/>same apply as the owner — preview<br/>cannot diverge from verdict"]
    GC1["Grey check: queued"]
    U1["Union with the Pi (D2)<br/>id-list exchange, runs relay whole"]
    PIJ["Pi stage journal +<br/>Pi applies to local view<br/>next writer chains on the result"]
    U2["John's pocket unions at the Pi<br/>carried class — evict-first,<br/>never counts toward durability"]
    DRAIN["Drain at the owner<br/>(any path: direct, wire, pocket)"]
    AP["apply: base == head?<br/>applied | conflict copy | duplicate<br/>op-id dedupe makes replays no-ops"]
    SEAL2["compress-then-seal → pool<br/>head signed, seq++, applied-set updated"]
    BACK["Return trip (D5–D7):<br/>heads + applied-set + watermarks gossip,<br/>sealed envelopes ride addressed"]
    GC2["Grey check fills: durable, epoch N<br/>Pi journals clear, album un-stales"]

    K --> E --> OV --> GC1
    E --> U1 --> PIJ --> U2 --> DRAIN
    U1 --> DRAIN
    DRAIN --> AP --> SEAL2 --> BACK --> GC2
```

The three arrows into `DRAIN` are the point: direct socket, wire, and pocket are the *same verb* — the owner can't tell how an entry traveled, only who signed it.

## 3. In-depth — storage format (object/container split)

```mermaid
flowchart TD
    subgraph identity["Objects — unit of identity and dedupe"]
        O1["tiny file / chunk value<br/>(bytes → one address)"]
        O2["media file<br/>(one object)"]
        O3["big file → CDC chunks<br/>+ manifest object"]
    end

    subgraph containers["Containers — unit of compression, seal, travel"]
        C1["Pack — thousands of small objects,<br/>one compression stream<br/>(context recovered)"]
        C2["Solo container —<br/>incompressible detected, stored raw inside seal"]
        C3["Chunk containers —<br/>random access, partial carry,<br/>resumable across Saturdays"]
    end

    IDX["object → container index<br/>(the RAM bill at 10 TB)"]
    KEEP2["Keeper loop: repack cold, split hot<br/>— same Budget as scrub/heal/GC"]
    TRAVEL["Travel: want-lists name objects,<br/>carriers haul containers<br/>sealed + per-container compressed<br/>= verify-without-read couriers"]

    O1 --> C1
    O2 --> C2
    O3 --> C3
    C1 --> IDX
    C2 --> IDX
    C3 --> IDX
    IDX --> KEEP2
    C1 --> TRAVEL
    C2 --> TRAVEL
    C3 --> TRAVEL
```

One format, one knob — how objects fill containers, decided by size at write time. Compression is paid once at seal time on wall power; phones only decompress.

## 4. In-depth — one Saturday (the courier cycle)

```mermaid
sequenceDiagram
    participant A as Anna's phone (cabin)
    participant P as Pi (auth replica, K_PUBLIC)
    participant J as John's phone (courier)
    participant H as Home (auth's pen)

    Note over A,P: Week at the cabin — partition holds
    A->>P: entries + mint-request<br/>(signed by device key, freshness window)
    P->>P: apply to local view, badge provisional
    P->>J: union — entries, mint-requests,<br/>Pi's own mint-request

    Note over J,H: Saturday, in town
    J->>H: drain — everyone's entries + requests
    H->>H: verify device sigs, check watermark,<br/>apply, seal, sign heads
    H->>J: heads + applied-set + revocation watermark (D5)<br/>tokens sealed to recipients' keys (D7)<br/>album bytes up to budget (D6)

    Note over J: carries ciphertext it cannot spend

    Note over J,P: Saturday evening, back at the cabin
    J->>P: union — heads, applied-set,<br/>watermark, envelopes, bytes
    P->>P: unseal own envelope — fresh session<br/>journals clear, badges resolve
    P->>A: her envelope + applied-set
    A->>A: unseal token, grey checks fill

    Note over A,H: Sessions renewed. Nobody did anything.
```

If you want one of these embedded in `docs/talebox_implementation.md` (the overview and the Saturday sequence are the two that earn their bytes, I'd say), tell me which and I'll add them with a line of framing prose.
