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

    // Uploader
    pub uploader_threads: usize,
    pub upload_enabled: bool,
    pub batch_uploads: bool,
    pub batch_size_kb: u64,

    pub max_memory_used_mb: usize,
    pub bandwidth_limit_mbps: u32,

    // Hardcoded configuration
    pub directory: &'static str,
    pub sas_url_pool: &'static [&'static str],
}

impl Config {
    pub fn new() -> Self {
        Self {
            // Directories scanned at the same time. 16 is the fastest on very large trees.
            // Range 8-32: 8 is about 7% slower, 32 and above is no faster. 1 is about 3x slower.
            // File size does not matter, only the number of directories.
            scanner_threads: 16,
            // Subdirectories waiting for the scan loop. Range 8-256, all about the same.
            // 1-2 is up to 13% slower on huge trees. File size does not matter.
            scanner_channel_limit: 8,
            // Files waiting for a reader. Any value from 1 to 1,000,000 gave the same speed, so 256 is a safe middle.
            // Range 16-1024. File size does not matter.
            scanner_to_reader_channel_limit: 256,

            // Size of one chunk, which is one upload request. 1-2 MB are the fastest, 2 MB needs half the requests.
            // Range 1-4 MB: 4 MB is up to 5% slower. 8 MB and above is 12-25% slower on big files.
            // Files smaller than a chunk are not affected, so file size only matters for big files.
            chunk_read_size_kb: 4096, // 2 MB
            // Files read at the same time. Range 8-256, all the same speed.
            // 1 is as fast for big files but 30-80% slower for small files. 4096 is 10-30% slower for small files.
            reader_threads: 64,
            // Chunks waiting for an uploader. Range 1-1024, no effect on speed.
            // 1,000,000 is 28-53% slower for small files: the readers run too far ahead and hold too much memory.
            reader_to_uploader_channel_limit: 16,
            // Uploads at the same time. Range 32-64 fills the link (about 96 Mbps).
            // 8 is only enough for big files: small files stay at about 30 Mbps. 128 loses about 5%, 256 loses 9-43%.
            // File size matters: big files need few threads, small files need about 27 or more.
            uploader_threads: 64,
            // false: chunks are not sent and count as uploaded right away. For measuring the scanner and reader alone
            upload_enabled: true,
            // true: chunks (also from different files) are joined and sent in one request once they reach batch_size_kb.
            // Meant for small files, which are slow because each request has a fixed cost (about 35 ms).
            // A batch keeps the memory of all its chunks until it is uploaded, so max_memory_used_mb must be well above batch_size_kb.
            batch_uploads: true,
            // Smallest batch to send. The last batch can be smaller. Chunks of this size or bigger are sent alone.
            batch_size_kb: 2048,

            // Data that is read but not uploaded yet. Not tuned: all tests used 512 MB or more, with no effect on speed.
            // It must hold about one chunk per uploader thread (32 x 2 MB = 64 MB) or the uploaders wait for data.
            max_memory_used_mb: 16384,
            // Upload speed limit. 100 Mbps = 12.5 MB/s.
            // At 50 Mbps or less the limit is the bottleneck and the other settings make no difference.
            bandwidth_limit_mbps: 100,

            directory: "../../test-data/100MB/512B",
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
