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
| `scanner_threads` | Maximum concurrent directory scans |
| `scanner_channel_limit` | Capacity of the scanner's directory channel |
| `files_channel_limit` | Capacity of the channel between the scanner and the readers |
| `data_read_size_mb` | Chunk size for reads and uploads |
| `reader_threads` | Maximum files read at once |
| `reader_channel_limit` | Capacity of the channel between the readers and the processor |
| `processed_channel_limit` | Capacity of the channel between the processor and the uploaders |
| `uploader_threads` | Maximum concurrent uploads (and idle HTTP connections kept) |
| `max_memory_used_mb` | Limit on chunk memory held by readers, the channel and uploads |
| `bandwidth_limit_mbps` | Upload speed cap in megabits per second |

## Pipeline

Four stages run at the same time, joined by bounded channels (`run_pipeline` in `src/main.rs`). Each stage ends when the channel before it closes.

1. **Scan** (`src/scanner.rs`): a parallel directory walk using `spawn_blocking` tasks, up to `scanner_threads` at a time. It sends each file to the readers as it is found.
2. **Read** (`src/reader.rs`): one task per file, with at most `reader_threads` running at once. Each task reads the file in `data_read_size_mb` chunks, within the memory limit, and sends them on.
3. **Process** (`src/main.rs`): does nothing yet. It passes each chunk on.
4. **Upload** (`src/uploader.rs`): one task per chunk, with at most `uploader_threads` running at once. Each uploads to a random SAS URL, within the bandwidth cap.

## Benchmarks

The benchmarks are tests in `src/tests/benchmarks/`. Each test runs one **case** (a set of tunables) against one **scenario** (a test-data folder), and is named `tests::benchmarks::<case>::<scenario>`.

### Running

Benchmarks are marked as ignored, so a plain `cargo test` skips them. Always use `--release` and `--ignored`. Use `--test-threads=1` so they run one at a time in a fixed order.

Filters match any part of the test name. You can give several filters and any number of `--skip` options. Several filters select tests matching *any* of them. To require both a case and a scenario, write them as one filter, e.g. `r4_t128_c64_u32::t1gb_`.

```bash
B="cargo test --release -- --ignored --test-threads=1"

$B                                    # everything (840 tests: use rounds, see Cases)
$B r4_t128_c64_u32                            # one case, every scenario
$B r4_ r8_                    # several cases
$B t1gb_                              # everything in test-data/1GB (subfolders + whole folder)
$B t1gb_all                           # only the whole test-data/1GB folder, every case
$B _all                               # every whole parent folder
$B _64mb                              # 64MB files in every parent folder
$B t1gb_64mb                          # one scenario, every case
$B r4_t128_c64_u32::t1gb_                     # one case, everything in test-data/1GB
$B r4_t128_c64_u32::t1gb_64mb                 # one case on one scenario
$B --skip _t32_ --skip t5gb_        # everything except some
cargo test --release -- --ignored --list t1gb_                         # preview what a filter selects
```

To repeat each selected test N times (one CSV row per run), set `BENCH_ITERATIONS=N`:

```bash
BENCH_ITERATIONS=3 cargo test --release -- --ignored --test-threads=1 r4_t128_c64_u32::t1gb_64mb
```

To see a `[BENCH]` summary line for every run, add `--nocapture`. Otherwise the test runner only shows output for failed tests.

### Cases

There are 24 cases in two groups. Every case starts from `BASE` in `src/tests/benchmarks/mod.rs` (read 4 MB, reader threads 128, reader channel 64, upload threads 32, scanner threads 512, scanner channel 1) and lists only the settings it changes. Memory is fixed at 512 MB and bandwidth at 100 Mbps for every case.

**1. Reader/uploader grid (18 cases):** every combination of these values, named `r<read MB>_t<threads>_c<channel>_u<uploads>` (e.g. `r4_t128_c64_u32`):

| Setting | Values | Filter |
|---|---|---|
| Read size (MB) | 1, 4, 16 | `r1_`, `r4_`, `r16_` |
| Reader threads | 32, 128, 512 | `_t32_`, `_t128_`, `_t512_` |
| Reader channel limit | 64 | `_c64_` |
| Upload threads | 32, 128 | `_u32:`, `_u128:` |

**2. Scanner cases (6 cases):** each starts from `BASE` and changes one scanner setting. Compare them with `r4_t128_c64_u32`, which is `BASE` itself (scanner threads 512, channel 1).

