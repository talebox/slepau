# The ingestion -> nivid_barop

You could just hand it folders. All of them. The pictures, the documents, the old external drive that makes a sound when it spins up like it's clearing its throat.

```sh
dacru ingest ~/Pictures
dacru ingest ~/Documents
dacru ingest /run/media/luka/OLD_EXTERNAL  # it barely spins
```

The first terabyte took all night. I closed the laptop lid at some point without thinking, which killed it 🫠, and I figured I'd have to start over. I didn't. It picked up where it stopped, like it had been waiting.

Weeks later I ran it again — took minutes. Everything it had already seen, it skipped, and it wrote me a receipt to prove it.

```text
1.2TB walked, 780GB skipped (receipt saved), 0 uploaded, 96k matched.
```

So [where did it all go](chunk/rurif_sifol)?
