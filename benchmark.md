# Benchmark report: file size and chunk size

## Setup

|  | Upload test |
| --- | --- |
| Uploads | on, real Azure SAS URLs |
| Runs used | tables: median of clean runs (no failed chunks), up to 4; reader charts: first run |
| Settings | 64 readers, 16 scanner threads, 2 MB chunks, 16 GB memory, 64 uploaders, no bandwidth limit |

Chunk size = data per read and per request = the file size, or 2 MB for files bigger than 2 MB.

## Overview

| File size | Files | Reader IOPS | Reader MB/s | Per-request Mbps | Upload Mbps | Total time (s) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 512B | 204,800 | 242,555 | 119 | 0.12 | 7.5 | 112.5 |
| 1KB | 102,400 | 223,443 | 219 | 0.23 | 14.8 | 57.0 |
| 4KB | 25,600 | 200,149 | 782 | 0.89 | 56.6 | 14.9 |
| 16KB | 6,400 | 135,810 | 2,122 | 1.51 | 92.8 | 9.1 |
| 64KB | 1,600 | 67,490 | 4,218 | 1.56 | 94.8 | 8.9 |
| 128KB | 800 | 35,608 | 4,451 | 1.58 | 96.2 | 8.7 |
| 512KB | 200 | 6,708 | 3,354 | 1.63 | 95.2 | 8.8 |
| 1MB | 100 | 2,343 | 2,343 | 1.74 | 91.4 | 9.2 |
| 2MB | 51 | 2,138 | 2,275 | 2.37 | 91.2 | 9.2 |
| 8MB | 13 | 1,801 | 2,882 | 2.27 | 92.3 | 9.5 |
| 32MB | 4 | 2,513 | 4,800 | 1.87 | 93.1 | 11.5 |

- **Reader IOPS** = reads / summed read-call time: read calls per second for one reader (one chunk per call), no file open, no waits.
- **Per-request Mbps** = speed of one request = data / summed request time. **Upload Mbps** = the whole stage = data / uploader active (wall-clock) time, so about per-request Mbps × requests in flight.
- **Reader MB/s** = data / summed read-call time: disk or page-cache throughput of one read call (one chunk), no file open, no waits. The test files were read many times, so most reads likely came from the page cache. Small chunks are slower because each call has a fixed cost (about 0.004 ms).
- **Total time** = whole run, wall clock: scan, read and upload.

## Charts

### Reader: chunk size vs throughput

<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 760 420" width="760" height="420"><rect width="760" height="420" rx="8" fill="#ffffff" stroke="#e7e7e7"/><text x="16.0" y="26.0" fill="#191919" font-size="14" text-anchor="start" font-family="-apple-system,system-ui,sans-serif" font-weight="600">Reader: chunk size vs throughput (read calls)</text><text x="16.0" y="44.0" fill="#666666" font-size="11" text-anchor="start" font-family="-apple-system,system-ui,sans-serif" >First run, uploads on: data read / summed read-call time = speed of reading one chunk.</text><line x1="70" x2="730" y1="364.0" y2="364.0" stroke="#c2c2c2"/><text x="62.0" y="368.0" fill="#666666" font-size="11" text-anchor="end" font-family="-apple-system,system-ui,sans-serif" >1</text><line x1="70" x2="730" y1="290.5" y2="290.5" stroke="#e7e7e7"/><text x="62.0" y="294.5" fill="#666666" font-size="11" text-anchor="end" font-family="-apple-system,system-ui,sans-serif" >10</text><line x1="70" x2="730" y1="217.0" y2="217.0" stroke="#e7e7e7"/><text x="62.0" y="221.0" fill="#666666" font-size="11" text-anchor="end" font-family="-apple-system,system-ui,sans-serif" >100</text><line x1="70" x2="730" y1="143.5" y2="143.5" stroke="#e7e7e7"/><text x="62.0" y="147.5" fill="#666666" font-size="11" text-anchor="end" font-family="-apple-system,system-ui,sans-serif" >1,000</text><line x1="70" x2="730" y1="70.0" y2="70.0" stroke="#e7e7e7"/><text x="62.0" y="74.0" fill="#666666" font-size="11" text-anchor="end" font-family="-apple-system,system-ui,sans-serif" >10,000</text><text x="70.0" y="382.0" fill="#666666" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >512 B</text><text x="235.0" y="382.0" fill="#666666" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >4 KB</text><text x="345.0" y="382.0" fill="#666666" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >16 KB</text><text x="455.0" y="382.0" fill="#666666" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >64 KB</text><text x="510.0" y="382.0" fill="#666666" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >128 KB</text><text x="620.0" y="382.0" fill="#666666" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >512 KB</text><text x="730.0" y="382.0" fill="#666666" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >2 MB</text><text x="400.0" y="410.0" fill="#666666" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >Chunk size = data per read / request (log scale)</text><text x="0.0" y="0.0" fill="#666666" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" transform="translate(18,217.0) rotate(-90)">MB/s (log scale)</text><path fill="none" stroke="#257de0" stroke-width="2" d="M70.0,326.3 L125.0,305.2 L235.0,260.4 L345.0,221.6 L455.0,183.2 L510.0,172.5 L620.0,152.2 L675.0,158.7 L730.0,135.0"/><circle cx="70.0" cy="326.3" r="4.5" fill="#257de0" stroke="#ffffff" stroke-width="2"/><text x="70.0" y="316.3" fill="#191919" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >3.3</text><circle cx="125.0" cy="305.2" r="4.5" fill="#257de0" stroke="#ffffff" stroke-width="2"/><circle cx="235.0" cy="260.4" r="4.5" fill="#257de0" stroke="#ffffff" stroke-width="2"/><text x="235.0" y="250.4" fill="#191919" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >25.7</text><circle cx="345.0" cy="221.6" r="4.5" fill="#257de0" stroke="#ffffff" stroke-width="2"/><text x="345.0" y="211.6" fill="#191919" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >86.5</text><circle cx="455.0" cy="183.2" r="4.5" fill="#257de0" stroke="#ffffff" stroke-width="2"/><text x="455.0" y="173.2" fill="#191919" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >288</text><circle cx="510.0" cy="172.5" r="4.5" fill="#257de0" stroke="#ffffff" stroke-width="2"/><circle cx="620.0" cy="152.2" r="4.5" fill="#257de0" stroke="#ffffff" stroke-width="2"/><text x="620.0" y="142.2" fill="#191919" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >761</text><circle cx="675.0" cy="158.7" r="4.5" fill="#257de0" stroke="#ffffff" stroke-width="2"/><circle cx="730.0" cy="135.0" r="4.5" fill="#257de0" stroke="#ffffff" stroke-width="2"/><text x="730.0" y="125.0" fill="#191919" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >1,307</text></svg>

