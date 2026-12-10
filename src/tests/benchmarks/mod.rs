//! Benchmarks: every case (a set of tunables) runs against every scenario (a test-data folder).
//!
//! Each test is named `tests::benchmarks::<case>::<scenario>`, e.g. `tests::benchmarks::r4_t128_c64_u32::t1gb_64mb`.
//! They are `#[ignore]`d, so pass `--ignored`, and `--test-threads=1` so they run one at a time.
//! Filters match any part of the name.
//!
//!   cargo test --release -- --ignored --test-threads=1 r4_t128_c64_u32::t1gb_64mb   # one test
//!   cargo test --release -- --ignored --test-threads=1 r4_t128_c64_u32              # one case, every scenario
//!   cargo test --release -- --ignored --test-threads=1 t1gb_64mb                    # one scenario, every case
//!   cargo test --release -- --ignored --list t1gb_                                  # see what a filter selects
//!   BENCH_ITERATIONS=3 cargo test --release -- --ignored --test-threads=1 ...       # repeat each test
//!
//! Each run adds a row to `data/bench_results.csv`. See README.md for the full guide.

mod results;
mod runner;

use runner::run_benchmark;

// ============================================================================
// Cases
// ============================================================================

/// The tunables of one benchmark. Field names match `Config`.
#[derive(Clone, Copy)]
struct Case {
    name: &'static str,
    data_read_size_mb: u64,
    reader_threads: usize,
    reader_channel_limit: usize,
    uploader_threads: usize,
    scanner_threads: usize,
    scanner_channel_limit: usize,
    max_memory_used_mb: usize,
    bandwidth_limit_mbps: u32,
}

/// Every case starts from these settings and lists only the ones it changes.
const BASE: Case = Case {
    name: "",
    data_read_size_mb: 4,
    reader_threads: 128,
    reader_channel_limit: 64,
    uploader_threads: 32,
    scanner_threads: 512,
    scanner_channel_limit: 1,
    max_memory_used_mb: 512, // same for every case
    bandwidth_limit_mbps: 100, // same for every case
};

/// A test-data folder to benchmark against.
#[derive(Clone, Copy)]
struct Scenario {
    name: &'static str,
    directory: &'static str,
}

/// Creates one test for every case x scenario pair: `mod <case> { fn <scenario>() }`.
macro_rules! benchmarks {
    (
        cases: { $( $case:ident { $($field:ident: $value:expr),* $(,)? } ),* $(,)? },
        scenarios: $scenarios:tt $(,)?
    ) => {
        $( benchmark_case!($case { $($field: $value),* } $scenarios); )*
    };
}

macro_rules! benchmark_case {
    ($case:ident { $($field:ident: $value:expr),* } { $($scenario:ident => $directory:expr),* $(,)? }) => {
        mod $case {
            use super::*;

            fn case() -> Case {
                Case { name: stringify!($case), $($field: $value,)* ..BASE }
            }

            $(
                #[test]
                #[ignore = "benchmark"]
                fn $scenario() {
                    run_benchmark(case(), Scenario { name: stringify!($scenario), directory: $directory });
                }
            )*
        }
    };
}

