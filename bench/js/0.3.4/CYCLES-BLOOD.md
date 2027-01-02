# Sustained framework comparison with Blood 0.1.14

The [initial eight-round comparison](CYCLES.md) had wide intervals for Preact and Vue. We then fixed a second experiment at 24 additional pairs for **each** of the four frameworks with fresh seeds. This table keeps those pairs separate. The original [five-operation tests](current/README.md#all-five-operations) include page load and remain the main comparison.

Each browser ran first in 12 pairs for each framework. A trial launches a fresh process, loads the same production bundle and completes one warmup cycle. Then eight cycles run on the same page, each updating, moving, filtering and restoring 1,000 keyed rows. Row counts, order, fields, classes and geometry are checked after each action. The 192 trials contain 6,144 timed actions.

Times include the local DevTools call. Startup, warmup and validation are outside the timer. Each row uses the median of 24 trial sums. The 95% interval resamples 24 pairs of trials 2,000 times. A ratio above one favors Crowser. A verdict requires the interval to stay on one side of one. Intervals are per comparison without correction for multiple tests.

## All 32 actions

| Framework | Action | Crowser 0.3.4 ms | Blood 0.1.14 ms | Blood / Crowser | Crowser verdict |
| --- | --- | ---: | ---: | --- | --- |
| React | all | 2,666.92 | 2,222.75 | 0.833 (0.757–0.892) | slower |
| Preact | all | 3,038.94 | 2,899.14 | 0.954 (0.918–1.056) | unclear |
| Vue | all | 1,471.70 | 1,374.74 | 0.934 (0.882–0.991) | slower |
| Svelte | all | 850.15 | 685.99 | 0.807 (0.723–0.844) | slower |

## Eight repetitions of each action

| Framework | Action | Crowser 0.3.4 ms | Blood 0.1.14 ms | Blood / Crowser | Crowser verdict |
| --- | --- | ---: | ---: | --- | --- |
| React | update | 648.62 | 490.80 | 0.757 (0.701–0.840) | slower |
| React | move | 739.87 | 744.97 | 1.007 (0.937–1.067) | unclear |
| React | filter | 498.51 | 408.33 | 0.819 (0.750–0.874) | slower |
| React | restore | 814.71 | 565.43 | 0.694 (0.640–0.761) | slower |
| Preact | update | 570.18 | 429.17 | 0.753 (0.710–0.801) | slower |
| Preact | move | 758.95 | 912.02 | 1.202 (1.110–1.280) | faster |
| Preact | filter | 746.22 | 830.10 | 1.112 (1.059–1.156) | faster |
| Preact | restore | 985.76 | 787.34 | 0.799 (0.763–0.902) | slower |
| Vue | update | 343.54 | 340.18 | 0.990 (0.942–1.045) | unclear |
| Vue | move | 362.16 | 389.46 | 1.075 (0.989–1.165) | unclear |
| Vue | filter | 278.06 | 273.79 | 0.985 (0.909–1.050) | unclear |
| Vue | restore | 491.65 | 367.81 | 0.748 (0.711–0.817) | slower |
| Svelte | update | 95.71 | 126.49 | 1.322 (1.126–1.390) | faster |
| Svelte | move | 140.77 | 139.59 | 0.992 (0.889–1.110) | unclear |
| Svelte | filter | 120.93 | 113.83 | 0.941 (0.874–1.000) | unclear |
| Svelte | restore | 502.83 | 298.41 | 0.593 (0.549–0.614) | slower |

## Where the time went

The table below sums all timed calls across the 24 pairs for each framework, in seconds. It uses the same samples as the medians above. Each difference is Crowser time minus Blood time. A negative value offsets part of the total gap. The last column counts pairs where Crowser took longer to restore the list across the eight cycles.

| Framework | Crowser s | Blood s | Update gap | Move gap | Filter gap | Restore gap | Total gap | Slower restores |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| React | 65.430 | 54.358 | +3.860 | -0.500 | +1.922 | +5.789 | +11.071 | 24/24 |
| Preact | 75.327 | 72.587 | +3.434 | -3.151 | -1.860 | +4.317 | +2.740 | 22/24 |
| Vue | 36.018 | 33.727 | +0.049 | -0.678 | +0.265 | +2.656 | +2.292 | 24/24 |
| Svelte | 21.459 | 16.036 | -0.374 | +0.018 | +0.205 | +5.574 | +5.423 | 24/24 |
| Total | 198.234 | 176.708 | +6.969 | -4.311 | +0.531 | +18.337 | +21.526 | 94/96 |

The restore action brings the list from 666 or 667 rows back to 1,000. This measurement includes the framework, DOM updates, geometry reads, any garbage collection during that call and the local DevTools round trip. The breakdown locates the time difference within the workload without attributing it to a particular browser subsystem.

[All samples](cycles-blood.json) · [Base driver](../cycles.mjs) · [Generator and verifier](../cycles_blood.py) · [Reproduction](../README.md#repeated-interactions-on-one-page)
