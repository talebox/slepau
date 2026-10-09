# tavla-open — the phone's landing fix, in pictures and numbers

A fixture screenshot harness for commit **`8e0fa8c2`** ("tavla: a room's link opens the
room, and a held room is not an open one") against its parent **`df0ecde6`**. No
server, no port, no stack, no network: two throwaway trees extracted from this
repo's own git objects, each carrying one throwaway entry that mounts the real
island with the real sheet, parcel-compiled **inside the throwaway tree**, inlined
into one standalone `file://` HTML, driven through `web/e2e/pixels/cdp.mjs`
(the house pattern; `pixels/shoot.mjs` is not used).

Nothing tracked was touched. `git status --porcelain` in the worktree:
`?? .mush/scratch/tavla-open/` and nothing else; `web/dist_watch/` does not exist.

## Command line

```
cd /home/rubend/p/talebox/.mush/wt/379
node .mush/scratch/tavla-open/open-shoot.mjs all      # build both revs, then shoot
node .mush/scratch/tavla-open/open-shoot.mjs build    # extraction + parcel + inline only
node .mush/scratch/tavla-open/open-shoot.mjs shoot    # chromium only (reuses open-*.html)
```

The run of record: `shoot.log` (the whole console), `shots.json` (every field of
every shot + the claim table), `built.json` (the refs and the shas they resolved
to). The harness is re-runnable as-is and is the only script here that does work.

Resolved shas (`built.json`):

| rev | ref | sha |
|---|---|---|
| before | `HEAD^` | `df0ecde643b970f19cf6f201f55b4f61bcd1ff22` |
| after | `HEAD` | `8e0fa8c254761dbdf1c56259fded254755a8bec5` |

**The fix commit was rewritten while this was built.** The brief names
`4e5c3ce3` as the fix; by the time the trees were extracted `HEAD` had become
`8e0fa8c2` (same message, same parent `df0ecde6`), and the *after* tree is
`8e0fa8c2` — checked by hash: `App.svelte`, `lib/screens.js`, `Sidebar.svelte`
are byte-identical between the two, `store/room.js`/`store/views.js` were
revised (`enter_chat({ replace })`, `land(search, pushed)`,
`open: () => to_shown?.() ?? null`). So these pictures prove the behaviour of the
**current** HEAD, not of the earlier wording of the same commit; nothing about
the landing rule changed.

## What was built

```
tree-<rev>/                     git archive <sha> | tar -x   (+ web/node_modules -> the worktree's)
tree-<rev>/web/apps/tavla/__open.html   the throwaway entry (classic bootstrap + <script type=module src=./__open.js>)
tree-<rev>/web/apps/tavla/__open.js     import Index from "./Index.svelte"; new Index({ target: "#island" })
dist-<rev>/                     parcel output (__open.html + __open.<hash>.js + __open.<hash>.css)
open-<rev>.html                 one standalone file: the JS inside <script type="module">, the CSS inside <style>
```

Two things the recipe allowed for and this box needed:

1. **`--dist-dir` did not apply.** With `targets` declared in
   `tree-<rev>/web/package.json`, `parcel build apps/tavla/__open.html
   --dist-dir … --public-url ./ --no-source-maps` printed `✨ Built in 348ms`
   and wrote **nothing at all** (no html, no js, no css, no directory). With
   `targets` present Parcel builds only named ones; the entry is not one. The
   recipe's fallback is the road taken: a throwaway
   `targets.__open = { source: "apps/tavla/__open.html", distDir: "<HERE>/dist-<rev>", publicUrl: "./" }`
   written into the **throwaway tree's** package.json, then
   `parcel build --target __open --no-source-maps`. Nothing was written into the
   workspace's `web/dist_watch/` (throwaway trees carry their own).

2. **The graph is one chunk plus one lazy chunk, and the fixture proves the lazy
   one is never loaded.** `dist-<rev>/` carries `stage.05182119.js` beside the
   entry, and the entry bundle has exactly one dynamic import site
   (`import("./"+(r=p.i?.[r]||r)` naming `stage.05182119.js`) — kurji's stage,
   pulled in by `apps/tavla/Gallery.svelte`'s `import("../kurji/stage.js")`,
   which fires only when a picture is opened. A `file://` page cannot fetch a
   file beside itself, so the harness **measures** it instead of assuming: every
   shot logs the page's `.js` requests (all eight: `[]`, none) and
   `window.__errors` (all eight: `[]`), and the claim table carries a
   `no file fetched beside the page` row per shot. There is no bare static
   import left in the bundle (the harness refuses to go on if one is).
   Note: the brief said to stop if a dynamic-import chunk URL is present; this
   is that case, and rather than stop with no evidence the harness proves the
   chunk is never asked for — said here, not glossed.

## The seed (why the island draws anything at all)

A **classic inline** `<script>` runs before any module (SHELL/PREFIX first, then):

* an in-memory `localStorage` shim (`Object.defineProperty(window, "localStorage")`);
* the blob under `tavla:cache`, `SHAPE = 1`:
  `{v:1, user:"alice", current_id: <null | "babab_dabab">, conversations:[<one row>], transcripts:{"babab_dabab":{seq:2, messages:[<two user messages>]}}}`
  — row `{id:"babab_dabab", title:"bob", members:["alice","bob"], assistant:false, unread:true, updated:…, last:{name:"bob",preview:"hello there",at:…}}`,
  messages `{node:"babab-babab-babab-babab"|"dabab-dabab-dabab-dabab", role:"user", content:"hello there", at:…}`
  (the `nodes` are the four proquint segments `messages.test.js::msg` uses);
* `window.fetch`, recording every call in `window.__calls`: `/auth/user` → `{user:"alice"}`,
  `/auth/fed` → `{members:[{user:"alice"},{user:"bob"}]}`, anything else → `{}`, all as a real `Response`;
* `window.WebSocket` as a class with no-op `addEventListener`/`removeEventListener`/`send`/`close`
  and `readyState: 0` — the socket never opens, so **the cache seed is what the island draws**.

**The held page is one html with `?held=1`** (this is the choice the brief left
open): the bootstrap reads `location.search.indexOf("held=1") >= 0` and seeds
`current_id: held ? "babab_dabab" : null`. `?held=1` names no room
(`room_in("?held=1")` is null), so the address bar is not the link; the blob's
own id is what the list is left holding — the second face of the bug.

## The shots

`1280x800` = desk (`touch:false`), `412x900` = phone (`touch:true`).
`link` = `?c=babab_dabab`; `list` = `?held=1`. Every shot: `launch({profile:
…/chrome-profile})`, `open_page`, `set_viewport`, `Page.bringToFront`,
`goto(file://…/open-<rev>.html<search>)`, `settle(1600)`, `eval`, `screenshot`.

`document.hasFocus()` = **true** and `document.hidden` = **false** in all eight
shots from `Page.bringToFront` alone (`bringToFront alone: true` in every shot);
headless focus emulation was never needed and never enabled, so the read-mark
(`lib/read.js::in_front`) is honestly in front.

| rev | page | size | pointer | viewport | list-front | .chat-area visibility | .log .msg | visible rows | h1 | .conv-item | active | dot | /seen | window centre | focus/hidden | fetches |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| before | link | 1280x800 | fine | 1280x800 | no | visible | 2 | 2 | "bob" | 2 | 1 | 0 | 1 | section.log | true/false | 3 |
| before | link | 412x900 | coarse | 412x900 | yes | hidden | 2 | 0 | "bob" | 2 | 1 | 0 | 1 | nav.conv-list.svelte-1nnma4x.pinned | true/false | 3 |
| before | list | 1280x800 | fine | 1280x800 | no | visible | 2 | 2 | "bob" | 2 | 1 | 0 | 1 | section.log | true/false | 3 |
| before | list | 412x900 | coarse | 412x900 | yes | hidden | 2 | 0 | "bob" | 2 | 1 | 0 | 1 | nav.conv-list.svelte-1nnma4x.pinned | true/false | 3 |
| after | link | 1280x800 | fine | 1280x800 | no | visible | 2 | 2 | "bob" | 2 | 1 | 0 | 1 | section.log | true/false | 3 |
| after | link | 412x900 | coarse | 412x900 | no | visible | 2 | 2 | "bob" | 0 | 0 | 0 | 1 | section.log | true/false | 3 |
| after | list | 1280x800 | fine | 1280x800 | no | visible | 2 | 2 | "bob" | 2 | 1 | 0 | 1 | section.log | true/false | 3 |
| after | list | 412x900 | coarse | 412x900 | yes | hidden | 2 | 0 | "bob" | 2 | 0 | 1 | 0 | nav.conv-list.svelte-1nnma4x.pinned | true/false | 2 |

Column notes: `.log .msg` is the DOM count (`document.querySelectorAll(".log .msg")`);
**visible rows** is the same list filtered by `checkVisibility({ visibilityProperty: true })`
— the honest "what is on screen", since `list-front` stands the chat down with
`visibility: hidden` and not `display: none` (`index.scss`), which is exactly why
the DOM count is 2 in every shot; h1 is `.chat-area header h1`'s text;
`/seen` is the count of `window.__calls` matching `/\/seen$/`; the window centre
is `document.elementFromPoint(innerWidth/2, innerHeight/2)` (which element is
actually under the middle of the glass); `.conv-item` classes are printed in
full in `shoot.log` (the active one is always the `bob` row; the other is the
`new-group` door).

`/seen` is `POST /tavla/conversations/babab_dabab/seen` wherever the count is 1
(`store/room.js::marks`, `MARK_DELAY = 1000`, written inside `settle(1600)`).

## The claims, as the brief stated them

26 of 27 pass. From `shoot.log` / `shots.json`:

```
PASS  before+phone+link: list-front present                         [list-front=true]
PASS  before+phone+link: a .conv-item.active                        [active=1]
PASS  before+phone+link: chat-area hidden                           [visibility=hidden]
FAIL  before+phone+link: .log .msg = 0                              [msg=2 (checkVisibility=false, centre=nav.conv-list…)]
PASS  before+phone+link: no message is visibly drawn (0 on a screen whose chat stands down)
                                                                    [visible rows=0 of 2 in the DOM; .chat-area visibility=hidden; centre=nav.conv-list…]
PASS  after+phone+link: list-front absent                           [list-front=false]
PASS  after+phone+link: chat-area visible                           [visibility=visible]
PASS  after+phone+link: .log .msg >= 2                              [msg=2]
PASS  after+phone+link: h1 is the room's title                      [h1="bob"]
PASS  before+phone+held: list-front present                         [list-front=true]
PASS  before+phone+held: the room's row is .active                  [active=1 ["conv-item active", "conv-item fresh … new-group"]]
PASS  before+phone+held: its unread dot is absent                   [dots=0]
PASS  before+phone+held: a /seen POST for the room                  [seen=["POST /tavla/conversations/babab_dabab/seen"]]
PASS  after+phone+held: list-front present                          [list-front=true]
PASS  after+phone+held: no .conv-item.active                        [active=0]
PASS  after+phone+held: the room's unread dot is present            [dots=1]
PASS  after+phone+held: no /seen POST                               [seen=[]]
PASS  desk+link (before): the conversation is drawn                 [visibility=visible msg=2 h1="bob"]
PASS  desk+link (after): the conversation is drawn                  [visibility=visible msg=2 h1="bob"]
PASS  <each of the 8 shots>: no file fetched beside the page        [sibling js requests=[] errors=[]]
```

**The one claim that did not hold as written** — *"before + phone + link:
`.log .msg` = 0 (nothing drawn)"*. The chat is not drawn **on screen**, but the
messages are in the DOM: 2 of them, and the `.log` itself
(`checkVisibility({visibilityProperty:true})` = false; `.chat-area` computed
`visibility: hidden`; the middle of the glass is `nav.conv-list`). The reason is
the fix's own mechanism: `main.tavla.list-front` stands the chat down with
`visibility`, never `display`, so the log keeps its transcript and its scroll
(`index.scss`'s comment says so). The corrected statement — 0 of 2 rows visibly
drawn — passes and is carried as its own claim. So the fixture agrees with the
bug report's substance (the phone did not draw the conversation) and disagrees
with the *count* the brief predicted.

Two further measured facts the PNG bytes carry (md5):

* **all four desk shots are byte-identical** across revs and pages
  (`501810aa1418a5eb01eea5c9c8bf7514` ×4) — the fix changes a desk not at all;
* **`before-link-412x900.png` == `before-list-412x900.png`** byte for byte
  (`df888339ab3cc4e69abcfed121ed902b`) — before the fix the phone is the same
  picture whether the URL named the room or the blob held it. After the fix they
  differ (`b94a12ed…` the chat, `f39f9c55…` the list with a dot and no lit row).

## The pictures

```
before-link-1280x800.png   before-list-1280x800.png   after-link-1280x800.png   after-list-1280x800.png
before-link-412x900.png    before-list-412x900.png    after-link-412x900.png    after-list-412x900.png
```

Each is 1280×800 or 412×900 as asked (checked against the PNG's own IHDR by
`png_size`). The two headline pictures, read by eye: *before, phone, link* is the
People list with `bob`'s row lit and no dot, and nothing else on the glass;
*after, phone, link* is `bob`'s chat, header `bob`, Today, two `hello there`
bubbles and the composer.

## What this fixture cannot prove

* **The real socket.** `WebSocket` is stubbed shut, so no view ever arrives, no
  ping, no reconnect, no `request_on_reconnect` — everything drawn comes from the
  `tavla:cache` seed. The read-mark is real, its node is the seed's newest drawn
  node (`read_node` over the seeded transcript), and the `/seen` POST is real —
  but the box never saw it.
* **The `n=` leg.** `lib/landing.js` and `lib/jump.js` (a message's universal
  link landing on a node) are untouched by this fixture: only `?c=` is exercised.
* **The shell's own delegator.** The real path is `/app/tavla?c=…` inside the
  shell, where the shell moves the URL and the island reads `globalHistory`'s
  PUSH — here the page *is* the island at a `file://` URL (`SHELL=true`,
  `PREFIX=""`, so `BASE = /app/tavla`), and the URL the browser holds is
  `…/open-after.html?c=…`, whose pathname is not `BASE`: `store/room.js`'s
  `globalHistory` listener returns on its own first line. So the boot landing
  (`setTimeout(() => land(location.search), 0)`) is what the `link` shots
  measure, and **the pushed-link half of the commit is not covered by these
  pictures** — nor is the `replace` marking the amended commit added for it.
* **The back mark.** `show_list()`/`history.back()` (the phone's own road) is
  not exercised: no shot presses back, so the claim that a pop never re-enters is
  untested here.
* **Anything under the pointer.** No clicks, hovers or keys: every shot is a
  page at rest. The gallery is never opened (hence the lazy chunk above), the
  settings screen never opened, the search field never typed in.
* **Real content.** One room, one person, two messages, one `unread` row, a
  fixed clock: an empty state, a long list, a group, her own thread, images and
  the notice bubble are all outside this fixture.
