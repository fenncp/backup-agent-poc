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

Filters match any part of the test name. You can give several filters and any number of `--skip` options.

```bash
B="cargo test --release -- --ignored --test-threads=1"

$B                                    # everything (288 tests: takes days)
$B case_04                            # one case, every scenario
$B case_01 case_04                    # several cases
$B flat_10mb                          # one scenario, every case
$B mixed_1kb                          # all 12 mixed_1kb tests
$B case_04::flat_10mb                 # one case on one scenario
$B flat_ --skip flat_10gb             # all flat_* scenarios except 10GB
$B --skip case_10 --skip mixed_all    # everything except some
cargo test --release -- --ignored --exact tests::case_04::flat_10mb   # exactly one test
cargo test --release -- --ignored --list case_04 --skip mixed         # preview what a filter selects
```

To repeat each selected test N times (one CSV row per run), set `BENCH_ITERATIONS=N`:

```bash
BENCH_ITERATIONS=3 cargo test --release -- --ignored --test-threads=1 case_04::flat_10mb
```

To see a `[BENCH]` summary line for every run, add `--nocapture`. Otherwise the test runner only shows output for failed tests.

### Cases

| Case | Read size | Threads |
|---|---|---|
| case_01 | 16 MB | 128 |
| case_02 | 8 MB | 128 |
| case_03 | 4 MB | 128 |
| case_04 | 16 MB | 64 |
| case_05 | 8 MB | 64 |
| case_06 | 4 MB | 64 |
| case_07 | 16 MB | 256 |
| case_08 | 8 MB | 256 |
| case_09 | 4 MB | 256 |
| case_10 | 16 MB | 32 |
| case_11 | 8 MB | 32 |
| case_12 | 4 MB | 32 |

### Scenarios

The test data is expected at `../../test-data`, two levels above this repo.

| Scenario | Folder | Files | Size |
|---|---|---|---|
| flat_4kb | `4KB` | 500,000 | 3.5 GB |
| flat_10mb | `10MB` | 1,000 | 9.8 GB |
| flat_1gb | `1GB` | 16 | 16 GB |
| flat_10gb | `10GB` | 16 | 160 GB |
| mixed_1kb | `Mixed/1KB` | 1,000,000 | 3.8 GB |
| mixed_2kb | `Mixed/2KB` | 15,000 | 59 MB |
| mixed_3kb … mixed_13kb | `Mixed/3KB` … `Mixed/13KB` | 15 each | < 1 MB each |
| mixed_32kb | `Mixed/32KB` | 15 | 520 KB |
| mixed_4kb | `Mixed/4KB` | 1,500,000 | 11 GB |
| mixed_512kb | `Mixed/512KB` | 12,345 | 6.1 GB |
| mixed_8mb | `Mixed/8MB` | 5,000 | 39 GB |
| mixed_24mb | `Mixed/24MB` | 5,000 | 117 GB |
| mixed_32mb | `Mixed/32MB` | 500 | 16 GB |
| mixed_64mb | `Mixed/64MB` | 100 | 6.3 GB |
| mixed_all | `Mixed` (whole tree) | ~2,538,000 | 199 GB |

`Mixed/15GB` is left out because it's empty. `flat_4kb`, `mixed_1kb`, `mixed_4kb` and `mixed_all` have hundreds of thousands to millions of files and take much longer than the rest. Skip them unless you need them.

To add or change a case or scenario, edit the `bench_matrix!` block at the bottom of `src/tests.rs`. Scenario names must not be contained in one another, so that a filter selects exactly one scenario.

### Results

Each run adds a row to `data/bench_results.csv`. Runs that fail are recorded too, with `status=error` and the error message. The `data/` folder isn't tracked by git.

| Column | Meaning |
|---|---|
| `timestamp` | Unix time the row was written |
| `case`, `read_size_mb`, `threads` | Case settings |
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

- **File cache:** the OS keeps recently read files in memory. Later runs and later cases on the same scenario will probably read from memory, not disk. Only datasets larger than RAM (such as `flat_10gb`) can't be fully cached. Run several iterations and compare medians. On macOS, `sudo purge` between runs clears the cache.
- **Thread count with few files:** concurrency is per file. When a scenario has fewer files than the thread count (`flat_1gb`, `flat_10gb`, `mixed_64mb` at 128+ threads), adding more threads makes no difference.
