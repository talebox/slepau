# The rehearsal -> nivid_barop

Twenty years, one command. I wanted to see the plan before I trusted it with anything, and there was a verb for exactly that:

```sh
dacru rehearse ~/Pictures
```

```text
1.2TB walked. Would upload 310GB — the rest is caches, builds,
and files already on your box. Nothing moved: this was a rehearsal.
```

It read right. So:

```sh
dacru ingest ~/Pictures
dacru ingest ~/Documents
dacru ingest /run/media/luka/OLD_EXTERNAL   # the drive that barely spins
```

The walk was polite about it. Anything the box already had uploaded nothing — it matched the file, not the filename. `node_modules`, caches, venvs were skipped, each with a receipt line, so every byte I didn't carry was accounted for.

The first terabyte was an overnight job. I killed it once by closing the lid 🫠. Running it again picked up where it stopped. The second run, weeks later, took minutes.

```text
1.2TB walked, 780GB skipped (receipt saved), 310GB uploaded, 96k matched.
```

Nothing organized yet. Already sleeping better. Though it did raise the question of [where it all went](chunk/rurif_sifol).
