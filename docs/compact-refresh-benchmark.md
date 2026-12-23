# Compact catalog refresh comparison

Use one installed Archive per test process. Configure `P4KX_DATA_P4K` and an absolute,
private, writable `P4KX_CONSUMER_REFRESH_SCRATCH` directory. Run from the workspace
root. Set `TMP` and `TEMP` to private scratch too. Use the same binary for every plan.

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
- `rebuild` projects mining locations. `hit` omits this projection and models an
  already validated cache. Neither setting reads a consumer database.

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
