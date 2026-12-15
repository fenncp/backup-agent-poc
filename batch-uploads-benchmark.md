# Benchmark report: batch uploads

Batch uploads join chunks (also from different files) into one request once they reach `batch_size_kb`. This report compares `batch_uploads = true`, `batch_size_kb = 512` with one request per chunk (`batch_uploads = false`).

## Setup

|  | One request per chunk | Batch uploads |
| --- | --- | --- |
| Settings | 64 readers, 64 uploaders, 2 MB chunks, 16 GB memory, no bandwidth limit | same, `batch_uploads = true`, `batch_size_kb = 512` |
| File sizes | 512B – 32MB, about 100 MB each | same |
| Runs | 1 first run + 3 repeats per size, median of clean runs | same |

Batching only joins chunks smaller than the batch size. Files of 512KB and bigger already send chunks of 512 KB or more, so batching only joins their small last chunk (the test files are a few bytes over their nominal size) with the next chunk.

## Overview

Batch uploads (512 KB) runs. The one request per chunk numbers are in the per-file-size sections.

| File size | Files | Reader IOPS | Reader MB/s | Per-request Mbps | Upload Mbps | Total time (s) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 512B | 204,800 | 304,149 | 149 | 2.42 | 96.5 | 8.9 |
| 1KB | 102,400 | 308,417 | 302 | 1.79 | 96.4 | 8.9 |
| 4KB | 25,600 | 201,641 | 788 | 1.71 | 96.5 | 8.7 |
| 16KB | 6,400 | 148,020 | 2,313 | 1.65 | 94.1 | 8.9 |
| 64KB | 1,600 | 71,975 | 4,499 | 1.65 | 94.6 | 8.9 |
| 128KB | 800 | 38,863 | 4,858 | 1.64 | 94.9 | 8.8 |
| 512KB | 200 | 7,210 | 3,605 | 1.65 | 93.8 | 9.0 |
| 1MB | 100 | 2,273 | 2,273 | 1.74 | 94.0 | 8.9 |
| 2MB | 51 | 2,084 | 2,217 | 2.36 | 92.3 | 9.1 |
| 8MB | 13 | 1,550 | 2,479 | 2.31 | 92.7 | 9.4 |
| 32MB | 4 | 2,684 | 5,129 | 1.86 | 93.1 | 11.5 |

- **Reader IOPS** = reads / summed read-call time: read calls per second for one reader (one chunk per call), no file open, no waits.
- **Per-request Mbps** = speed of one request = data / summed request time. **Upload Mbps** = the whole stage = data / uploader active (wall-clock) time, so about per-request Mbps × requests in flight.
- **Reader MB/s** = data / summed read-call time: disk or page-cache throughput of one read call (one chunk), no file open, no waits. The test files were read many times, so most reads likely came from the page cache. Small chunks are slower because each call has a fixed cost (about 0.004 ms).
- **Total time** = whole run, wall clock: scan, read and upload.
- Medians leave out runs with failed chunks. With batching no run had a failed chunk.

## Charts

### File size vs overall upload throughput

