# Hydra patches to rusty-leveldb 4.0.2

Base: rusty-leveldb 4.0.2 from crates.io, unchanged except for what is listed
here. The root `Cargo.toml` points `[patch.crates-io]` at this folder and
excludes it from the workspace.

## src/snapshot.rs

`SnapshotList` kept a cached `oldest` handle that was set by the first
snapshot and never reset, so `empty()` was false for the rest of the session
once any snapshot had been taken. `oldest()` and `newest()` also folded over
the map keys (snapshot handle ids) instead of the values (sequence numbers).

Every iterator takes a snapshot, so after the first scan in a session,
compaction kept every shadowed value and tombstone: a database that Hydra
rewrites constantly grew to dozens of times its live data.

The patch removes the `oldest` field. `oldest()` and `newest()` take the
minimum and maximum of the map values, and `empty()` is `map.is_empty()`.

## src/db_impl.rs

`start_compaction` logged a failure of `do_compaction_work`, deleted the
partial outputs, and then still called `install_compaction_results`. That
applied the input-file deletions with no output files, dropping the data in
the compacted range. It now returns the error right after the cleanup, so the
version set is left untouched.

`compact_range` kept one `ifrom` across levels, so each level started from the
largest key of the last file compacted in the level above and skipped every
file before it. `ifrom` is now reset to the requested start key for each level.

## src/version.rs

`Version::get` asks each table that may hold the key for its first entry at or
after it, which can belong to the next user key. It checked the user key only
for a value: a deletion of any key ended the search with "not found". So a
table in a higher level whose range covered the key, without holding it, hid
the value stored in a deeper level whenever its next entry was a tombstone.
The iterator still saw the value, so only point reads lost it.

In Hydra this hid `localStorage/userDetails` behind a deleted
`pending-achievement-sync` key: the leaderboards page had no viewer and kept
its placeholders forever. An entry now ends the search only when its user key
is the one asked for, as in LevelDB's `Version::Get`.

## Tests and benchmarks

Hydra keeps no tests. Every `#[cfg(test)]` module, `src/test_util.rs`,
the benchmarks in `src/benches/` and the `bencher` and `time-test`
dev-dependencies were removed. `Cargo.toml.orig` is upstream's manifest as
published and still lists them.

## Dropping this copy

Remove this folder, the `exclude` entry and the `rusty-leveldb` line in
`[patch.crates-io]` once a rusty-leveldb release fixes `SnapshotList` and
`Version::get`.
