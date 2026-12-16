// Configs
pub struct Config {
    // Runtime tunables
    // Scanner
    pub scanner_threads: usize,
    pub scanner_channel_limit: usize,
    pub scanner_to_reader_channel_limit: usize,

    // Reader
    pub chunk_read_size_kb: u64,
    pub reader_threads: usize,
    pub reader_to_uploader_channel_limit: usize,
    pub tokio_fs_reader: bool,

    // Uploader
    pub uploader_threads: usize,
    pub upload_enabled: bool,
    pub batch_uploads: bool,
    pub bag_size_kb: u64,

    pub max_memory_used_mb: usize,
    pub bandwidth_limit_mbps: u32,

    // Output
    pub brief_stats: bool,

    // Hardcoded configuration
    pub directory: &'static str,
    pub sas_url_pool: &'static [&'static str],
}

impl Config {
    pub fn new() -> Self {
        Self {
            // Directories scanned at the same time. 16-32 is the fastest (100,001 directories: 1.16-1.18 s).
            // 8 is about 10% slower, 64 is no faster. 1 is 2.5-3x slower.
            // File size does not matter, only the number of directories.
            scanner_threads: 16,
            // Subdirectories waiting for the scan loop. Range 8-256, all about the same.
            // 1-2 is up to 13% slower on huge trees. File size does not matter.
            scanner_channel_limit: 4,
            // Files waiting for a reader. With uploads on, no measured effect, so 256 is a safe middle.
            // With uploads off, 1-4 read 1KB files faster (1.8 s, 256: 3.1 s), like fewer reader_threads.
            scanner_to_reader_channel_limit: 4,

            // Size of one chunk, which is one upload request. 128 KB-8 MB is within 10% on big files,
            // 256-512 KB is the fastest (32MB files: 10.8 s, 2 MB: 11.1 s, 8 MB: 11.8 s).
            // Below 128 KB it is much slower, because each chunk is one request (64 KB: 14.2 s, 1 KB: 74.5 s).
            // Files smaller than a chunk are not affected, so file size only matters for big files.
            chunk_read_size_kb: 32768,  // 32 MB
            // Files read at the same time. 16 reads small files the fastest (1KB files, uploads off: 1.25 s,
            // 64: 3.07 s, 128-256: 3.7 s). 1 is 4x slower. Big files are read in a few ms with any value.
            // With uploads on, the reader is not the bottleneck, so this changes the total time very little.
            reader_threads: 400,
            // Chunks waiting for an uploader. Range 1-1024, no effect on speed (1KB files, uploads on: 57.7-60.6 s).
            // The uploader is much slower than the reader, so the channel is always full.
            // 1,000,000 is 28-53% slower for small files: the readers run too far ahead and hold too much memory.
            reader_to_uploader_channel_limit: 4,
            // false: the reader uses std::fs inside spawn_blocking (reader.rs). true: tokio::fs (reader_tokio.rs).
            tokio_fs_reader: true,
            // Uploads at the same time. With batch uploads, 16-128 fill the link (about 99 Mbps, 1KB and 16KB files:
            // 8.5-8.6 s); 4 is about 7% slower, 1 is 2.5x slower. 64 leaves room for a faster link or no batching.
            // Big files need few: 32MB files fill the link with 4, 2MB files with 8.
            // Without batching, small files need many (1KB: 65 s with 64, 21 s with 256; 16KB: best at 128),
            // but 128-256 lost chunks to connection errors in 3 of 6 runs with 1KB files.
            uploader_threads: 32,
            // false: chunks are not sent and count as uploaded right away. For measuring the scanner and reader alone
            upload_enabled: true,
            // true: chunks (also from different files) are joined and sent in one request once they reach batch_size_kb.
            // Meant for small files, which are slow because each request has a fixed cost (about 35 ms):
            // 1KB files take 59.5 s without batching and about 8.5 s with it.
            // A batch keeps the memory of all its chunks until it is uploaded, so max_memory_used_mb must be well above batch_size_kb.
            batch_uploads: false,
            // Smallest batch to send. The last batch can be smaller. Chunks of this size or bigger are sent alone.
            // 64-512 KB is the fastest (8.4-8.6 s for 1KB and 16KB files). 2 MB is 2-3% slower, 4 MB 5-7%.
            // Below 64 KB small files get slower again (1KB files: 16 KB 9.5 s, 4 KB 17.9 s, 1 KB 59.0 s = off).
            bag_size_kb: 512, // 512 KB

            // Data that is read but not uploaded yet. Not tuned: all tests used 512 MB or more, with no effect on speed.
            // It must hold about one chunk per uploader thread (64 x 512 KB = 32 MB) or the uploaders wait for data.
            max_memory_used_mb: 1024,
            // Upload speed limit. 100 Mbps = 12.5 MB/s.
            // Up to 75 Mbps the limit sets the time (32MB files: 105 s at 10, 14.5 s at 75, 11.2 s at 100).
            bandwidth_limit_mbps: 100,

            // true: prints only total time, read time, upload time per request and read to sent. false: all stats.
            brief_stats: true,

            directory: "../../test-data/100MB/32MB",
            sas_url_pool: &[
                "https://pbdevengg.blob.core.windows.net/devarun/sas-1yr-20260827/blob-001.bin?sp=rcw&st=2026-08-27T14%3A14%3A24Z&se=2027-08-27T14%3A29%3A24Z&spr=https&sv=2021-08-06&sr=b&sig=wDwl7Jdrt%2FOf%2F0P2hkSlXlPq13sspu95sl%2FH8nZHg9c%3D",
                "https://pbdevengg.blob.core.windows.net/devarun/sas-1yr-20260827/blob-002.bin?sp=rcw&st=2026-08-27T14%3A14%3A24Z&se=2027-08-27T14%3A29%3A24Z&spr=https&sv=2021-08-06&sr=b&sig=A5flaokIWr5XrKU%2FXMrfuyYiVFYVNtb6LkBIhOymwAw%3D",
                "https://pbdevengg.blob.core.windows.net/devarun/sas-1yr-20260827/blob-003.bin?sp=rcw&st=2026-08-27T14%3A14%3A24Z&se=2027-08-27T14%3A29%3A24Z&spr=https&sv=2021-08-06&sr=b&sig=gOLUNYWgeOEDZ4W9hr2SdVCOncNWmVkQW6wE3ZxXyro%3D",
                "https://pbdevengg.blob.core.windows.net/devarun/sas-1yr-20260827/blob-004.bin?sp=rcw&st=2026-08-27T14%3A14%3A24Z&se=2027-08-27T14%3A29%3A24Z&spr=https&sv=2021-08-06&sr=b&sig=XnbWEiKGwKy2uct%2FL3SNUaZwRLDbKubOp4ncpIMt2L0%3D",
                "https://pbdevengg.blob.core.windows.net/devarun/sas-1yr-20260827/blob-005.bin?sp=rcw&st=2026-08-27T14%3A14%3A24Z&se=2027-08-27T14%3A29%3A24Z&spr=https&sv=2021-08-06&sr=b&sig=1ju9nYQO0x4ZnA6W2vSVjkWKBfKrGmu6e1XJcUQIAPk%3D",
                "https://pbdevengg.blob.core.windows.net/devarun/sas-1yr-20260827/blob-006.bin?sp=rcw&st=2026-08-27T14%3A14%3A24Z&se=2027-08-27T14%3A29%3A24Z&spr=https&sv=2021-08-06&sr=b&sig=2jK8b8vKti4w0ih25y3Bz%2ByDEZW%2FlPqzBVcplCVADHs%3D",
                "https://pbdevengg.blob.core.windows.net/devarun/sas-1yr-20260827/blob-007.bin?sp=rcw&st=2026-08-27T14%3A14%3A24Z&se=2027-08-27T14%3A29%3A24Z&spr=https&sv=2021-08-06&sr=b&sig=WKs9JNuYxVfbXOlcDkfi23JMIIH679LOXqx%2FPnDJrPk%3D",
                "https://pbdevengg.blob.core.windows.net/devarun/sas-1yr-20260827/blob-008.bin?sp=rcw&st=2026-08-27T14%3A14%3A24Z&se=2027-08-27T14%3A29%3A24Z&spr=https&sv=2021-08-06&sr=b&sig=p5LiEKY%2BsPS6q%2BSBk4lIbOZ3twuajoFlubt4Y9XAKD8%3D",
                "https://pbdevengg.blob.core.windows.net/devarun/sas-1yr-20260827/blob-009.bin?sp=rcw&st=2026-08-27T14%3A14%3A24Z&se=2027-08-27T14%3A29%3A24Z&spr=https&sv=2021-08-06&sr=b&sig=mDYJ1Ix%2FsDv4DN4yY50jg7qPX9NIdy249u4BWF8g9uU%3D",
                "https://pbdevengg.blob.core.windows.net/devarun/sas-1yr-20260827/blob-010.bin?sp=rcw&st=2026-08-27T14%3A14%3A24Z&se=2027-08-27T14%3A29%3A24Z&spr=https&sv=2021-08-06&sr=b&sig=r1UusVUv3vmZBSK1YMp3nprl9GW1uf1cOHibibGcZKs%3D",
                "https://pbdevengg.blob.core.windows.net/devarun/sas-1yr-20260827/blob-011.bin?sp=rcw&st=2026-08-27T14%3A14%3A24Z&se=2027-08-27T14%3A29%3A24Z&spr=https&sv=2021-08-06&sr=b&sig=XMdBMKEoYdzFNE4kgvsdxmuDaMZO9uViCU%2Fa7yafJiI%3D",
                "https://pbdevengg.blob.core.windows.net/devarun/sas-1yr-20260827/blob-012.bin?sp=rcw&st=2026-08-27T14%3A14%3A24Z&se=2027-08-27T14%3A29%3A24Z&spr=https&sv=2021-08-06&sr=b&sig=0zmFmjItSujn9OBZI6Mfz7%2B450ZVk0Eytnvajbc3eVc%3D",
                "https://pbdevengg.blob.core.windows.net/devarun/sas-1yr-20260827/blob-013.bin?sp=rcw&st=2026-08-27T14%3A14%3A24Z&se=2027-08-27T14%3A29%3A24Z&spr=https&sv=2021-08-06&sr=b&sig=puWeXWp%2Fp7CiGsvMSaVj9W2b3m067tvXJHNHiUHANxo%3D",
                "https://pbdevengg.blob.core.windows.net/devarun/sas-1yr-20260827/blob-014.bin?sp=rcw&st=2026-08-27T14%3A14%3A24Z&se=2027-08-27T14%3A29%3A24Z&spr=https&sv=2021-08-06&sr=b&sig=Zp0tU84mdNDULo8QokXhwJnx3GSn0g32ebRBsoHlI2g%3D",
                "https://pbdevengg.blob.core.windows.net/devarun/sas-1yr-20260827/blob-015.bin?sp=rcw&st=2026-08-27T14%3A14%3A24Z&se=2027-08-27T14%3A29%3A24Z&spr=https&sv=2021-08-06&sr=b&sig=rn3wTjWIwtyzAnjBMV5Kp5DCPmzj%2F%2F76aEc9ENdXJYI%3D",
                "https://pbdevengg.blob.core.windows.net/devarun/sas-1yr-20260827/blob-016.bin?sp=rcw&st=2026-08-27T14%3A14%3A24Z&se=2027-08-27T14%3A29%3A24Z&spr=https&sv=2021-08-06&sr=b&sig=KI4bsCDf%2FA9PKiGPIAGPzc5XxmP5VbEZsLHdYrejRbs%3D",
                "https://pbdevengg.blob.core.windows.net/devarun/sas-1yr-20260827/blob-017.bin?sp=rcw&st=2026-08-27T14%3A14%3A24Z&se=2027-08-27T14%3A29%3A24Z&spr=https&sv=2021-08-06&sr=b&sig=e%2BlT4zY1i8JB%2FaSxdG3%2Bakq6L%2FIsrPCIpLvnX31xPvo%3D",
                "https://pbdevengg.blob.core.windows.net/devarun/sas-1yr-20260827/blob-018.bin?sp=rcw&st=2026-08-27T14%3A14%3A24Z&se=2027-08-27T14%3A29%3A24Z&spr=https&sv=2021-08-06&sr=b&sig=6gdLLg4lofPnA9OI51AC3Xcpba8MFzmWFNaoCpZ8gYU%3D",
                "https://pbdevengg.blob.core.windows.net/devarun/sas-1yr-20260827/blob-019.bin?sp=rcw&st=2026-08-27T14%3A14%3A24Z&se=2027-08-27T14%3A29%3A24Z&spr=https&sv=2021-08-06&sr=b&sig=DrTJ6Y8QEk0HMR9e35EKAZcAweXZRi2WCnqSLnSP4yo%3D",
                "https://pbdevengg.blob.core.windows.net/devarun/sas-1yr-20260827/blob-020.bin?sp=rcw&st=2026-08-27T14%3A14%3A24Z&se=2027-08-27T14%3A29%3A24Z&spr=https&sv=2021-08-06&sr=b&sig=Wh7dyQGRkQavty6chKOikp3hi9EtjM%2F6FMc5bkzmDG4%3D",
            ],
        }
    }
}