| Chunk size | MB/s | Read time (ms per chunk) | Runs |
| --- | ---: | ---: | ---: |
| 512 B | 3.26 | 0.151 | 1 |
| 1 KB | 6.32 | 0.155 | 1 |
| 4 KB | 25.7 | 0.152 | 1 |
| 16 KB | 86.5 | 0.181 | 1 |
| 64 KB | 288 | 0.217 | 1 |
| 128 KB | 403 | 0.310 | 1 |
| 512 KB | 761 | 0.657 | 1 |
| 1 MB | 620 | 1.612 | 1 |
| 2 MB | 1,307 | 1.224 | 3 |

Throughput = data / summed read-call time (same as Reader MB/s in the overview): disk or page-cache speed of the read calls, no file open, no waits, so waiting for the uploads does not count. A read call takes about 0.15 ms up to 4 KB whatever the size, so per-chunk speed grows with chunk size. These are first runs, so the files were probably read from disk; the repeat runs in the overview read small files from the page cache in about 0.004 ms. Each point is one first run, so it is noisy (1 MB is slower than 512 KB).

### Reader: chunk size vs IOPS

<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 760 420" width="760" height="420"><rect width="760" height="420" rx="8" fill="#ffffff" stroke="#e7e7e7"/><text x="16.0" y="26.0" fill="#191919" font-size="14" text-anchor="start" font-family="-apple-system,system-ui,sans-serif" font-weight="600">Reader: chunk size vs IOPS (one read call)</text><text x="16.0" y="44.0" fill="#666666" font-size="11" text-anchor="start" font-family="-apple-system,system-ui,sans-serif" >First run, uploads on: reads / summed read-call time = read calls per second for one reader.</text><line x1="70" x2="730" y1="364.0" y2="364.0" stroke="#c2c2c2"/><text x="62.0" y="368.0" fill="#666666" font-size="11" text-anchor="end" font-family="-apple-system,system-ui,sans-serif" >100</text><line x1="70" x2="730" y1="266.0" y2="266.0" stroke="#e7e7e7"/><text x="62.0" y="270.0" fill="#666666" font-size="11" text-anchor="end" font-family="-apple-system,system-ui,sans-serif" >1,000</text><line x1="70" x2="730" y1="168.0" y2="168.0" stroke="#e7e7e7"/><text x="62.0" y="172.0" fill="#666666" font-size="11" text-anchor="end" font-family="-apple-system,system-ui,sans-serif" >10,000</text><line x1="70" x2="730" y1="70.0" y2="70.0" stroke="#e7e7e7"/><text x="62.0" y="74.0" fill="#666666" font-size="11" text-anchor="end" font-family="-apple-system,system-ui,sans-serif" >100,000</text><text x="70.0" y="382.0" fill="#666666" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >512 B</text><text x="235.0" y="382.0" fill="#666666" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >4 KB</text><text x="345.0" y="382.0" fill="#666666" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >16 KB</text><text x="455.0" y="382.0" fill="#666666" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >64 KB</text><text x="510.0" y="382.0" fill="#666666" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >128 KB</text><text x="620.0" y="382.0" fill="#666666" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >512 KB</text><text x="730.0" y="382.0" fill="#666666" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >2 MB</text><text x="400.0" y="410.0" fill="#666666" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >Chunk size = data per read / request (log scale)</text><text x="0.0" y="0.0" fill="#666666" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" transform="translate(18,217.0) rotate(-90)">Reads per second (log scale)</text><path fill="none" stroke="#257de0" stroke-width="2" d="M70.0,185.5 L125.0,186.7 L235.0,185.9 L345.0,193.2 L455.0,201.0 L510.0,216.2 L620.0,248.1 L675.0,286.3 L730.0,274.6"/><circle cx="70.0" cy="185.5" r="4.5" fill="#257de0" stroke="#ffffff" stroke-width="2"/><circle cx="125.0" cy="186.7" r="4.5" fill="#257de0" stroke="#ffffff" stroke-width="2"/><circle cx="235.0" cy="185.9" r="4.5" fill="#257de0" stroke="#ffffff" stroke-width="2"/><text x="235.0" y="175.9" fill="#191919" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >6,569</text><circle cx="345.0" cy="193.2" r="4.5" fill="#257de0" stroke="#ffffff" stroke-width="2"/><text x="345.0" y="183.2" fill="#191919" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >5,533</text><circle cx="455.0" cy="201.0" r="4.5" fill="#257de0" stroke="#ffffff" stroke-width="2"/><text x="455.0" y="191.0" fill="#191919" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >4,609</text><circle cx="510.0" cy="216.2" r="4.5" fill="#257de0" stroke="#ffffff" stroke-width="2"/><circle cx="620.0" cy="248.1" r="4.5" fill="#257de0" stroke="#ffffff" stroke-width="2"/><text x="620.0" y="238.1" fill="#191919" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >1,522</text><circle cx="675.0" cy="286.3" r="4.5" fill="#257de0" stroke="#ffffff" stroke-width="2"/><circle cx="730.0" cy="274.6" r="4.5" fill="#257de0" stroke="#ffffff" stroke-width="2"/><text x="730.0" y="264.6" fill="#191919" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >817</text></svg>

