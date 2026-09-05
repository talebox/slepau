# Huh -> nivid_barop

`http://localhost:4000` on the phone, from the couch. Nothing to install. I'd cleared a whole evening for this and it was over in a minute, which annoyed me a little.

One page. Notes, where I typed *test*, then a shopping list, then noticed I keep lists in six apps and none of them talk. The library, empty: a timeline with no days on it, a shelf with no albums, waiting and not being subtle about it 👀. The log, already three lines long, all of them me, tonight.

That's the door for people, the one my sister would use. I live in a terminal, so I took the other one: a second, small download for people like me, and two lines later there was a folder on my laptop called `tale` with every note in it as a plain file.

<details>
<summary>The terminal, if you're the type</summary>

```sh
curl -LO https://talebox.example/get/dacru && chmod +x dacru

dacru login luka --node http://localhost:4000
dacru mount ~/tale
```

```text
Mounted at /home/luka/tale.
```

</details>

I opened the shopping list in `vim`, added *eggs*, and it was on the phone before I'd put it down.

Huh... lets [put it all in then](chunk/safij_vukid).
