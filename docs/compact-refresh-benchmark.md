# Compact catalog refresh comparison

Use one installed Archive per test process. Configure `P4KX_DATA_P4K` and an absolute,
private, writable `P4KX_CONSUMER_REFRESH_SCRATCH` directory. Run from the workspace
root. Set `TMP` and `TEMP` to private scratch too. Use the same binary for every plan.
Leave `P4KX_COMPACT_PASS` unset for the receipt-only comparison.

```powershell
$env:RAYON_NUM_THREADS = '8'
$env:P4KX_COMPACT_ACCESS = 'configured'
$env:P4KX_COMPACT_MINING = 'rebuild'
$env:P4KX_COMPACT_PLAN = 'serial'
cargo test --locked --release -p p4kx-export --test real_archive -- --ignored --nocapture --test-threads 1 installed_compact_refresh
```

Set `P4KX_COMPACT_REFERENCE` to the final serial digest. Run the same command with
`P4KX_COMPACT_PLAN` set to `staged` and then `overlap`. A digest mismatch rejects
the receipt before publication. Compare the route digests to locate any divergence.
Run each plan in its own process. Capture process peaks on the test executable,
excluding compilation and the build driver.

Use a separate serial reference for each combination of access and mining state.

- `configured` reads the local Archive key through the test kit. `default` uses
  ordinary Archive opening. Coverage can differ even with similar row counts.
- `rebuild` projects mining locations. In the receipt-only comparison `hit` skips
  that projection. The publication passes below require cached mining data for `hit`.

The benchmark shares one parsed session and uses English text. Ships and Store
mappings, parts, manufacturer names, slots, contract summaries, location queries, mission
templates, scopes and standings feed a fixed-order receipt. It includes the template
location occurrences as well as the linked query rows. The reported union counts
distinct GUIDs. Coverage gaps and dependency flags are part of the compact observations.
Some borrowed SDK views use streamed debug formatting. Compare digests only within the
same build and toolchain. Treat the formatting cost as part of the benchmark.

The serial plan runs one branch at a time. Staging overlaps manufacturers and slot
resolution with contracts and location queries. Full overlap also runs the ship and
part branch and the mission, rank and optional mining branch alongside those two.
All plans use one slot window of 32 owners. The order of completion may vary.
The test writes a private digest receipt after checking the Archive again.

## Measure callback and publication costs

Use the same command and input settings as above. Start fresh for each access mode,
mining state, input and executable. Keep private scratch on the same volume for each pair.

1. Begin with `P4KX_COMPACT_PLAN=serial`, `P4KX_COMPACT_MINING=rebuild` and
   `P4KX_COMPACT_PASS=verify`. Set `P4KX_COMPACT_SEED=create` only if you intend to
   retain the private tables for the cache checks below. Record the value of
   `compact digest` as `P4KX_COMPACT_REFERENCE` and `compact generation` as
   `P4KX_COMPACT_GENERATION`. The two digests cover different observations.
   The serial `verify` rebuild ignores both reference variables. On a mining hit,
   serial `verify` checks only the generation and produces the hit receipt.
2. For `staged` or `overlap`, run `verify` for deferred completion and
   `verify-early` for early completion. Both compare the receipt and generation
   with the serial digests. For `serial`, only `verify-early` compares both.
   Require matching route digests, incomplete owners, slot
   occurrences and distinct location counts. The debug oracle retains coverage
   and source evidence. Verify each schedule before accepting its timings.
3. Keep the schedule fixed. Alternate `P4KX_COMPACT_PASS=deferred` and
   `P4KX_COMPACT_PASS=early` in separate processes. Both omit debug formatting and
   must reproduce the serial generation, including the ordered file sizes, row counts
   and hashes. Compare the `elapsedNs` values on the `compact generation` lines.

Each callback writes borrowed data as JSON into a buffered private file. The files
include ship identities and cargo, slugs, part entries, manufacturer names, ordered
slot trees, contract summaries, linked and template locations, ranks and selected
texts. A rebuild also writes mining definitions, providers, locations, resources
and public names. The files are test projections. Their row counts use the same
units as the receipt, so a logical row can span several JSON lines.