| Chunk size | IOPS (reads/s) | Runs |
| --- | ---: | ---: |
| 512 B | 6,629 | 1 |
| 1 KB | 6,449 | 1 |
| 4 KB | 6,569 | 1 |
| 16 KB | 5,533 | 1 |
| 64 KB | 4,609 | 1 |
| 128 KB | 3,226 | 1 |
| 512 KB | 1,522 | 1 |
| 1 MB | 620 | 1 |
| 2 MB | 817 | 3 |

IOPS = reads / summed read-call time = 1 / time of one read call. No file open, no waits. Up to 4 KB a read call takes about the same time whatever its size, so IOPS stays flat; bigger chunks take longer to copy, so IOPS falls. These are first runs (probably read from disk), so IOPS is much lower than in the overview, where repeat runs read small files from the page cache.

### Uploader: chunk size vs overall throughput

<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 760 420" width="760" height="420"><rect width="760" height="420" rx="8" fill="#ffffff" stroke="#e7e7e7"/><text x="16.0" y="26.0" fill="#191919" font-size="14" text-anchor="start" font-family="-apple-system,system-ui,sans-serif" font-weight="600">Uploader: chunk size vs overall throughput (whole stage)</text><text x="16.0" y="44.0" fill="#666666" font-size="11" text-anchor="start" font-family="-apple-system,system-ui,sans-serif" >Real Azure, no bandwidth limit, 64 uploaders. Data uploaded / uploader active time. Median of all clean runs per chunk size.</text><line x1="70" x2="730" y1="364.0" y2="364.0" stroke="#c2c2c2"/><text x="62.0" y="368.0" fill="#666666" font-size="11" text-anchor="end" font-family="-apple-system,system-ui,sans-serif" >0</text><line x1="70" x2="730" y1="305.2" y2="305.2" stroke="#e7e7e7"/><text x="62.0" y="309.2" fill="#666666" font-size="11" text-anchor="end" font-family="-apple-system,system-ui,sans-serif" >20</text><line x1="70" x2="730" y1="246.4" y2="246.4" stroke="#e7e7e7"/><text x="62.0" y="250.4" fill="#666666" font-size="11" text-anchor="end" font-family="-apple-system,system-ui,sans-serif" >40</text><line x1="70" x2="730" y1="187.6" y2="187.6" stroke="#e7e7e7"/><text x="62.0" y="191.6" fill="#666666" font-size="11" text-anchor="end" font-family="-apple-system,system-ui,sans-serif" >60</text><line x1="70" x2="730" y1="128.8" y2="128.8" stroke="#e7e7e7"/><text x="62.0" y="132.8" fill="#666666" font-size="11" text-anchor="end" font-family="-apple-system,system-ui,sans-serif" >80</text><line x1="70" x2="730" y1="70.0" y2="70.0" stroke="#e7e7e7"/><text x="62.0" y="74.0" fill="#666666" font-size="11" text-anchor="end" font-family="-apple-system,system-ui,sans-serif" >100</text><text x="70.0" y="382.0" fill="#666666" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >512 B</text><text x="235.0" y="382.0" fill="#666666" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >4 KB</text><text x="345.0" y="382.0" fill="#666666" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >16 KB</text><text x="455.0" y="382.0" fill="#666666" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >64 KB</text><text x="510.0" y="382.0" fill="#666666" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >128 KB</text><text x="620.0" y="382.0" fill="#666666" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >512 KB</text><text x="730.0" y="382.0" fill="#666666" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >2 MB</text><text x="400.0" y="410.0" fill="#666666" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >Chunk size = data per read / request (log scale)</text><text x="0.0" y="0.0" fill="#666666" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" transform="translate(18,217.0) rotate(-90)">Overall Mbps, all 64 uploaders</text><path fill="none" stroke="#257de0" stroke-width="2" d="M70.0,341.9 L125.0,320.6 L235.0,197.6 L345.0,91.3 L455.0,85.3 L510.0,82.0 L620.0,85.6 L675.0,95.2 L730.0,92.5"/><circle cx="70.0" cy="341.9" r="4.5" fill="#257de0" stroke="#ffffff" stroke-width="2"/><text x="70.0" y="331.9" fill="#191919" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >7.5</text><circle cx="125.0" cy="320.6" r="4.5" fill="#257de0" stroke="#ffffff" stroke-width="2"/><circle cx="235.0" cy="197.6" r="4.5" fill="#257de0" stroke="#ffffff" stroke-width="2"/><text x="235.0" y="187.6" fill="#191919" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >56.6</text><circle cx="345.0" cy="91.3" r="4.5" fill="#257de0" stroke="#ffffff" stroke-width="2"/><text x="345.0" y="81.3" fill="#191919" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >92.8</text><circle cx="455.0" cy="85.3" r="4.5" fill="#257de0" stroke="#ffffff" stroke-width="2"/><circle cx="510.0" cy="82.0" r="4.5" fill="#257de0" stroke="#ffffff" stroke-width="2"/><text x="510.0" y="72.0" fill="#191919" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >95.9</text><circle cx="620.0" cy="85.6" r="4.5" fill="#257de0" stroke="#ffffff" stroke-width="2"/><text x="620.0" y="75.6" fill="#191919" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >94.7</text><circle cx="675.0" cy="95.2" r="4.5" fill="#257de0" stroke="#ffffff" stroke-width="2"/><circle cx="730.0" cy="92.5" r="4.5" fill="#257de0" stroke="#ffffff" stroke-width="2"/><text x="730.0" y="82.5" fill="#191919" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >92.3</text></svg>