<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 760 420" width="760" height="420"><rect width="760" height="420" rx="8" fill="#ffffff" stroke="#e7e7e7"/><text x="16.0" y="26.0" fill="#191919" font-size="14" text-anchor="start" font-family="-apple-system,system-ui,sans-serif" font-weight="600">File size vs overall upload throughput</text><text x="16.0" y="44.0" fill="#666666" font-size="11" text-anchor="start" font-family="-apple-system,system-ui,sans-serif" >Real Azure, 64 uploaders, no bandwidth limit. Data uploaded / uploader active time. Median of clean runs.</text><line x1="16" x2="30" y1="58" y2="58" stroke="#257de0" stroke-width="2"/><text x="36.0" y="62.0" fill="#666666" font-size="11" text-anchor="start" font-family="-apple-system,system-ui,sans-serif" >Batch uploads, 512 KB</text><line x1="176.20000000000002" x2="190.20000000000002" y1="58" y2="58" stroke="#f47230" stroke-width="2"/><text x="196.2" y="62.0" fill="#666666" font-size="11" text-anchor="start" font-family="-apple-system,system-ui,sans-serif" >One request per chunk</text><line x1="70" x2="730" y1="364.0" y2="364.0" stroke="#c2c2c2"/><text x="62.0" y="368.0" fill="#666666" font-size="11" text-anchor="end" font-family="-apple-system,system-ui,sans-serif" >0</text><line x1="70" x2="730" y1="305.2" y2="305.2" stroke="#e7e7e7"/><text x="62.0" y="309.2" fill="#666666" font-size="11" text-anchor="end" font-family="-apple-system,system-ui,sans-serif" >20</text><line x1="70" x2="730" y1="246.4" y2="246.4" stroke="#e7e7e7"/><text x="62.0" y="250.4" fill="#666666" font-size="11" text-anchor="end" font-family="-apple-system,system-ui,sans-serif" >40</text><line x1="70" x2="730" y1="187.6" y2="187.6" stroke="#e7e7e7"/><text x="62.0" y="191.6" fill="#666666" font-size="11" text-anchor="end" font-family="-apple-system,system-ui,sans-serif" >60</text><line x1="70" x2="730" y1="128.8" y2="128.8" stroke="#e7e7e7"/><text x="62.0" y="132.8" fill="#666666" font-size="11" text-anchor="end" font-family="-apple-system,system-ui,sans-serif" >80</text><line x1="70" x2="730" y1="70.0" y2="70.0" stroke="#e7e7e7"/><text x="62.0" y="74.0" fill="#666666" font-size="11" text-anchor="end" font-family="-apple-system,system-ui,sans-serif" >100</text><text x="70.0" y="382.0" fill="#666666" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >512B</text><text x="193.8" y="382.0" fill="#666666" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >4KB</text><text x="276.2" y="382.0" fill="#666666" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >16KB</text><text x="358.8" y="382.0" fill="#666666" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >64KB</text><text x="482.5" y="382.0" fill="#666666" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >512KB</text><text x="565.0" y="382.0" fill="#666666" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >2MB</text><text x="730.0" y="382.0" fill="#666666" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >32MB</text><text x="400.0" y="410.0" fill="#666666" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >File size (log scale)</text><text x="0.0" y="0.0" fill="#666666" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" transform="translate(18,217.0) rotate(-90)">Overall Mbps, all 64 uploaders</text><path fill="none" stroke="#257de0" stroke-width="2" d="M70.0,80.2 L111.2,80.6 L193.8,80.2 L276.2,87.2 L358.8,85.9 L400.0,84.9 L482.5,88.4 L523.8,87.8 L565.0,92.5 L647.5,91.5 L730.0,90.2"/><circle cx="70.0" cy="80.2" r="4.5" fill="#257de0" stroke="#ffffff" stroke-width="2"/><text x="80.0" y="72.2" fill="#191919" font-size="11" text-anchor="start" font-family="-apple-system,system-ui,sans-serif" >96.5</text><circle cx="111.2" cy="80.6" r="4.5" fill="#257de0" stroke="#ffffff" stroke-width="2"/><circle cx="193.8" cy="80.2" r="4.5" fill="#257de0" stroke="#ffffff" stroke-width="2"/><circle cx="276.2" cy="87.2" r="4.5" fill="#257de0" stroke="#ffffff" stroke-width="2"/><text x="276.2" y="77.2" fill="#191919" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >94.1</text><circle cx="358.8" cy="85.9" r="4.5" fill="#257de0" stroke="#ffffff" stroke-width="2"/><circle cx="400.0" cy="84.9" r="4.5" fill="#257de0" stroke="#ffffff" stroke-width="2"/><circle cx="482.5" cy="88.4" r="4.5" fill="#257de0" stroke="#ffffff" stroke-width="2"/><circle cx="523.8" cy="87.8" r="4.5" fill="#257de0" stroke="#ffffff" stroke-width="2"/><circle cx="565.0" cy="92.5" r="4.5" fill="#257de0" stroke="#ffffff" stroke-width="2"/><circle cx="647.5" cy="91.5" r="4.5" fill="#257de0" stroke="#ffffff" stroke-width="2"/><circle cx="730.0" cy="90.2" r="4.5" fill="#257de0" stroke="#ffffff" stroke-width="2"/><path fill="none" stroke="#f47230" stroke-width="2" d="M70.0,341.9 L111.2,320.6 L193.8,197.6 L276.2,91.3 L358.8,85.3 L400.0,81.2 L482.5,84.2 L523.8,95.2 L565.0,95.9 L647.5,92.8 L730.0,90.2"/><circle cx="70.0" cy="341.9" r="4.5" fill="#f47230" stroke="#ffffff" stroke-width="2"/><text x="80.0" y="357.9" fill="#191919" font-size="11" text-anchor="start" font-family="-apple-system,system-ui,sans-serif" >7.5</text><circle cx="111.2" cy="320.6" r="4.5" fill="#f47230" stroke="#ffffff" stroke-width="2"/><text x="111.2" y="340.6" fill="#191919" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >14.8</text><circle cx="193.8" cy="197.6" r="4.5" fill="#f47230" stroke="#ffffff" stroke-width="2"/><text x="193.8" y="217.6" fill="#191919" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >56.6</text><circle cx="276.2" cy="91.3" r="4.5" fill="#f47230" stroke="#ffffff" stroke-width="2"/><circle cx="358.8" cy="85.3" r="4.5" fill="#f47230" stroke="#ffffff" stroke-width="2"/><circle cx="400.0" cy="81.2" r="4.5" fill="#f47230" stroke="#ffffff" stroke-width="2"/><circle cx="482.5" cy="84.2" r="4.5" fill="#f47230" stroke="#ffffff" stroke-width="2"/><circle cx="523.8" cy="95.2" r="4.5" fill="#f47230" stroke="#ffffff" stroke-width="2"/><circle cx="565.0" cy="95.9" r="4.5" fill="#f47230" stroke="#ffffff" stroke-width="2"/><circle cx="647.5" cy="92.8" r="4.5" fill="#f47230" stroke="#ffffff" stroke-width="2"/><circle cx="730.0" cy="90.2" r="4.5" fill="#f47230" stroke="#ffffff" stroke-width="2"/></svg>

