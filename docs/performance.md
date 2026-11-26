# Performance

A release build on the x86-64 Debian 13 cloud machine transferred a 1,024 MiB sparse, zero-filled source file over IPv4 loopback in **4.646 seconds (220.4 MiB/s)**. This single run includes source hashing, a real TLS handshake and sender proof, QUIC streaming, receiver hashing, disk synchronization and no-clobber publication. Sender and receiver ran in one process. The benchmark excludes file selection, human approval, interface rendering and initial source creation. Sparse input, OS caches and loopback materially affect the result.

A separate CLI receiver showed **5,004 KiB resident** in Linux `/proc/<pid>/status` immediately after advertising its connection code. This is a point-in-time CLI observation. A two-process transfer of 4 MiB of random data also passed an independent SHA-256 comparison.

Reproduce with `cargo run --release -p droplink --example bench -- 1024`. Run several times on the same filesystem, report variability, and compare on the same connection, hardware, file and power settings when testing over Wi-Fi or Ethernet. A test sender attempted the LocalSend v2 HTTPS preparation request with the receiver certificate pinned and a client certificate. The receiver returned HTTP 403 before uploading, so there is no head-to-head transfer throughput result.



## Graphical clients

The following single-run comparison used native release DEBs, a Debian 13 container, an Xvfb display and software rendering on the same x86-64 host. Each app ran alone with a visible window. After a 12-second settling period, five samples were taken at two-second intervals. Memory includes the app and its child processes. PSS apportions shared pages. Summed RSS can count them more than once.

| Client | Processes | Median PSS | Median summed RSS | CPU over 10 seconds (% of one core) |
| --- | ---: | ---: | ---: | ---: |
| DropLink 0.1.0 | 3 | 349.0 MiB | 529.0 MiB | 0.40% |
| LocalSend 1.19.0 | 1 | 245.6 MiB | 274.4 MiB | 39.25% |

DropLink used about 103 MiB more proportional memory in this configuration. The CPU measurements include each client's foreground rendering on a virtual display. A physical GPU, different WebKit release or longer observation window could materially change them. These numbers do not establish performance on Windows, iOS, or a Wi-Fi link.