| Chunk size | Upload Mbps | Clean runs |
| --- | ---: | ---: |
| 512 B | 7.5 | 2 |
| 1 KB | 14.8 | 1 |
| 4 KB | 56.6 | 4 |
| 16 KB | 92.8 | 4 |
| 64 KB | 94.8 | 4 |
| 128 KB | 95.9 | 16 |
| 512 KB | 94.7 | 16 |
| 1 MB | 91.4 | 4 |
| 2 MB | 92.3 | 16 |

Pools the file size sweep, the 32MB chunk test (128 / 512 / 2048 KB) and the 8 alternating 128 vs 512 KB rounds. From 16 KB to 2 MB every chunk size fills the link (91–96 Mbps); below 16 KB the fixed cost per request (about 35 ms) limits speed.

### Uploader: data per request vs per-request throughput

<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 760 420" width="760" height="420"><rect width="760" height="420" rx="8" fill="#ffffff" stroke="#e7e7e7"/><text x="16.0" y="26.0" fill="#191919" font-size="14" text-anchor="start" font-family="-apple-system,system-ui,sans-serif" font-weight="600">Uploader: data per request vs per-request throughput (one request)</text><text x="16.0" y="44.0" fill="#666666" font-size="11" text-anchor="start" font-family="-apple-system,system-ui,sans-serif" >Data / summed request time = speed of one request. 64 requests share the link, so each gets a part of it. Median of all clean runs.</text><line x1="70" x2="730" y1="364.0" y2="364.0" stroke="#c2c2c2"/><text x="62.0" y="368.0" fill="#666666" font-size="11" text-anchor="end" font-family="-apple-system,system-ui,sans-serif" >0</text><line x1="70" x2="730" y1="305.2" y2="305.2" stroke="#e7e7e7"/><text x="62.0" y="309.2" fill="#666666" font-size="11" text-anchor="end" font-family="-apple-system,system-ui,sans-serif" >0.5</text><line x1="70" x2="730" y1="246.4" y2="246.4" stroke="#e7e7e7"/><text x="62.0" y="250.4" fill="#666666" font-size="11" text-anchor="end" font-family="-apple-system,system-ui,sans-serif" >1</text><line x1="70" x2="730" y1="187.6" y2="187.6" stroke="#e7e7e7"/><text x="62.0" y="191.6" fill="#666666" font-size="11" text-anchor="end" font-family="-apple-system,system-ui,sans-serif" >1.5</text><line x1="70" x2="730" y1="128.8" y2="128.8" stroke="#e7e7e7"/><text x="62.0" y="132.8" fill="#666666" font-size="11" text-anchor="end" font-family="-apple-system,system-ui,sans-serif" >2</text><line x1="70" x2="730" y1="70.0" y2="70.0" stroke="#e7e7e7"/><text x="62.0" y="74.0" fill="#666666" font-size="11" text-anchor="end" font-family="-apple-system,system-ui,sans-serif" >2.5</text><text x="70.0" y="382.0" fill="#666666" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >512 B</text><text x="235.0" y="382.0" fill="#666666" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >4 KB</text><text x="345.0" y="382.0" fill="#666666" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >16 KB</text><text x="455.0" y="382.0" fill="#666666" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >64 KB</text><text x="510.0" y="382.0" fill="#666666" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >128 KB</text><text x="620.0" y="382.0" fill="#666666" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >512 KB</text><text x="730.0" y="382.0" fill="#666666" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >2 MB</text><text x="400.0" y="410.0" fill="#666666" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >Data per request = bytes uploaded / requests (log scale)</text><text x="0.0" y="0.0" fill="#666666" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" transform="translate(18,217.0) rotate(-90)">Per-request Mbps</text><path fill="none" stroke="#257de0" stroke-width="2" d="M70.5,350.2 L125.2,336.8 L235.1,259.7 L345.0,186.3 L455.0,180.7 L509.8,178.9 L619.1,173.8 L675.0,159.7 L719.6,140.1"/><circle cx="70.5" cy="350.2" r="4.5" fill="#257de0" stroke="#ffffff" stroke-width="2"/><text x="70.5" y="340.2" fill="#191919" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >0.1</text><circle cx="125.2" cy="336.8" r="4.5" fill="#257de0" stroke="#ffffff" stroke-width="2"/><circle cx="235.1" cy="259.7" r="4.5" fill="#257de0" stroke="#ffffff" stroke-width="2"/><text x="235.1" y="249.7" fill="#191919" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >0.9</text><circle cx="345.0" cy="186.3" r="4.5" fill="#257de0" stroke="#ffffff" stroke-width="2"/><text x="345.0" y="176.3" fill="#191919" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >1.5</text><circle cx="455.0" cy="180.7" r="4.5" fill="#257de0" stroke="#ffffff" stroke-width="2"/><circle cx="509.8" cy="178.9" r="4.5" fill="#257de0" stroke="#ffffff" stroke-width="2"/><text x="509.8" y="168.9" fill="#191919" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >1.6</text><circle cx="619.1" cy="173.8" r="4.5" fill="#257de0" stroke="#ffffff" stroke-width="2"/><text x="619.1" y="163.8" fill="#191919" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >1.6</text><circle cx="675.0" cy="159.7" r="4.5" fill="#257de0" stroke="#ffffff" stroke-width="2"/><circle cx="719.6" cy="140.1" r="4.5" fill="#257de0" stroke="#ffffff" stroke-width="2"/><text x="719.6" y="130.1" fill="#191919" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >1.9</text></svg>