The deferred pass flushes, syncs and rereads all files in receipt order after the last
join. The early pass does the same work at each route's completion on its own branch.
Both validate the ordered generation, sync a temporary manifest, recheck the Archive
and cancellation, then publish the manifest in a fresh directory without overwriting
an existing target. Archive write protection applies to the scratch directory and
the files. The test removes its private directory unless it successfully retained
a seed. Cleanup checks the directory's identity and reports failures. During
panic unwinding the same check runs and a cleanup failure is reported to standard
error. If the directory has been replaced, the test leaves
both the moved directory and the replacement intact. A failure to bind the new
directory can leave an empty folder. Inspect private scratch after a failed
cleanup or interrupted run.

The test reports monotonic nanoseconds relative to refresh start. Use the refresh
critical path through publication and the query group critical path separately.
Route intervals include guarded output file creation (`create`) and callbacks.
Each callback span covers up to 32 ordered deliveries, from the first entry to
the last exit. Use `activeNs` to exclude gaps between deliveries. Validation,
debug formatting and hashing (`oracleNs`), and
buffered serialization have individual counters. The serialization bounds run
from the first write through the final write in that span. Mining reports the consumer work
on the returned snapshot in the same format. Join spans measure caller waits.
`flushSync`, `integrity`, `validate`, `manifest` and `publish` distinguish finalization
costs. Intervals can overlap. Record CPU and memory separately for the whole process.

## Measure a cached mining table and full reuse

Only a serial `verify` rebuild with `P4KX_COMPACT_SEED=create` retains game data.
Set `P4KX_COMPACT_SEED` to the printed `compact seed` name for subsequent processes.
Keep the same private scratch directory, Archive, access mode, executable and
`P4KX_COMPACT_GENERATION` from that rebuild. The name selects one generated child
of the scratch directory. Paths are rejected. The generation digest binds the
manifest's table order, hashes and slot counts to the Build branch, version,
change number and ID, Archive path and stamp, access mode, language and format
version. In configured mode the test verifies the local key against the Archive
before reading a seed. Failed or inconclusive verification stops the run. The
manifest and generation digest contain no key material. Remove the retained
directory after the measurements.

- For a mining hit, set `P4KX_COMPACT_MINING=hit`. Repeat the serial `verify` pass
  and use its receipt as `P4KX_COMPACT_REFERENCE` for this state. Then repeat steps
  2 and 3. The test validates the manifest, copies the mining file while checking
  its size and digest, and queries the other routes. The `cacheCopyAndValidate`
  span includes creation of the mining output file. Missing or corrupt mining data
  fails the run. Both complete outputs must match the original rebuild generation.
- For full reuse, run `installed_compact_generation_reuse` as the only ignored
  test in a fresh process. It opens the Archive, validates the manifest and reads
  and hashes every published file. It skips DataForge parsing, SDK projections
  and publication. Use `compact reuse`'s `elapsedNs` to measure this path. This
  excludes decoding the files into an application's data model.

## Consumer validation

Warm up before at least five alternating pairs on a quiet machine. Record cold runs
separately. Report elapsed time, CPU time, peak resident bytes and peak private commit.
An increase in RAM requires a faster result. Keep both peaks strictly below
2,000,000,000 bytes on every run for P4KX alone. Include the session, buffers, caches
and all concurrent P4KX work. Exclude memory owned by the calling application. The
isolated SDK benchmark includes the driver, giving a conservative upper bound for
this workload. Measure concurrent helpers together if present.

The receipt only checks SDK observations. An optional application run through the
final cache write can establish end-to-end latency and publication correctness.
Compare the ten ordered tables, flags, localization, source coverage and published
files. Confirm that failure, cancellation and Archive replacement preserve the last
good cache. Measure cache hits, rebuilds and repeated refreshes separately.