With batching, every file size uploads at the link speed. Without it, speed falls below 16 KB because each request has a fixed cost of about 35 ms.

### File size vs number of requests

<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 760 420" width="760" height="420"><rect width="760" height="420" rx="8" fill="#ffffff" stroke="#e7e7e7"/><text x="16.0" y="26.0" fill="#191919" font-size="14" text-anchor="start" font-family="-apple-system,system-ui,sans-serif" font-weight="600">File size vs number of requests (about 100 MB per file size)</text><text x="16.0" y="44.0" fill="#666666" font-size="11" text-anchor="start" font-family="-apple-system,system-ui,sans-serif" >One request per chunk vs batch uploads (512 KB). Fewer requests = less fixed cost per request.</text><line x1="16" x2="30" y1="58" y2="58" stroke="#257de0" stroke-width="2"/><text x="36.0" y="62.0" fill="#666666" font-size="11" text-anchor="start" font-family="-apple-system,system-ui,sans-serif" >Batch uploads, 512 KB</text><line x1="176.20000000000002" x2="190.20000000000002" y1="58" y2="58" stroke="#f47230" stroke-width="2"/><text x="196.2" y="62.0" fill="#666666" font-size="11" text-anchor="start" font-family="-apple-system,system-ui,sans-serif" >One request per chunk</text><line x1="70" x2="730" y1="364.0" y2="364.0" stroke="#c2c2c2"/><text x="62.0" y="368.0" fill="#666666" font-size="11" text-anchor="end" font-family="-apple-system,system-ui,sans-serif" >10</text><line x1="70" x2="730" y1="305.2" y2="305.2" stroke="#e7e7e7"/><text x="62.0" y="309.2" fill="#666666" font-size="11" text-anchor="end" font-family="-apple-system,system-ui,sans-serif" >100</text><line x1="70" x2="730" y1="246.4" y2="246.4" stroke="#e7e7e7"/><text x="62.0" y="250.4" fill="#666666" font-size="11" text-anchor="end" font-family="-apple-system,system-ui,sans-serif" >1,000</text><line x1="70" x2="730" y1="187.6" y2="187.6" stroke="#e7e7e7"/><text x="62.0" y="191.6" fill="#666666" font-size="11" text-anchor="end" font-family="-apple-system,system-ui,sans-serif" >10,000</text><line x1="70" x2="730" y1="128.8" y2="128.8" stroke="#e7e7e7"/><text x="62.0" y="132.8" fill="#666666" font-size="11" text-anchor="end" font-family="-apple-system,system-ui,sans-serif" >100,000</text><line x1="70" x2="730" y1="70.0" y2="70.0" stroke="#e7e7e7"/><text x="62.0" y="74.0" fill="#666666" font-size="11" text-anchor="end" font-family="-apple-system,system-ui,sans-serif" >1,000,000</text><text x="70.0" y="382.0" fill="#666666" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >512B</text><text x="193.8" y="382.0" fill="#666666" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >4KB</text><text x="276.2" y="382.0" fill="#666666" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >16KB</text><text x="358.8" y="382.0" fill="#666666" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >64KB</text><text x="482.5" y="382.0" fill="#666666" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >512KB</text><text x="565.0" y="382.0" fill="#666666" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >2MB</text><text x="730.0" y="382.0" fill="#666666" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >32MB</text><text x="400.0" y="410.0" fill="#666666" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >File size (log scale)</text><text x="0.0" y="0.0" fill="#666666" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" transform="translate(18,217.0) rotate(-90)">Requests (log scale)</text><path fill="none" stroke="#257de0" stroke-width="2" d="M70.0,287.2 L111.2,287.4 L193.8,287.5 L276.2,287.5 L358.8,287.5 L400.0,287.5 L482.5,287.5 L523.8,305.2 L565.0,322.6 L647.5,321.4 L730.0,316.4"/><circle cx="70.0" cy="287.2" r="4.5" fill="#257de0" stroke="#ffffff" stroke-width="2"/><text x="80.0" y="279.2" fill="#191919" font-size="11" text-anchor="start" font-family="-apple-system,system-ui,sans-serif" >202</text><circle cx="111.2" cy="287.4" r="4.5" fill="#257de0" stroke="#ffffff" stroke-width="2"/><circle cx="193.8" cy="287.5" r="4.5" fill="#257de0" stroke="#ffffff" stroke-width="2"/><circle cx="276.2" cy="287.5" r="4.5" fill="#257de0" stroke="#ffffff" stroke-width="2"/><circle cx="358.8" cy="287.5" r="4.5" fill="#257de0" stroke="#ffffff" stroke-width="2"/><circle cx="400.0" cy="287.5" r="4.5" fill="#257de0" stroke="#ffffff" stroke-width="2"/><circle cx="482.5" cy="287.5" r="4.5" fill="#257de0" stroke="#ffffff" stroke-width="2"/><circle cx="523.8" cy="305.2" r="4.5" fill="#257de0" stroke="#ffffff" stroke-width="2"/><circle cx="565.0" cy="322.6" r="4.5" fill="#257de0" stroke="#ffffff" stroke-width="2"/><circle cx="647.5" cy="321.4" r="4.5" fill="#257de0" stroke="#ffffff" stroke-width="2"/><circle cx="730.0" cy="316.4" r="4.5" fill="#257de0" stroke="#ffffff" stroke-width="2"/><path fill="none" stroke="#f47230" stroke-width="2" d="M70.0,110.5 L111.2,128.2 L193.8,163.6 L276.2,199.0 L358.8,234.4 L400.0,252.1 L482.5,287.5 L523.8,305.2 L565.0,306.8 L647.5,316.2 L730.0,315.4"/><circle cx="70.0" cy="110.5" r="4.5" fill="#f47230" stroke="#ffffff" stroke-width="2"/><text x="80.0" y="102.5" fill="#191919" font-size="11" text-anchor="start" font-family="-apple-system,system-ui,sans-serif" >204,800</text><circle cx="111.2" cy="128.2" r="4.5" fill="#f47230" stroke="#ffffff" stroke-width="2"/><circle cx="193.8" cy="163.6" r="4.5" fill="#f47230" stroke="#ffffff" stroke-width="2"/><circle cx="276.2" cy="199.0" r="4.5" fill="#f47230" stroke="#ffffff" stroke-width="2"/><text x="276.2" y="219.0" fill="#191919" font-size="11" text-anchor="middle" font-family="-apple-system,system-ui,sans-serif" >6,400</text><circle cx="358.8" cy="234.4" r="4.5" fill="#f47230" stroke="#ffffff" stroke-width="2"/><circle cx="400.0" cy="252.1" r="4.5" fill="#f47230" stroke="#ffffff" stroke-width="2"/><circle cx="482.5" cy="287.5" r="4.5" fill="#f47230" stroke="#ffffff" stroke-width="2"/><circle cx="523.8" cy="305.2" r="4.5" fill="#f47230" stroke="#ffffff" stroke-width="2"/><circle cx="565.0" cy="306.8" r="4.5" fill="#f47230" stroke="#ffffff" stroke-width="2"/><circle cx="647.5" cy="316.2" r="4.5" fill="#f47230" stroke="#ffffff" stroke-width="2"/><circle cx="730.0" cy="315.4" r="4.5" fill="#f47230" stroke="#ffffff" stroke-width="2"/></svg>