| Chunk size | Data per request (KB) | Request (ms) | Per-request Mbps | Clean runs |
| --- | ---: | ---: | ---: | ---: |
| 512 B | 0.503 | 35.1 | 0.12 | 2 |
| 1 KB | 1.00 | 35.5 | 0.23 | 1 |
| 4 KB | 4.00 | 37.0 | 0.89 | 4 |
| 16 KB | 16.0 | 86.8 | 1.51 | 4 |
| 64 KB | 64.0 | 336.4 | 1.56 | 4 |
| 128 KB | 128 | 664.2 | 1.57 | 16 |
| 512 KB | 506 | 2,566.7 | 1.62 | 16 |
| 1 MB | 1,024 | 4,828.9 | 1.74 | 4 |
| 2 MB | 1,797 | 7,277.3 | 1.90 | 16 |

Per-request throughput = data / summed request time: the speed of one request, not the stage. Overall throughput ≈ per-request throughput × requests in flight (about 40–64). Below 16 KB each request takes about 35 ms whatever its size, so it carries little data. From 16 KB up the link is full, so per-request speed depends on how many requests share it: 2 MB has the fewest in flight, so each gets more. Data per request can be a little below the chunk size (506 KB for 512 KB, 1,797 KB for 2 MB): the test files are a few bytes over their nominal size, so each file ends with a tiny extra chunk.

## How to read the numbers

- All numbers come from the upload test (uploads on), median of clean runs. The reader charts use the first run.
- **Scan time** = read dir + metadata × files: file system work only. Scanner active time also includes waiting to send files to the readers.
- **Summed times** (open, read, waits, request time) are added up over all parallel tasks, so they can be longer than the run.
- **Overall Mbps** = data / the uploader's active (wall-clock) time: the whole stage. **Reader MB/s, IOPS and speed per request** = data / summed call time: one call, not the stage.
- **Time per file** values overlap (stages run in parallel), so they do not add up to wall time.
- The test files are a few bytes over their nominal size, so a 2MB file is one 2 MB chunk plus a tiny one.

## 512B files

204,800 files, about 100 MB.

| Stage | Metric | Value |
| --- | --- | ---: |
| **Scanner** | Active time | 112,295 ms |
|  | Read dir | 117.529 ms per directory |
|  | Metadata | 0.007 ms per file |
|  | Scan time (no waits) | 1,551.13 ms |
|  | Waits | 110.59 s |
| **Reader** | Active time | 112,360.5 ms |
|  | Reads | 204,800 |
|  | File open | 0.091 ms per open |
|  | Metadata | 0.0014 ms per call |
|  | Data read | 0.004 ms per read |
|  | Work per file (open + metadata + read) | 0.096 ms |
|  | Read throughput / IOPS | 119 MB/s / 242,555 reads/s |
|  | Wait: reader thread / memory / channel send | 111.677 / 0.000 / 7131.831 s |
|  | Waits per file | 35.369 ms (100% of reader time) |
| **Uploader** | Active time | 112.40 s |
|  | Requests | 204,800 |
|  | Overall throughput | 7.5 Mbps |
|  | Request | 35.1 ms per request |
|  | Speed per request | 0.12 Mbps |
|  | Requests in flight (avg) | 63.9 |
|  | Wait: upload thread / bandwidth limit | 111.82 / 0.00 s |
|  | Failed chunks per run | 5, 0, 0, 3 (2 of 4 runs clean) |
| **Time per file** | Reader: read | 0.096 ms |
|  | Reader: waits | 35.4 ms |
|  | Uploader: network calls | 35.1 ms |
|  | Uploader: waits | 0.5 ms |

## 1KB files

102,400 files, about 100 MB.

