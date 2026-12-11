// Configs
pub struct Config {
    // Runtime tunables
    // Scanner
    pub scanner_threads: usize,
    pub scanner_channel_limit: usize,
    pub scanner_to_reader_channel_limit: usize,

    // Reader
    pub chunk_read_size_mb: u64,
    pub reader_threads: usize,
    pub reader_to_uploader_channel_limit: usize,

    // Uploader
    pub uploader_threads: usize,

    pub max_memory_used_mb: usize,
    pub bandwidth_limit_mbps: u32,

    // Hardcoded configuration
    pub directory: &'static str,
    pub sas_url_pool: &'static [&'static str],
}

impl Config {
    pub fn new() -> Self {
        Self {
            // Tunables
            scanner_threads: 16, // One thread per directory. 16 is enough, 1 is about 3x slower on huge directories
            scanner_channel_limit: 8, // Subdirectories waiting for the scan loop. Almost no effect
            scanner_to_reader_channel_limit: 256, // Files waiting for a reader. No effect on speed

            chunk_read_size_mb: 2, // Chunk size, one request each. 1-2 MB is fastest for big files, 8+ about 12% slower
            reader_threads: 64, // Files read at once. No effect on speed
            reader_to_uploader_channel_limit: 16, // Chunks waiting for an uploader. No effect on speed
            uploader_threads: 32, // Uploads at once. The main one: below ~27 small files can't fill the link, 128+ is slower

            max_memory_used_mb: 512, // Data read but not yet uploaded. Only limits how far readers run ahead
            bandwidth_limit_mbps: 40, // Upload speed cap (40 Mbps = 5 MB/s).

            directory: "../../test-data/1GB/256MB",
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