With batching, every file size up to 512KB sends about 200 requests for 100 MB, instead of one per file (up to 204,800). Bigger files send about the same number, a little fewer with batching because the tiny last chunks are joined (2MB: 94 → 50, 8MB: 65 → 53).

## Per file size

### 512B files

204,800 files, about 100 MB.

| Metric | One request per chunk | Batch uploads |
| --- | ---: | ---: |
| Overall throughput (Mbps) | 7.5 | 96.5 |
| Uploader active time (s) | 112.40 | 8.74 |
| Requests | 204,800 | 202 |
| Data per request (KB) | 0.503 | 510 |
| Request (ms per request) | 35.1 | 1,731.7 |
| Network time, all requests (s) | 7,186 | 350 |
| Speed per request (Mbps) | 0.12 | 2.42 |
| Requests in flight (avg) | 63.9 | 40.4 |
| Wait for upload thread (s) | 111.82 | 0.65 |
| Wait for bandwidth limit (s) | 0.00 | 0.00 |
| Reader active time (s) | 112.36 | 6.96 |
| Reader: read time, all files (s) | 19.75 | 21.25 |
| Reader: channel send wait (s) | 7,131.8 | 163.5 |
| Whole run (s) | 112.52 | 8.94 |

### 1KB files

102,400 files, about 100 MB.

