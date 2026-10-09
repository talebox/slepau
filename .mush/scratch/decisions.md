# Decisions

## 2026-10-09 — a pair's row is the other person (mush #421)

**Rule.** A room with exactly one other person is named by that person, whatever
`metrics.title` holds. The web already rules this way (`web/apps/tavla/lib/rooms.js::row_title`,
the owner's ruling of 2026-09-28); the box's viewer-aware row did not, so a phone
bubble wore the name the *other* side's box had minted — `rubend` over the room
Rubend knows as `milo`.

**Home.** `slepau/tavla/src/conversation/view.rs::row_title`, called in the
`summary(...)` path where `member` (the viewer) is already in scope. It names the
room by the one member besides `member`; everybody else keeps `view::title`
unchanged — a group its stored name or first line, the box's own thread its name,
a room with nobody else its first line. `Summary::named` still reports the stored
title, and the stored title is left in place: a group still shows it.

**Cell + revert proof.** `view.rs::a_pair_viewer_never_sees_their_own_name` reads
one rubend↔milo room from each side and asserts each sees the other; alongside it,
`a_pair_is_named_by_the_other_person_even_when_a_title_was_stored` pins that a
stored `TitleSet` ("rubend", minted from Milo's side) does not reach the row,
`a_group_keeps_its_stored_name` pins the group against the pair rule, and
`a_group_nobody_named_keeps_its_first_line` + `the_boxs_own_thread_keeps_its_name`
pin the untouched `view::title` paths. Reverting `title: row_title(...)` to
`title: title(tree)` fails the first two.

**Not fixed until he deploys.** The owner runs an Oct 8 build and deploys himself:
the phone keeps showing the old name until the next release lands. No deploy, no
publish, no live surface touched.
