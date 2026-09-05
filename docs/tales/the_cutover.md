# The cutover -> nivid_barop

Because I hadn't let go yet. Every photo was in the box **AND** still in the laptop's own folders — the same small disk, twice — which is the kind of redundancy that's really just cold feet 🧊🦶.

So I let it take the folder over. It checked every byte was in, then swapped my `Pictures` for a window into the `tale` folder, and set the originals aside in case of cold feet again.

<details>
<summary>The terminal, if you're the type</summary>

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

</details>

For the folders that keep growing, it could keep watch on a timer, and new files flowed to the box by themselves.

<details>
<summary>The terminal, if you're the type</summary>

```sh
dacru watch ~/Pictures ~/Documents --every 60
```

</details>

Deletions never flowed: what I delete on the laptop, the box still has. Strange 🤔, but I was glad, because I had mistakenly deleted `rectifier5.json` and got it back later 😄.

That was the day. Then it was night, and I did what anyone does with everything on one small machine: I lay there and [asked it a question](chunk/sanuz_dafuf).