| Metric | One request per chunk | Batch uploads |
| --- | ---: | ---: |
| Overall throughput (Mbps) | 14.8 | 96.4 |
| Uploader active time (s) | 56.94 | 8.73 |
| Requests | 102,400 | 201 |
| Data per request (KB) | 1.00 | 511 |
| Request (ms per request) | 35.5 | 2,332.6 |
| Network time, all requests (s) | 3,639 | 469 |
| Speed per request (Mbps) | 0.23 | 1.79 |
| Requests in flight (avg) | 63.9 | 53.1 |
| Wait for upload thread (s) | 56.64 | 3.83 |
| Wait for bandwidth limit (s) | 0.00 | 0.00 |
| Reader active time (s) | 56.88 | 6.87 |
| Reader: read time, all files (s) | 9.53 | 10.86 |
| Reader: channel send wait (s) | 3,606.4 | 304.0 |
| Whole run (s) | 57.02 | 8.90 |

### 4KB files

25,600 files, about 100 MB.

| Metric | One request per chunk | Batch uploads |
| --- | ---: | ---: |
| Overall throughput (Mbps) | 56.6 | 96.5 |
| Uploader active time (s) | 14.83 | 8.70 |
| Requests | 25,600 | 200 |
| Data per request (KB) | 4.00 | 512 |
| Request (ms per request) | 37.0 | 2,459.5 |
| Network time, all requests (s) | 946 | 492 |
| Speed per request (Mbps) | 0.89 | 1.71 |
| Requests in flight (avg) | 63.8 | 56.4 |
| Wait for upload thread (s) | 14.72 | 6.24 |
| Wait for bandwidth limit (s) | 0.08 | 0.00 |
| Reader active time (s) | 14.78 | 6.76 |
| Reader: read time, all files (s) | 1.89 | 2.15 |
| Reader: channel send wait (s) | 935.4 | 401.5 |
| Whole run (s) | 14.86 | 8.75 |

### 16KB files

6,400 files, about 100 MB.

