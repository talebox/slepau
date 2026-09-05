# The ingestion -> nivid_barop

You could hand it entire folders: the pictures, the documents, the old external drive that barely spins.

```sh
dacru ingest ~/Pictures
dacru ingest ~/Documents
dacru ingest /run/media/luka/OLD_EXTERNAL  # it barely spins
```

The first terabyte was an overnight job.

I killed it once by closing the lid 🫠. Running it again picked up where it stopped.

The second run, weeks later, took minutes: everything it had already seen, it skipped, and it kept a receipt saying so.

```text
1.2TB walked, 780GB skipped (receipt saved), 0 uploaded, 96k matched.
```

So... [where did it all go](chunk/rurif_sifol)?