benchmarks! {
    cases: {
        // --- Reader / uploader grid (18 cases) -----------------------------------------
        // Name: r<read MB>_t<reader threads>_c<reader channel>_u<upload threads>
        // read [1, 4, 16] x reader threads [32, 128, 512] x channel [64] x uploads [32, 128]

        r1_t32_c64_u32      { data_read_size_mb: 1,  reader_threads: 32,  reader_channel_limit: 64,   uploader_threads: 32 },
        r1_t32_c64_u128     { data_read_size_mb: 1,  reader_threads: 32,  reader_channel_limit: 64,   uploader_threads: 128 },
        r1_t128_c64_u32     { data_read_size_mb: 1,  reader_threads: 128, reader_channel_limit: 64,   uploader_threads: 32 },
        r1_t128_c64_u128    { data_read_size_mb: 1,  reader_threads: 128, reader_channel_limit: 64,   uploader_threads: 128 },
        r1_t512_c64_u32     { data_read_size_mb: 1,  reader_threads: 512, reader_channel_limit: 64,   uploader_threads: 32 },
        r1_t512_c64_u128    { data_read_size_mb: 1,  reader_threads: 512, reader_channel_limit: 64,   uploader_threads: 128 },

        r4_t32_c64_u32      { data_read_size_mb: 4,  reader_threads: 32,  reader_channel_limit: 64,   uploader_threads: 32 },
        r4_t32_c64_u128     { data_read_size_mb: 4,  reader_threads: 32,  reader_channel_limit: 64,   uploader_threads: 128 },
        r4_t128_c64_u32     { data_read_size_mb: 4,  reader_threads: 128, reader_channel_limit: 64,   uploader_threads: 32 },
        r4_t128_c64_u128    { data_read_size_mb: 4,  reader_threads: 128, reader_channel_limit: 64,   uploader_threads: 128 },
        r4_t512_c64_u32     { data_read_size_mb: 4,  reader_threads: 512, reader_channel_limit: 64,   uploader_threads: 32 },
        r4_t512_c64_u128    { data_read_size_mb: 4,  reader_threads: 512, reader_channel_limit: 64,   uploader_threads: 128 },

        r16_t32_c64_u32     { data_read_size_mb: 16, reader_threads: 32,  reader_channel_limit: 64,   uploader_threads: 32 },
        r16_t32_c64_u128    { data_read_size_mb: 16, reader_threads: 32,  reader_channel_limit: 64,   uploader_threads: 128 },
        r16_t128_c64_u32    { data_read_size_mb: 16, reader_threads: 128, reader_channel_limit: 64,   uploader_threads: 32 },
        r16_t128_c64_u128   { data_read_size_mb: 16, reader_threads: 128, reader_channel_limit: 64,   uploader_threads: 128 },
        r16_t512_c64_u32    { data_read_size_mb: 16, reader_threads: 512, reader_channel_limit: 64,   uploader_threads: 32 },
        r16_t512_c64_u128   { data_read_size_mb: 16, reader_threads: 512, reader_channel_limit: 64,   uploader_threads: 128 },

        // --- Scanner (6 cases) ------------------------------------------------------------
        // Start from BASE (same as r4_t128_c64_u32, scanner threads 512, channel 1) and change one setting.
        // Compare them with r4_t128_c64_u32. The `_dirs` scenarios show the scanner best.

        st8    { scanner_threads: 8 },
        st32   { scanner_threads: 32 },
        st128  { scanner_threads: 128 },

        sc8    { scanner_channel_limit: 8 },
        sc64   { scanner_channel_limit: 64 },
        sc256  { scanner_channel_limit: 256 },
    },

    // Name: t<parent folder>_<file size>, plus t<parent folder>_all for the whole parent folder.
    // No name is part of another, so an exact name selects one scenario.
    // Paths are relative to the repo root (where cargo runs tests).
    scenarios: {
        // test-data/100MB
        t100mb_1mb   => "../../test-data/100MB/1MB",    // 100 files
        t100mb_2mb   => "../../test-data/100MB/2MB",    // 50 files
        t100mb_8mb   => "../../test-data/100MB/8MB",    // 13 files
        t100mb_32mb  => "../../test-data/100MB/32MB",   // 4 files
        t100mb_dirs  => "../../test-data/100MB/Dirs",   // 100,000 empty directories (scan only)
        t100mb_all   => "../../test-data/100MB",        // 167 files, 433 MB, 100,000 directories

        // test-data/512MB
        t512mb_1kb   => "../../test-data/512MB/1KB",    // 524,288 files
        t512mb_4kb   => "../../test-data/512MB/4KB",    // 131,072 files
        t512mb_16kb  => "../../test-data/512MB/16KB",   // 32,768 files
        t512mb_64kb  => "../../test-data/512MB/64KB",   // 8,192 files
        t512mb_256kb => "../../test-data/512MB/256KB",  // 2,048 files
        t512mb_1mb   => "../../test-data/512MB/1MB",    // 512 files
        t512mb_8mb   => "../../test-data/512MB/8MB",    // 64 files
        t512mb_32mb  => "../../test-data/512MB/32MB",   // 16 files
        t512mb_64mb  => "../../test-data/512MB/64MB",   // 8 files
        t512mb_dirs  => "../../test-data/512MB/Dirs",   // 1,000,000 empty directories (scan only)
        t512mb_all   => "../../test-data/512MB",        // ~700k files, 1M directories

        // test-data/1GB
        t1gb_32mb    => "../../test-data/1GB/32MB",     // 32 files
        t1gb_64mb    => "../../test-data/1GB/64MB",     // 16 files
        t1gb_128mb   => "../../test-data/1GB/128MB",    // 8 files
        t1gb_256mb   => "../../test-data/1GB/256MB",    // 4 files
        t1gb_all     => "../../test-data/1GB",          // 60 files, 4 GB

        // test-data/5GB
        t5gb_128mb   => "../../test-data/5GB/128MB",    // 40 files
        t5gb_256mb   => "../../test-data/5GB/256MB",    // 20 files
        t5gb_512mb   => "../../test-data/5GB/512MB",    // 10 files
        t5gb_1gb     => "../../test-data/5GB/1GB",      // 5 files
        t5gb_all     => "../../test-data/5GB",          // 75 files, 20 GB

        // test-data/Mixed: very many tiny files, so these are slow
        tmixed_4b    => "../../test-data/Mixed/4B",     // ~1.78M files
        tmixed_32b   => "../../test-data/Mixed/32B",
        tmixed_50b   => "../../test-data/Mixed/50B",
        tmixed_512b  => "../../test-data/Mixed/512B",
        tmixed_1kb   => "../../test-data/Mixed/1KB",    // 102,400 files
        tmixed_4kb   => "../../test-data/Mixed/4KB",
        tmixed_16kb  => "../../test-data/Mixed/16KB",   // 6,400 files
        tmixed_all   => "../../test-data/Mixed",

        // Left out (empty): test-data/10GB, test-data/Dirs, 1GB/Dirs, 512MB/"No Permission"
    },
}
