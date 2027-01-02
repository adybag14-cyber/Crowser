# Memory on 0.3.3 and 0.3.4

The original driver stopped twice on navigation away from Preact in 0.3.3. The browser tried to reuse a connection that the server had closed during JavaScript work. The [reproduction](../idle-navigation.mjs) exercises that behavior separately.

For this additional comparison only, the local fixture server kept connections open for 60 seconds for both builds. All operations, row checks, geometry and sampling points stayed the same. The [three-browser test](current/PROCESS-MEMORY.md) uses the original server settings.

Each number is median process-tree proportional set size in MiB across three fresh browser processes. Last is the sample after 96 list replacements or eight cycles of four framework operations. Peak is the largest observed sample through the final operation in each process. Shorter spikes may be missed.

| Task | 0.3.3 last | 0.3.4 last | Change | 0.3.3 peak | 0.3.4 peak | 0.3.3 closed | 0.3.4 closed |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| mount | 105.02 | 78.14 | -25.6% | 105.35 | 103.69 | 53.02 | 58.15 |
| template | 101.77 | 77.30 | -24.0% | 102.16 | 102.17 | 53.72 | 58.71 |
| react | 141.01 | 128.10 | -9.2% | 141.89 | 137.68 | 59.81 | 66.55 |
| preact | 113.67 | 127.38 | +12.1% | 149.96 | 134.42 | 56.21 | 63.26 |
| vue | 129.25 | 123.38 | -4.5% | 129.75 | 130.99 | 58.26 | 64.49 |
| svelte | 112.71 | 116.33 | +3.2% | 115.52 | 116.33 | 59.45 | 64.65 |

[0.3.3 samples](../0.3.3/current/crowser-keepalive.json) · [0.3.4 samples](current/crowser-keepalive.json) · [Driver](../memory_pair.py)
