# Crowser 0.3.4 rendering measurements

All three browsers ran on Linux x64 with the same Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz. These are local measurements with native CPU targeting for Crowser. The public Chrome 159 WPT run supplies the standards reference only. The portable builds target more CPUs.

[Interactive viewer](explorer.html) · [Collection budget study](TUNING.md) · [Timing intervals](current/README.md) · [Process memory](current/PROCESS-MEMORY.md) · [Linux musl x64 package](linux-musl-x64/README.md)

## Change from 0.3.3

Direct release pairs alternate execution order. The totals sum five operation medians in milliseconds. They are descriptive and use a separate seed sequence from the three-browser trials.

| Framework | 0.3.3 | 0.3.4 | Change | Faster | Slower | Inconclusive |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| React | 844.94 | 684.56 | -19.0% | 5 | 0 | 0 |
| Preact | 635.53 | 469.75 | -26.1% | 3 | 1 | 1 |
| Vue | 333.12 | 292.15 | -12.3% | 3 | 1 | 1 |
| Svelte | 355.77 | 324.87 | -8.7% | 1 | 1 | 3 |

Of nine other interactions, 3 were faster, 0 slower and 6 inconclusive.

[All direct framework pairs](PAIRED.md) · [Other direct pairs](PAIRED-INTERACTIONS.md) · [Earlier three-browser trial](../0.3.3/current/README.md)

## Three-browser measurements

Times are medians in milliseconds, including protocol communication. Faster and slower refer to Crowser. A verdict requires a 95% paired bootstrap interval entirely on one side of equality. A lower median alone can be inconclusive. Each result stands on its own. There is no correction for multiple comparisons.

### Frameworks

Each of the 12 balanced rounds loads a production bundle in a fresh browser context. The runner verifies every field and the geometry of the 1,000-row list. It also verifies the remaining rows after filtering. [Raw samples](current/frameworks.json) · [Driver](../frameworks.mjs)

| Task | Crowser 0.3.4 | Blood 0.1.14 | HeadlessChrome 151 | vs Blood | vs Chrome |
| --- | ---: | ---: | ---: | --- | --- |
| React load | 236.167 | 106.066 | 154.200 | slower | slower |
| React update | 73.262 | 64.952 | 26.070 | slower | slower |
| React move | 75.221 | 77.182 | 31.987 | unclear | slower |
| React filter | 50.866 | 39.836 | 19.590 | slower | slower |
| React restore | 93.620 | 68.359 | 24.149 | slower | slower |
| Preact load | 137.289 | 100.319 | 112.851 | slower | slower |
| Preact update | 65.216 | 56.174 | 20.314 | slower | slower |
| Preact move | 91.074 | 121.475 | 35.514 | faster | slower |
| Preact filter | 95.783 | 58.538 | 21.423 | slower | slower |
| Preact restore | 104.760 | 98.675 | 23.162 | unclear | slower |
| Vue load | 118.899 | 74.944 | 111.500 | slower | unclear |
| Vue update | 41.086 | 44.948 | 15.299 | unclear | slower |
| Vue move | 67.726 | 43.305 | 26.693 | slower | slower |
| Vue filter | 30.492 | 30.147 | 20.395 | unclear | slower |
| Vue restore | 49.881 | 44.949 | 18.422 | slower | slower |
| Svelte load | 206.491 | 98.749 | 136.912 | slower | slower |
| Svelte update | 14.502 | 14.683 | 10.721 | unclear | slower |
| Svelte move | 5.569 | 13.908 | 17.586 | faster | faster |
| Svelte filter | 16.055 | 11.570 | 17.703 | slower | unclear |
| Svelte restore | 60.057 | 32.015 | 22.706 | slower | slower |

| Reference | Lower Crowser median | Faster | Slower | Inconclusive |
| --- | ---: | ---: | ---: | ---: |
| Blood | 5 | 2 | 13 | 5 |
| Chrome | 2 | 1 | 17 | 2 |

### Other interactions

Each case uses 48 balanced rounds after three warmups. [Raw samples](current/interactions.json) · [Driver](../interactions.mjs)

| Task | Crowser 0.3.4 | Blood 0.1.14 | HeadlessChrome 151 | vs Blood | vs Chrome |
| --- | ---: | ---: | ---: | --- | --- |
| Create and lay out 1,000 rows | 7.421 | 8.475 | 15.276 | unclear | faster |
| Parse and lay out a 1,000-row template | 4.922 | 7.927 | 16.958 | faster | faster |
| Update 100 of 1,000 live rows | 1.962 | 3.787 | 5.601 | faster | faster |
| Select and read 500 matching rows | 1.824 | 1.644 | 2.669 | unclear | faster |
| Dispatch 1,000 bubbling events | 9.048 | 9.505 | 7.412 | unclear | slower |
| Restyle and measure 1,000 rows | 3.445 | 4.217 | 12.301 | faster | faster |
| Parse and aggregate 10,000 objects | 5.037 | 15.574 | 5.739 | faster | unclear |
| Build, filter and sort 10,000 records | 5.364 | 11.924 | 6.191 | faster | unclear |
| Repaint and capture 300 tiles | 7.776 | 8.261 | 44.679 | unclear | faster |

| Reference | Lower Crowser median | Faster | Slower | Inconclusive |
| --- | ---: | ---: | ---: | ---: |
| Blood | 8 | 5 | 0 | 4 |
| Chrome | 8 | 6 | 1 | 2 |

## Application checks

- [Crowser 0.3.4](current/crowser-apps.json) passed 92/92.
- [Blood 0.1.14](current/blood-apps.json) passed 91/92.
- [HeadlessChrome 151](current/chrome-apps.json) passed 91/92.

The scene fixture expects a WebGL fallback message. A browser providing WebGL can miss this expectation.

## Process memory

Median final proportional set size in MiB over three fresh browser process trees per workload. The release comparison uses the same longer server keep-alive for both Crowser versions. The last three columns use the original server settings. Lower values mean less resident memory after accounting for shared mappings.

| Task | 0.3.3 paired | 0.3.4 paired | Change | Crowser 0.3.4 | Blood 0.1.14 | HeadlessChrome 151 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Mount | 105.02 | 78.14 | -25.6% | 78.88 | 110.61 | 302.24 |
| Template | 101.77 | 77.30 | -24.0% | 77.14 | 108.47 | 286.67 |
| React | 141.01 | 128.10 | -9.2% | 127.87 | 83.25 | 294.43 |
| Preact | 113.67 | 127.38 | +12.1% | 128.74 | 82.64 | 304.81 |
| Vue | 129.25 | 123.38 | -4.5% | 123.76 | 71.38 | 272.42 |
| Svelte | 112.71 | 116.33 | +3.2% | 116.67 | 65.16 | 282.56 |

[Load, peak and close samples](current/PROCESS-MEMORY.md) · [Matched release memory](MEMORY.md) · [All timing intervals and hashes](current/README.md) · [CLI and HTTP](../../dev/0.3.4-cli-http.md)
