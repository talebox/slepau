# zarci

zarci is the store's series: a store backend whose truth is a spine of facts
and whose folded state is a `Store`. The shop's life is expressed as events —
`Shipment`, `Stocked`, `Lost`, `Order`, `Cancel`, `Fullfilled` — appended as
a union that never refuses: two boxes that sold the same unit while parted
keep both sales, the running stock clamps at zero, and the units it could not
take are named in `Store::shortfall`. Products above them are a register per
id (LWW by `(counter, author, op_id)`, `ProductDel` a tombstone that beats
anything older, a newer `ProductSet` reviving it), and every mutation commits
its rows and its op to redb in one transaction (`src/store/spine.rs`). First
boot is empty — the old savefile ladder and its ignored `stock` key retire —
and the crate is **out of the default build**: `config/routes.toml` marks it
optional, `build node` skips it, and only `--features zarci` (with samn)
compiles it into the one binary.