| Metric | One request per chunk | Batch uploads |
| --- | ---: | ---: |
| Overall throughput (Mbps) | 92.8 | 94.1 |
| Uploader active time (s) | 9.05 | 8.91 |
| Requests | 6,400 | 200 |
| Data per request (KB) | 16.0 | 512 |
| Request (ms per request) | 86.8 | 2,540.0 |
| Network time, all requests (s) | 555 | 508 |
| Speed per request (Mbps) | 1.51 | 1.65 |
| Requests in flight (avg) | 61.7 | 57.2 |
| Wait for upload thread (s) | 8.55 | 6.98 |
| Wait for bandwidth limit (s) | 0.09 | 0.00 |
| Reader active time (s) | 8.56 | 6.99 |
| Reader: read time, all files (s) | 0.42 | 0.52 |
| Reader: channel send wait (s) | 543.1 | 437.4 |
| Whole run (s) | 9.06 | 8.92 |

### 64KB files

1,600 files, about 100 MB.

| Metric | One request per chunk | Batch uploads |
| --- | ---: | ---: |
| Overall throughput (Mbps) | 94.8 | 94.6 |
| Uploader active time (s) | 8.85 | 8.87 |
| Requests | 1,600 | 200 |
| Data per request (KB) | 64.0 | 512 |
| Request (ms per request) | 336.4 | 2,541.1 |
| Network time, all requests (s) | 538 | 508 |
| Speed per request (Mbps) | 1.56 | 1.65 |
| Requests in flight (avg) | 60.9 | 58.2 |
| Wait for upload thread (s) | 8.21 | 7.02 |
| Wait for bandwidth limit (s) | 0.04 | 0.02 |
| Reader active time (s) | 8.14 | 6.96 |
| Reader: read time, all files (s) | 0.12 | 0.14 |
| Reader: channel send wait (s) | 509.5 | 428.7 |
| Whole run (s) | 8.86 | 8.88 |

### 128KB files

800 files, about 100 MB.

| Metric | One request per chunk | Batch uploads |
| --- | ---: | ---: |
| Overall throughput (Mbps) | 96.2 | 94.9 |
| Uploader active time (s) | 8.72 | 8.84 |
| Requests | 800 | 200 |
| Data per request (KB) | 128 | 512 |
| Request (ms per request) | 663.1 | 2,554.1 |
| Network time, all requests (s) | 530 | 511 |
| Speed per request (Mbps) | 1.58 | 1.64 |
| Requests in flight (avg) | 61.4 | 57.5 |
| Wait for upload thread (s) | 7.97 | 7.04 |
| Wait for bandwidth limit (s) | 0.05 | 0.06 |
| Reader active time (s) | 7.79 | 6.88 |
| Reader: read time, all files (s) | 0.07 | 0.08 |
| Reader: channel send wait (s) | 477.2 | 419.1 |
| Whole run (s) | 8.72 | 8.84 |

### 512KB files

200 files, about 100 MB.

| Metric | One request per chunk | Batch uploads |
| --- | ---: | ---: |
| Overall throughput (Mbps) | 95.2 | 93.8 |
| Uploader active time (s) | 8.81 | 8.95 |
| Requests | 200 | 200 |
| Data per request (KB) | 512 | 512 |
| Request (ms per request) | 2,575.4 | 2,536.7 |
| Network time, all requests (s) | 515 | 507 |
| Speed per request (Mbps) | 1.63 | 1.65 |
| Requests in flight (avg) | 58.2 | 57.5 |
| Wait for upload thread (s) | 7.10 | 7.04 |
| Wait for bandwidth limit (s) | 0.11 | 0.07 |
| Reader active time (s) | 6.39 | 6.36 |
| Reader: read time, all files (s) | 0.05 | 0.04 |
| Reader: channel send wait (s) | 317.4 | 314.2 |
| Whole run (s) | 8.82 | 8.95 |

### 1MB files

100 files, about 100 MB.

