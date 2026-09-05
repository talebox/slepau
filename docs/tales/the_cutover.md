# The cutover -> nivid_barop

Because I hadn't let go. Every photo was in the box **AND** still sitting in the laptop's own folders — same small disk, holding everything twice — which is the kind of redundancy that's really just cold feet 🧊🦶.

So I told it to take the folder over. It checked every byte was in, swapped my `Pictures` for a window into the `tale` folder, and set the originals aside in case I got cold feet again.

```sh
dacru adopt ~/Pictures
```

```text
Every byte of ~/Pictures verified.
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

Deletions never flowed the other way: what I deleted on the laptop, the box still had. Strange 🤔, but I was glad about it the day I accidentally deleted `rectifier5.json` and got it back 😄.

That was the day. Then it was night, and I did what anyone does when everything they own is on one small machine: I lay in bed and [asked it a question](chunk/sanuz_dafuf).