| Stage | Metric | Value |
| --- | --- | ---: |
| **Scanner** | Active time | 56,790 ms |
|  | Read dir | 78.986 ms per directory |
|  | Metadata | 0.006 ms per file |
|  | Scan time (no waits) | 693.39 ms |
|  | Waits | 55.96 s |
| **Reader** | Active time | 56,881.8 ms |
|  | Reads | 102,400 |
|  | File open | 0.087 ms per open |
|  | Metadata | 0.0014 ms per call |
|  | Data read | 0.004 ms per read |
|  | Work per file (open + metadata + read) | 0.093 ms |
|  | Read throughput / IOPS | 219 MB/s / 223,443 reads/s |
|  | Wait: reader thread / memory / channel send | 56.527 / 0.000 / 3606.364 s |
|  | Waits per file | 35.770 ms (100% of reader time) |
| **Uploader** | Active time | 56.94 s |
|  | Requests | 102,400 |
|  | Overall throughput | 14.8 Mbps |
|  | Request | 35.5 ms per request |
|  | Speed per request | 0.23 Mbps |
|  | Requests in flight (avg) | 63.9 |
|  | Wait: upload thread / bandwidth limit | 56.64 / 0.00 s |
|  | Failed chunks per run | 17, 0, 7, 10 (1 of 4 runs clean) |
| **Time per file** | Reader: read | 0.093 ms |
|  | Reader: waits | 35.8 ms |
|  | Uploader: network calls | 35.5 ms |
|  | Uploader: waits | 0.6 ms |

## 4KB files

25,600 files, about 100 MB.

| Stage | Metric | Value |
| --- | --- | ---: |
| **Scanner** | Active time | 14,630 ms |
|  | Read dir | 15.110 ms per directory |
|  | Metadata | 0.007 ms per file |
|  | Scan time (no waits) | 179.67 ms |
|  | Waits | 14.38 s |
| **Reader** | Active time | 14,777.0 ms |
|  | Reads | 25,600 |
|  | File open | 0.068 ms per open |
|  | Metadata | 0.0014 ms per call |
|  | Data read | 0.005 ms per read |
|  | Work per file (open + metadata + read) | 0.074 ms |
|  | Read throughput / IOPS | 782 MB/s / 200,149 reads/s |
|  | Wait: reader thread / memory / channel send | 14.667 / 0.000 / 935.362 s |
|  | Waits per file | 37.110 ms (100% of reader time) |
| **Uploader** | Active time | 14.83 s |
|  | Requests | 25,600 |
|  | Overall throughput | 56.6 Mbps |
|  | Request | 37.0 ms per request |
|  | Speed per request | 0.89 Mbps |
|  | Requests in flight (avg) | 63.8 |
|  | Wait: upload thread / bandwidth limit | 14.72 / 0.08 s |
|  | Failed chunks per run | 0, 0, 0, 0 (4 of 4 runs clean) |
| **Time per file** | Reader: read | 0.074 ms |
|  | Reader: waits | 37.1 ms |
|  | Uploader: network calls | 37.0 ms |
|  | Uploader: waits | 0.6 ms |

## 16KB files

6,400 files, about 100 MB.

| Stage | Metric | Value |
| --- | --- | ---: |
| **Scanner** | Active time | 8,120 ms |
|  | Read dir | 4.053 ms per directory |
|  | Metadata | 0.007 ms per file |
|  | Scan time (no waits) | 48.85 ms |
|  | Waits | 8.05 s |
| **Reader** | Active time | 8,559.7 ms |
|  | Reads | 6,400 |
|  | File open | 0.056 ms per open |
|  | Metadata | 0.0015 ms per call |
|  | Data read | 0.007 ms per read |
|  | Work per file (open + metadata + read) | 0.065 ms |
|  | Read throughput / IOPS | 2,122 MB/s / 135,810 reads/s |
|  | Wait: reader thread / memory / channel send | 8.440 / 0.000 / 543.075 s |
|  | Waits per file | 86.174 ms (100% of reader time) |
| **Uploader** | Active time | 9.05 s |
|  | Requests | 6,400 |
|  | Overall throughput | 92.8 Mbps |
|  | Request | 86.8 ms per request |
|  | Speed per request | 1.51 Mbps |
|  | Requests in flight (avg) | 61.7 |
|  | Wait: upload thread / bandwidth limit | 8.55 / 0.09 s |
|  | Failed chunks per run | 0, 0, 0, 0 (4 of 4 runs clean) |
| **Time per file** | Reader: read | 0.065 ms |
|  | Reader: waits | 86.2 ms |
|  | Uploader: network calls | 86.8 ms |
|  | Uploader: waits | 1.4 ms |

## 64KB files

1,600 files, about 100 MB.

| Stage | Metric | Value |
| --- | --- | ---: |
| **Scanner** | Active time | 6,400 ms |
|  | Read dir | 1.225 ms per directory |
|  | Metadata | 0.008 ms per file |
|  | Scan time (no waits) | 13.93 ms |
|  | Waits | 6.38 s |
| **Reader** | Active time | 8,138.4 ms |
|  | Reads | 1,600 |
|  | File open | 0.058 ms per open |
|  | Metadata | 0.0016 ms per call |
|  | Data read | 0.015 ms per read |
|  | Work per file (open + metadata + read) | 0.074 ms |
|  | Read throughput / IOPS | 4,218 MB/s / 67,490 reads/s |
|  | Wait: reader thread / memory / channel send | 7.784 / 0.000 / 509.514 s |
|  | Waits per file | 323.316 ms (100% of reader time) |
| **Uploader** | Active time | 8.85 s |
|  | Requests | 1,600 |
|  | Overall throughput | 94.8 Mbps |
|  | Request | 336.4 ms per request |
|  | Speed per request | 1.56 Mbps |
|  | Requests in flight (avg) | 60.9 |
|  | Wait: upload thread / bandwidth limit | 8.21 / 0.04 s |
|  | Failed chunks per run | 0, 0, 0, 0 (4 of 4 runs clean) |
| **Time per file** | Reader: read | 0.074 ms |
|  | Reader: waits | 323.3 ms |
|  | Uploader: network calls | 336.4 ms |
|  | Uploader: waits | 5.2 ms |

