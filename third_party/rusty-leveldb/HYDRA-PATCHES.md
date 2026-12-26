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

## Files reach the disk before they are relied on

Nothing called `fsync`: `flush()` only empties Rust's buffer. A compaction
wrote new tables, pointed the manifest at them and deleted the old ones, so a
power cut shortly after could leave zero-filled tables and no older copy.
`Env::sync` now runs on every new table, on the manifest after each edit, and
on the temporary `CURRENT` file before its rename; on Unix the folder is synced
after a rename. Ordinary writes to the log are still not synced, so a power cut
can lose the most recent ones.

## Damaged files are reported, and can be repaired

`Footer::decode` asserted the magic number. A zero-filled table panicked while
Hydra held the database lock, and every later call failed as "poisoned". Bad
footers and tables that are too short are now `Corruption` errors. Filter
blocks have their checksum verified, and a table with a bad one is read without
a filter. A `CURRENT` file that is garbled, or missing next to existing tables
or logs, is also `Corruption`, and so is any damage in the manifest.

`DB::open` reads every block of every live table before it deletes or compacts
anything, and returns `Corruption` if one is damaged. If one cannot be read for
another reason, the open goes on but deletes and compacts nothing. A compaction
counts the entries of its input tables and fails unless it reads them all; it
used to skip unreadable blocks and tables and delete the files. A failed
compaction is logged and no longer fails the write that started it.

When the manifest cannot be written, the next edit starts a new one, and the
memtable being flushed is kept for the next attempt instead of being dropped.
Its table is reused for that attempt: the failed edit may have reached the disk
and list it.

A log with a damaged tail was read up to the damage and then appended to, so
everything written after it was lost at the next start. `LogReader` now reports
cut-off records, and recovery skips to the next 32 KiB block and no longer
reuses such a log. Read errors other than damage are returned by `DB::open`.

`DB::repair` collects the newest version of each key from the readable blocks
and logs, writes them as one table with a new manifest, and switches `CURRENT`
to it last. It reads tables the manifest no longer lists too, because they can
hold the only intact copy of a damaged one. An entry whose deletion was lost
comes back.

## Tests and benchmarks

Hydra keeps no tests. Every `#[cfg(test)]` module, `src/test_util.rs`,
the benchmarks in `src/benches/` and the `bencher` and `time-test`
dev-dependencies were removed. `Cargo.toml.orig` is upstream's manifest as
published and still lists them.

## Dropping this copy

Remove this folder, the `exclude` entry and the `rusty-leveldb` line in
`[patch.crates-io]` once a rusty-leveldb release fixes `SnapshotList` and
`Version::get`.

## The block cache is limited by bytes

The cache held `block_cache_capacity_bytes / block_size` blocks whatever their
size. A block holds at least one whole value, and Hydra stores values of
hundreds of kilobytes, so 1024 blocks could keep far more than the 4 MB asked
for. `Cache::insert_charged` counts each block's bytes against the capacity,
and a block larger than a sixteenth of it isn't cached. The table cache still
counts tables.
