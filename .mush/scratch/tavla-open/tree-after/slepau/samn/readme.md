# samn

samn is the antenna: an HTTP slepau that keeps the mesh's pen. It drives a
CC1101/nRF24 radio over SPI and `/dev/gpiochip0`, queues a command out to a
node and carries its answer back (`POST /command`, `POST /command/wait`),
serves the limb previews and the log reads (`GET /{key}`) and a `/stream` of
pings — all behind `only_supers`, because a radio command is a super's
business. The hardware half sits behind the crate's `radio` feature, off by
default (a family node has no radio, and the `samn` bin is skipped without
it), so `--features samn` is what pays for `linux-embedded-hal`'s subtree.
Its facts are the antenna's own — `NodeNamed`, `AddressIssued` and
`ScheduleSet` in a spine scoped `facts = "writer"`: the log never leaves the
box that owns the radio, and a fact reaching any other door is carried to
the writer, not folded. Materialization writes the `addresses` and
`node_ui_data` rows and restates `schedule.txt`; first boot is empty and
**stateless by design**, the old JSON blob is gone, and a node appears when
it checks in. What samn logs to sonnerie is a reading, never a fact.
