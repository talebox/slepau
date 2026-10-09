# The cutover

Because I hadn't let go. Every photo was in the box **AND** still in the laptop's own folders — the same small disk, twice.

So I told it to take the folder over. It checked that all of it was in, swapped my `Pictures` for a window into the `tale` folder, and set the originals aside in case I got cold feet again.

```sh
dacru adopt ~/Pictures
```

```text
All of ~/Pictures, verified on your box.
Adopted!
```

```sh
dacru trash                     # what adopt set aside
dacru adopt ~/Pictures --undo   # cold feet again? everything back
```

For folders that keep growing, it could watch on a timer — new files flowed to the box by themselves.

```sh
dacru watch ~/Pictures ~/Documents --every 60
```

Deletions never flowed the other way: what I deleted on the laptop, the box still had. I was glad about that the day I deleted `rectifier5.json` by accident and got it back 😄.

That was the day. Then it was night, and I did what anyone does when everything they own is on one small machine: I lay in bed and [asked it a question](chunk/sanuz_dafuf).

id: lanob_jusit
parents: nivid_barop