## 128KB files

800 files, about 100 MB.

| Stage | Metric | Value |
| --- | --- | ---: |
| **Scanner** | Active time | 4,375 ms |
|  | Read dir | 0.626 ms per directory |
|  | Metadata | 0.007 ms per file |
|  | Scan time (no waits) | 6.23 ms |
|  | Waits | 4.37 s |
| **Reader** | Active time | 7,790.2 ms |
|  | Reads | 800 |
|  | File open | 0.061 ms per open |
|  | Metadata | 0.0017 ms per call |
|  | Data read | 0.028 ms per read |
|  | Work per file (open + metadata + read) | 0.091 ms |
|  | Read throughput / IOPS | 4,451 MB/s / 35,608 reads/s |
|  | Wait: reader thread / memory / channel send | 7.081 / 0.000 / 477.155 s |
|  | Waits per file | 605.296 ms (100% of reader time) |
| **Uploader** | Active time | 8.72 s |
|  | Requests | 800 |
|  | Overall throughput | 96.2 Mbps |
|  | Request | 663.1 ms per request |
|  | Speed per request | 1.58 Mbps |
|  | Requests in flight (avg) | 61.4 |
|  | Wait: upload thread / bandwidth limit | 7.97 / 0.05 s |
|  | Failed chunks per run | 0, 0, 0, 0 (4 of 4 runs clean) |
| **Time per file** | Reader: read | 0.091 ms |
|  | Reader: waits | 605.3 ms |
|  | Uploader: network calls | 663.1 ms |
|  | Uploader: waits | 10.0 ms |

## 512KB files

200 files, about 100 MB.

| Stage | Metric | Value |
| --- | --- | ---: |
| **Scanner** | Active time | < 5 ms |
|  | Read dir | 0.271 ms per directory |
|  | Metadata | 0.004 ms per file |
|  | Scan time (no waits) | 1.07 ms |
|  | Waits | 0.00 s |
| **Reader** | Active time | 6,387.9 ms |
|  | Reads | 200 |
|  | File open | 0.093 ms per open |
|  | Metadata | 0.0018 ms per call |
|  | Data read | 0.150 ms per read |
|  | Work per file (open + metadata + read) | 0.242 ms |
|  | Read throughput / IOPS | 3,354 MB/s / 6,708 reads/s |
|  | Wait: reader thread / memory / channel send | 3.555 / 0.000 / 317.373 s |
|  | Waits per file | 1604.638 ms (100% of reader time) |
| **Uploader** | Active time | 8.81 s |
|  | Requests | 200 |
|  | Overall throughput | 95.2 Mbps |
|  | Request | 2,575.4 ms per request |
|  | Speed per request | 1.63 Mbps |
|  | Requests in flight (avg) | 58.2 |
|  | Wait: upload thread / bandwidth limit | 7.10 / 0.11 s |
|  | Failed chunks per run | 0, 0, 0, 0 (4 of 4 runs clean) |
| **Time per file** | Reader: read | 0.242 ms |
|  | Reader: waits | 1,604.6 ms |
|  | Uploader: network calls | 2,575.4 ms |
|  | Uploader: waits | 36.1 ms |

## 1MB files

100 files, about 100 MB.

| Stage | Metric | Value |
| --- | --- | ---: |
| **Scanner** | Active time | < 5 ms |
|  | Read dir | 0.211 ms per directory |
|  | Metadata | 0.004 ms per file |
|  | Scan time (no waits) | 0.61 ms |
|  | Waits | 0.00 s |
| **Reader** | Active time | 4,179.8 ms |
|  | Reads | 100 |
|  | File open | 0.082 ms per open |
|  | Metadata | 0.0014 ms per call |
|  | Data read | 0.427 ms per read |
|  | Work per file (open + metadata + read) | 0.510 ms |
|  | Read throughput / IOPS | 2,343 MB/s / 2,343 reads/s |
|  | Wait: reader thread / memory / channel send | 0.004 / 0.000 / 54.914 s |
|  | Waits per file | 549.181 ms (100% of reader time) |
| **Uploader** | Active time | 9.18 s |
|  | Requests | 100 |
|  | Overall throughput | 91.4 Mbps |
|  | Request | 4,828.9 ms per request |
|  | Speed per request | 1.74 Mbps |
|  | Requests in flight (avg) | 52.4 |
|  | Wait: upload thread / bandwidth limit | 5.79 / 0.15 s |
|  | Failed chunks per run | 0, 0, 0, 0 (4 of 4 runs clean) |
| **Time per file** | Reader: read | 0.510 ms |
|  | Reader: waits | 549.2 ms |
|  | Uploader: network calls | 4,828.9 ms |
|  | Uploader: waits | 59.4 ms |

