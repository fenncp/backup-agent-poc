# backup-upload

Rust proof of concept for a high-throughput backup uploader. It scans a directory tree, reads each file in fixed-size chunks, and uploads the chunks to Azure Blob Storage SAS URLs.

## Running

```bash
cargo run --release
```

The program takes no command-line arguments. All settings are in `Config::new()` in `src/config.rs`:

| Setting | Meaning |
|---|---|
| `directory` | Folder to back up, relative to the crate root |
| `data_read_size_mb` | Chunk size for reads and uploads |
| `reader_threads` | Maximum concurrent scan tasks and file readers |
| `number_of_sas_urls` | How many SAS URLs from `sas_url_pool` the uploader cycles through |
| `bounded_channel_limit` | Capacity of the scanner's directory channel |

## Pipeline

1. **Scan** (`src/scanner.rs`): a parallel directory walk using `spawn_blocking` tasks, up to `reader_threads` at a time. It returns the list of files.
2. **Read + upload** (`src/reader.rs`, `src/uploader.rs`): one task per file, with at most `reader_threads` running at once. Each task reads the file in `data_read_size_mb` chunks and uploads every chunk, cycling round-robin through the SAS URLs.

Alternative scanners are in `src/experiments/`. To try one, change the `use ... as file_scanner;` alias in `src/main.rs`.

## Benchmarks

The benchmarks are tests in `src/tests.rs`. Each test runs one **case** (a read size and thread count) against one **scenario** (a test-data folder), and is named `tests::<case>::<scenario>`.

### Running

Benchmarks are marked as ignored, so a plain `cargo test` skips them. Always use `--release` and `--ignored`. Use `--test-threads=1` so they run one at a time in a fixed order.

Filters match any part of the test name. You can give several filters and any number of `--skip` options. Several filters select tests matching *any* of them. To require both a case and a scenario, write them as one filter, e.g. `r4_t128_c1024_u128::t1gb_`.

```bash
B="cargo test --release -- --ignored --test-threads=1"

$B                                    # everything (6912 tests: use rounds, see Cases)
$B r4_t128_c1024_u128                            # one case, every scenario
$B r4_ r8_                    # several cases
$B t1gb_                              # everything in test-data/1GB (subfolders + whole folder)
$B t1gb_all                           # only the whole test-data/1GB folder, every case
$B _all                               # every whole parent folder
$B _64mb                              # 64MB files in every parent folder
$B t1gb_64mb                          # one scenario, every case
$B r4_t128_c1024_u128::t1gb_                     # one case, everything in test-data/1GB
$B r4_t128_c1024_u128::t1gb_64mb                 # one case on one scenario
$B --skip _t32_ --skip t5gb_        # everything except some
cargo test --release -- --ignored --list t1gb_                         # preview what a filter selects
```

To repeat each selected test N times (one CSV row per run), set `BENCH_ITERATIONS=N`:

```bash
BENCH_ITERATIONS=3 cargo test --release -- --ignored --test-threads=1 r4_t128_c1024_u128::t1gb_64mb
```

To see a `[BENCH]` summary line for every run, add `--nocapture`. Otherwise the test runner only shows output for failed tests.

### Cases

Every combination of these values (256 cases), named `r<read MB>_t<threads>_c<channel>_u<uploads>` (e.g. `r4_t128_c1024_u128`):

| Setting | Values | Filter |
|---|---|---|
| Read size (MB) | 1, 4, 16, 32 | `r1_`, `r4_`, `r16_`, `r32_` |
| Reader threads | 16, 64, 128, 256 | `_t16_`, `_t64_`, `_t128_`, `_t256_` |
| Channel limit | 64, 256, 1024, 4096 | `_c64_`, `_c256_`, `_c1024_`, `_c4096_` |
| Upload clients | 64, 128, 256, 512 | `_u64:`, `_u128:`, `_u256:`, `_u512:` |

Running all 256 cases on all scenarios is too much. Run them in rounds:

1. All cases on two typical scenarios: `$B t100mb_all t1gb_all` (512 tests).
2. Sort `data/bench_results.csv` by `mb_per_sec` and keep the best 10–20 cases.
3. Run only those cases on all scenarios.

### Scenarios

The test data is expected at `../../test-data`, two levels above this repo. It has one parent folder per total size, with one subfolder per file size inside it.

Scenario names are `t<parent folder>_<file size>`. Each parent folder also gets a `t<parent folder>_all` scenario that runs all of its subfolders in one go.

| Parent folder | Scenarios (files) | Whole folder |
|---|---|---|
| `100MB` | `t100mb_1mb` (100), `t100mb_2mb` (50), `t100mb_8mb` (13), `t100mb_32mb` (4) | `t100mb_all`: 167 files, 433 MB |
| `512MB` | `t512mb_1mb` (512), `t512mb_8mb` (64), `t512mb_32mb` (16), `t512mb_64mb` (8) | `t512mb_all`: 600 files, 2 GB |
| `1GB` | `t1gb_32mb` (32), `t1gb_64mb` (16), `t1gb_128mb` (8), `t1gb_256mb` (4) | `t1gb_all`: 60 files, 4 GB |
| `5GB` | `t5gb_128mb` (40), `t5gb_256mb` (20), `t5gb_512mb` (10), `t5gb_1gb` (5) | `t5gb_all`: 75 files, 20 GB |

`10GB` is left out because it's empty.

To add or change a case or scenario, edit the `bench_matrix!` block at the bottom of `src/tests.rs`. Scenario names must not be contained in one another, so that a filter selects exactly one scenario.

### Results

Each run adds a row to `data/bench_results.csv`. Runs that fail are recorded too, with `status=error` and the error message. The `data/` folder isn't tracked by git.

| Column | Meaning |
|---|---|
| `timestamp` | Unix time the row was written |
| `case`, `read_size_mb`, `threads`, `channel_limit`, `upload_clients` | Case settings |
| `scenario` | Scenario name |
| `iteration` | Run number within `BENCH_ITERATIONS` |
| `status`, `error` | `ok` or `error`, and the error message |
| `files`, `total_bytes` | Size of the workload |
| `scan_secs` | Time to scan the directory tree |
| `read_upload_secs` | Time to read and upload all chunks |
| `total_secs` | Scan time plus read/upload time |
| `mb_per_sec`, `files_per_sec` | Read/upload throughput (scan time not included) |

If the CSV columns change in a future version, the existing file is renamed to `bench_results.old-<timestamp>.csv` so the two layouts don't get mixed.

### Interpreting results

- **File cache:** the OS keeps recently read files in memory. Later runs and later cases on the same scenario will probably read from memory, not disk. Every current dataset (20 GB at most) fits in this machine's 48 GB of RAM. Run several iterations and compare medians. On macOS, `sudo purge` between runs clears the cache.
- **Thread count with few files:** concurrency is per file. When a scenario has fewer files than the thread count (at 128 threads, every scenario except `t512mb_1mb`, `t512mb_all` and `t100mb_all`), adding more threads makes no difference.
