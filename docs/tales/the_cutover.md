# The cutover -> nivid_barop

Because I hadn't let go yet. Every photo was on the box *and* on the laptop's small disk, which is the kind of redundancy that's really just cold feet.

```sh
dacru adopt ~/Pictures
```

```text
Every byte of ~/Pictures verified on your box.
Swapped for a window into the mount — the originals wait in your trash.
```

```sh
dacru trash                     # what adopt set aside
dacru adopt ~/Pictures --undo   # cold feet? everything back
```

I did not use the second one. I did check it existed.

For the folders that keep growing:

```sh
dacru watch ~/Pictures ~/Documents --every 60
```

New files flowed to the box on a timer. Deletions never did — a mistake on the laptop stayed a mistake on the laptop, which is more than I can say for the cloud.

```sh
dacru status
```

```text
Signed in to http://localhost:4000. 214 notes cached at /home/luka/.local/share/dacru.
Watching 2 folders — last sync 40s ago, 12 files today.
```

That was the day. Then it was night, and I did what anyone does with twenty years on one small machine: I lay there and [asked it a question](chunk/sanuz_dafuf).