## 2MB files

51 files, about 100 MB.

| Stage | Metric | Value |
| --- | --- | ---: |
| **Scanner** | Active time | < 5 ms |
|  | Read dir | 0.142 ms per directory |
|  | Metadata | 0.004 ms per file |
|  | Scan time (no waits) | 0.35 ms |
|  | Waits | 0.00 s |
| **Reader** | Active time | 298.3 ms |
|  | Reads | 94 |
|  | File open | 0.047 ms per open |
|  | Metadata | 0.0013 ms per call |
|  | Data read | 0.480 ms per read |
|  | Work per file (open + metadata + read) | 0.929 ms |
|  | Read throughput / IOPS | 2,275 MB/s / 2,138 reads/s |
|  | Wait: reader thread / memory / channel send | 0.000 / 0.000 / 2.381 s |
|  | Waits per file | 46.695 ms (98% of reader time) |
| **Uploader** | Active time | 9.20 s |
|  | Requests | 94 |
|  | Overall throughput | 91.2 Mbps |
|  | Request | 3,771.7 ms per request |
|  | Speed per request | 2.37 Mbps |
|  | Requests in flight (avg) | 38.9 |
|  | Wait: upload thread / bandwidth limit | 0.41 / 0.21 s |
|  | Failed chunks per run | 0, 0, 0, 0 (4 of 4 runs clean) |
| **Time per file** | Reader: read | 0.929 ms |
|  | Reader: waits | 46.7 ms |
|  | Uploader: network calls | 6,951.8 ms |
|  | Uploader: waits | 12.3 ms |

## 8MB files

13 files, about 100 MB.

| Stage | Metric | Value |
| --- | --- | ---: |
| **Scanner** | Active time | < 5 ms |
|  | Read dir | 0.127 ms per directory |
|  | Metadata | 0.005 ms per file |
|  | Scan time (no waits) | 0.20 ms |
|  | Waits | 0.00 s |
| **Reader** | Active time | 6.5 ms |
|  | Reads | 65 |
|  | File open | 0.046 ms per open |
|  | Metadata | 0.0012 ms per call |
|  | Data read | 0.556 ms per read |
|  | Work per file (open + metadata + read) | 2.824 ms |
|  | Read throughput / IOPS | 2,882 MB/s / 1,801 reads/s |
|  | Wait: reader thread / memory / channel send | 0.000 / 0.000 / 0.000 s |
|  | Waits per file | 0.000 ms (0% of reader time) |
| **Uploader** | Active time | 9.46 s |
|  | Requests | 65 |
|  | Overall throughput | 92.3 Mbps |
|  | Request | 5,919.4 ms per request |
|  | Speed per request | 2.27 Mbps |
|  | Requests in flight (avg) | 40.7 |
|  | Wait: upload thread / bandwidth limit | 0.27 / 0.21 s |
|  | Failed chunks per run | 0, 0, 0, 0 (4 of 4 runs clean) |
| **Time per file** | Reader: read | 2.824 ms |
|  | Reader: waits | 0.0 ms |
|  | Uploader: network calls | 29,597.0 ms |
|  | Uploader: waits | 36.5 ms |

## 32MB files

4 files, about 100 MB.

| Stage | Metric | Value |
| --- | --- | ---: |
| **Scanner** | Active time | < 5 ms |
|  | Read dir | 0.115 ms per directory |
|  | Metadata | 0.005 ms per file |
|  | Scan time (no waits) | 0.14 ms |
|  | Waits | 0.00 s |
| **Reader** | Active time | 9.9 ms |
|  | Reads | 67 |
|  | File open | 0.044 ms per open |
|  | Metadata | 0.0011 ms per call |
|  | Data read | 0.398 ms per read |
|  | Work per file (open + metadata + read) | 6.717 ms |
|  | Read throughput / IOPS | 4,800 MB/s / 2,513 reads/s |
|  | Wait: reader thread / memory / channel send | 0.000 / 0.000 / 0.000 s |
|  | Waits per file | 0.000 ms (0% of reader time) |
| **Uploader** | Active time | 11.53 s |
|  | Requests | 67 |
|  | Overall throughput | 93.1 Mbps |
|  | Request | 8,556.1 ms per request |
|  | Speed per request | 1.87 Mbps |
|  | Requests in flight (avg) | 49.8 |
|  | Wait: upload thread / bandwidth limit | 1.23 / 0.11 s |
|  | Failed chunks per run | 0, 0, 0, 0 (4 of 4 runs clean) |
| **Time per file** | Reader: read | 6.717 ms |
|  | Reader: waits | 0.0 ms |
|  | Uploader: network calls | 143,313.9 ms |
|  | Uploader: waits | 330.3 ms |

## Summary

- **Scanner:** never the limit (about 1.6 s of file system work for 204,800 files, milliseconds for big files).
- **Reader:** opening files dominates for small files (about 0.09 ms each); readers mostly wait for the uploader stage. Never the limit for upload.
- **Uploader:** the link (about 95 Mbps) is the limit from 16 KB chunks up. Below 16 KB, the number of requests is the limit.
- **Chunk size:** 512 KB is the best balance: as fast as 128 KB within the noise, steadier (std dev 1.7 vs 6.5 Mbps in the alternating test), and 4× fewer requests. 2 MB is about 2–3% slower with 4× fewer requests again.