| Setting | Cases (value) | Filter |
|---|---|---|
| Scanner threads | `st8`, `st32`, `st128` | `st32::` |
| Scanner channel limit | `sc8`, `sc64`, `sc256` | `sc64::` |

Running all cases on all scenarios is too much. Run them in rounds:

1. All grid cases on two typical scenarios: `$B t100mb_all t1gb_all`.
2. Sort `data/bench_results.csv` by `mbps` and keep the best 10–20 cases.
3. Run only those cases on all scenarios.

The scanner tunables (`st*`, `sc*`) mostly affect scan time. Use the `Dirs` scenarios for them, e.g. `$B st8:: sc8:: r4_t128_c64_u32:: _dirs`.

### Scenarios

The test data is expected at `../../test-data`, two levels above this repo. It has one parent folder per total size, with one subfolder per file size inside it.

Scenario names are `t<parent folder>_<file size>`. Each parent folder also gets a `t<parent folder>_all` scenario that runs all of its subfolders in one go.

| Parent folder | Scenarios (files) | Whole folder |
|---|---|---|
| `100MB` | `t100mb_1mb` (100), `t100mb_2mb` (50), `t100mb_8mb` (13), `t100mb_32mb` (4), `t100mb_dirs` (100,000 empty directories) | `t100mb_all`: 167 files, 433 MB |
| `512MB` | `t512mb_1kb` (524,288), `_4kb` (131,072), `_16kb` (32,768), `_64kb` (8,192), `_256kb` (2,048), `_1mb` (512), `_8mb` (64), `_32mb` (16), `_64mb` (8), `t512mb_dirs` (1,000,000 empty directories) | `t512mb_all` |
| `1GB` | `t1gb_32mb` (32), `t1gb_64mb` (16), `t1gb_128mb` (8), `t1gb_256mb` (4) | `t1gb_all`: 60 files, 4 GB |
| `5GB` | `t5gb_128mb` (40), `t5gb_256mb` (20), `t5gb_512mb` (10), `t5gb_1gb` (5) | `t5gb_all`: 75 files, 20 GB |
| `Mixed` | `tmixed_4b`, `_32b`, `_50b`, `_512b`, `_1kb`, `_4kb`, `_16kb`: very many tiny files (`4B` has about 1.78 million) | `tmixed_all` |

The `Dirs` scenarios have no files, so only the scan is measured (the read/upload time is 0). The `Mixed` scenarios send one request per file, so they are slow and send a lot of requests. `10GB`, the top-level `Dirs`, `1GB/Dirs` and `512MB/"No Permission"` are left out because they're empty.

To add or change a case or scenario, edit the `benchmarks!` block in `src/tests/benchmarks/mod.rs`. Scenario names must not be contained in one another, so that a filter selects exactly one scenario.

### Results

Each run adds a row to `data/bench_results.csv`. Runs that fail are recorded too, with `status=error` and the error message. The `data/` folder isn't tracked by git.

| Column | Meaning |
|---|---|
| `timestamp` | Unix time the row was written |
| `case`, `data_read_size_mb`, `reader_threads`, `reader_channel_limit`, `uploader_threads`, `scanner_threads`, `scanner_channel_limit`, `max_memory_used_mb`, `bandwidth_limit_mbps` | Case name and settings (same names as `Config`) |
| `scenario` | Scenario name |
| `iteration` | Run number within `BENCH_ITERATIONS` |
| `status`, `error` | `ok` or `error`, and the error message |
| `files`, `total_bytes` | Size of the workload |
| `total_secs` | Time for the whole pipeline (scan, read and upload overlap) |
| `mbps`, `files_per_sec` | Throughput in megabits per second, and files per second |

If the CSV columns change in a future version, the existing file is renamed to `bench_results.old-<timestamp>.csv` so the two layouts don't get mixed.

### Interpreting results

- **File cache:** the OS keeps recently read files in memory. Later runs and later cases on the same scenario will probably read from memory, not disk. Every current dataset (20 GB at most) fits in this machine's 48 GB of RAM. Run several iterations and compare medians. On macOS, `sudo purge` between runs clears the cache.
- **Thread count with few files:** concurrency is per file. When a scenario has fewer files than the thread count (at 128 threads, any scenario with fewer than 128 files), adding more threads makes no difference.