| Metric | One request per chunk | Batch uploads |
| --- | ---: | ---: |
| Overall throughput (Mbps) | 91.4 | 94.0 |
| Uploader active time (s) | 9.18 | 8.93 |
| Requests | 100 | 100 |
| Data per request (KB) | 1,024 | 1,024 |
| Request (ms per request) | 4,828.9 | 4,822.7 |
| Network time, all requests (s) | 483 | 482 |
| Speed per request (Mbps) | 1.74 | 1.74 |
| Requests in flight (avg) | 52.4 | 53.9 |
| Wait for upload thread (s) | 5.79 | 5.67 |
| Wait for bandwidth limit (s) | 0.15 | 0.17 |
| Reader active time (s) | 4.18 | 4.12 |
| Reader: read time, all files (s) | 0.05 | 0.05 |
| Reader: channel send wait (s) | 54.9 | 48.9 |
| Whole run (s) | 9.18 | 8.93 |

### 2MB files

51 files, about 100 MB.

| Metric | One request per chunk | Batch uploads |
| --- | ---: | ---: |
| Overall throughput (Mbps) | 91.2 | 92.3 |
| Uploader active time (s) | 9.20 | 9.09 |
| Requests | 94 | 50 |
| Data per request (KB) | 1,089 | 2,028 |
| Request (ms per request) | 3,771.7 | 7,113.9 |
| Network time, all requests (s) | 355 | 356 |
| Speed per request (Mbps) | 2.37 | 2.36 |
| Requests in flight (avg) | 38.9 | 39.1 |
| Wait for upload thread (s) | 0.41 | 0.00 |
| Wait for bandwidth limit (s) | 0.21 | 0.17 |
| Reader active time (s) | 0.30 | 0.01 |
| Reader: read time, all files (s) | 0.05 | 0.05 |
| Reader: channel send wait (s) | 2.4 | 0.0 |
| Whole run (s) | 9.20 | 9.09 |

### 8MB files

13 files, about 100 MB.

| Metric | One request per chunk | Batch uploads |
| --- | ---: | ---: |
| Overall throughput (Mbps) | 92.3 | 92.7 |
| Uploader active time (s) | 9.46 | 9.41 |
| Requests | 65 | 53 |
| Data per request (KB) | 1,638 | 2,009 |
| Request (ms per request) | 5,919.4 | 7,133.2 |
| Network time, all requests (s) | 385 | 378 |
| Speed per request (Mbps) | 2.27 | 2.31 |
| Requests in flight (avg) | 40.7 | 40.2 |
| Wait for upload thread (s) | 0.27 | 0.00 |
| Wait for bandwidth limit (s) | 0.21 | 0.17 |
| Reader active time (s) | 0.01 | 0.01 |
| Reader: read time, all files (s) | 0.04 | 0.04 |
| Reader: channel send wait (s) | 0.0 | 0.0 |
| Whole run (s) | 9.46 | 9.42 |

### 32MB files

4 files, about 100 MB.

| Metric | One request per chunk | Batch uploads |
| --- | ---: | ---: |
| Overall throughput (Mbps) | 93.1 | 93.1 |
| Uploader active time (s) | 11.53 | 11.53 |
| Requests | 67 | 64 |
| Data per request (KB) | 1,956 | 2,032 |
| Request (ms per request) | 8,556.1 | 9,024.8 |
| Network time, all requests (s) | 573 | 578 |
| Speed per request (Mbps) | 1.87 | 1.86 |
| Requests in flight (avg) | 49.8 | 50.2 |
| Wait for upload thread (s) | 1.23 | 0.53 |
| Wait for bandwidth limit (s) | 0.11 | 0.14 |
| Reader active time (s) | 0.01 | 0.01 |
| Reader: read time, all files (s) | 0.03 | 0.03 |
| Reader: channel send wait (s) | 0.0 | 0.0 |
| Whole run (s) | 11.53 | 11.53 |

Summed times (network time, waits, read time) are added up over parallel tasks, so they can be longer than the run.

## Summary

- **Batching makes small files as fast as big files:** 92.3–96.5 Mbps for every file size, against 7.5 Mbps for 512B without it.
- **512B files:** the run is 13× faster (113 s → 8.9 s) and sends about 1,000× fewer requests.
- **No failed chunks** with batching. Without it, 512B and 1KB runs lost a few chunks to connection errors.
- **Next limit:** the link (about 95 Mbps). With batching the reader still waits for the uploads at every size up to 1MB (channel send wait).
