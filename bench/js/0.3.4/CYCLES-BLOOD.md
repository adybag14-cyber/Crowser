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

[All samples](cycles-blood.json) · [Base driver](../cycles.mjs) · [Generator and verifier](../cycles_blood.py) · [Reproduction](../README.md#repeated-interactions-on-one-page)
