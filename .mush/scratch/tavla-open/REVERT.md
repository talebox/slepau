# Revert proofs — every new or changed cell fails on the unfixed rule

Each block is: revert the implementation piece by hand, run the one test file,
capture the failure, restore (`git checkout`-equivalent, verified by
`git diff --stat HEAD` = empty and `yarn test` = 2086/2086).
Run from the worktree root; `cd web && node --test <file>`.

## 1. `screens.test.js` — "a room's link lands on the room…" and
`"a held room is not an open one while the list is the screen"`

Reverted `lib/screens.js` to the trivial rules (`landing_screen` → `"list"`,
`room_on_screen` → `id ?? null`):

```
not ok 3 - a room's link lands on the room; the list is what a phone otherwise is
  name: 'AssertionError'
  expected: 'chat'
  actual: 'list'
not ok 4 - a held room is not an open one while the list is the screen
    + actual - expected
  name: 'AssertionError'
  expected: ~
  actual: 'babab_dabab'
# pass 9
# fail 2
```

## 2. `read.test.js` — "the scene marks the node it drew, never the box's newest node"

Reverted `App.svelte`'s three marking lines to `$current_id`:

```
not ok 3 - the scene marks the node it drew, never the box's newest node
  name: 'AssertionError'
# pass 7
# fail 1
```

## 3. `screens.test.js` — "a tap enters the chat; both backs land on the list"

Reverted `store/room.js::enter_chat` to the single unconditional
`history.pushState(chat_entry(history.state), …)` (no `replace` marking):

```
not ok 8 - a tap enters the chat; both backs land on the list
  name: 'AssertionError'
# pass 10
# fail 1
```

## After every revert

```
$ git status --short
?? .mush/scratch/tavla-open/
$ git diff --stat HEAD -- web/apps/tavla/store/room.js web/apps/tavla/App.svelte web/apps/tavla/lib/screens.js
(empty)
$ cd web && yarn test
# tests 2086
# pass 2086
# fail 0
```
