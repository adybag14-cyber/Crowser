# Memory after HTTP bursts

The [Linux probe](../../tests/burst_memory.py) sends five successive bursts. Each opens 200 simultaneous loopback connections, sends five Markdown requests per connection and checks every response. After each burst, the client closes the connections, waits 350 ms and reads VmRSS from procfs. It measures again after another two seconds. This is a short workload with 5,000 responses. The sample does not measure peak usage or long-term growth.

## Listener RSS in MiB

| Build | Burst 1 | Burst 2 | Burst 3 | Burst 4 | Burst 5 | Idle | Four workers, idle |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [0.2.1 native](rss021.json) | 14.4 | 15.7 | 15.8 | 15.8 | 15.8 | 15.8 | 37.4 |
| [0.2.2 before listener fix](rss-before.json) | 210.9 | 239.0 | 239.3 | 239.3 | 239.3 | 239.3 | 68.9 |
| [0.2.2 native](rss022.json) | 20.1 | 19.2 | 19.4 | 18.7 | 18.7 | 18.7 | 63.4 |
| [0.2.2 portable musl](rss-musl022.json) | 15.2 | 14.3 | 14.1 | 14.4 | 14.2 | 14.2 | 46.4 |

The last column sums the worker processes' RSS, counting shared pages once per process. The first six measurements cover only the parent service. RSS includes executable pages and allocator caches. It differs from unique physical memory and the amount of live application data.

The [first candidate](https://github.com/adybag14-cyber/Crowser/tree/9e3dbc08477c6ddbc4feb989e9e5e564fcaeee96) switched Linux allocations to mimalloc. The listener retained substantial free memory after connection threads ended. The [shipping code](https://github.com/adybag14-cyber/Crowser/commit/fea22f6f1a186e6a2c2cc820e580769ad28c3801) requests immediate purging in that process unless the user has already provided `MIMALLOC_PURGE_DELAY`. Separate page workers retain their own allocation policy. The listener returned close to its earlier footprint. The final native workers still retained 26 MiB more than the four 0.2.1 workers in this test.

## Repeat

Run the following command on Linux from the repository root. The script starts a fresh server, removes inherited allocator variables for the experiment, and terminates its own process when done. Each JSON file records the binary digest and samples in bytes.

```sh
python3 tests/burst_memory.py ./target/release/crowser --out /tmp/crowser-burst.json
```
