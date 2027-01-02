# Repeated interactions on one loaded page

Each of the 128 trials started a fresh browser process. The browser loaded a production bundle and rendered 1,000 keyed rows. On the same page it completed one warmup cycle and eight measured cycles, each with an update, move, filter and restore. Every action continued from the previous state. The driver checked the order, fields, classes and geometry after each action.

A trial measures all 32 actions in milliseconds, including local DevTools round trips. Startup, navigation, warmup and validation are outside the timers. The 4,096 measured actions come from eight matched rounds per framework. Both framework order and browser order rotate. Each browser occupies every position twice per framework.

For each comparison the ratio is the control median divided by the Crowser 0.3.4 median. The 95% interval resamples whole paired rounds 2,000 times. A ratio above one favors 0.3.4. A verdict requires the entire interval to favor one browser. The intervals are per comparison without a multiple-comparison correction.

## All 32 actions

| Framework | 0.3.3 | 0.3.4 | Blood 0.1.14 | Chrome 151 | vs 0.3.3 | vs Blood | vs Chrome |
| --- | ---: | ---: | ---: | ---: | --- | --- | --- |
| React | 3,243.21 | 2,835.29 | 2,077.10 | 667.09 | 1.144 (1.050–1.286) · faster | 0.733 (0.688–0.817) · slower | 0.235 (0.230–0.258) · slower |
| Preact | 3,470.34 | 3,361.90 | 3,266.18 | 684.70 | 1.032 (0.969–1.191) · unclear | 0.972 (0.937–1.007) · unclear | 0.204 (0.193–0.214) · slower |
| Vue | 1,786.99 | 1,446.72 | 1,516.49 | 436.87 | 1.235 (1.111–1.309) · faster | 1.048 (0.843–1.152) · unclear | 0.302 (0.267–0.326) · slower |
| Svelte | 1,064.49 | 946.97 | 656.91 | 508.01 | 1.124 (1.015–1.306) · faster | 0.694 (0.627–0.829) · slower | 0.536 (0.494–0.629) · slower |

## Eight repetitions of each action

For each action we sum its eight durations within the trial and take the median of the eight trial sums. The medians need not add to the median of the full trial.

| Framework | Action | 0.3.3 | 0.3.4 | Blood 0.1.14 | Chrome 151 | vs 0.3.3 | vs Blood | vs Chrome |
| --- | --- | ---: | ---: | ---: | ---: | --- | --- | --- |
| React | update | 728.13 | 681.76 | 472.04 | 88.65 | 1.068 (0.979–1.256) · unclear | 0.692 (0.659–0.745) · slower | 0.130 (0.125–0.145) · slower |
| React | move | 934.96 | 672.74 | 598.13 | 208.27 | 1.390 (1.196–1.552) · faster | 0.889 (0.791–1.012) · unclear | 0.310 (0.304–0.346) · slower |
| React | filter | 543.18 | 599.11 | 464.44 | 206.13 | 0.907 (0.857–1.080) · unclear | 0.775 (0.715–0.898) · slower | 0.344 (0.309–0.389) · slower |
| React | restore | 1,010.31 | 842.90 | 534.82 | 161.41 | 1.199 (1.136–1.325) · faster | 0.634 (0.595–0.693) · slower | 0.191 (0.183–0.201) · slower |
| Preact | update | 698.19 | 615.22 | 472.51 | 89.99 | 1.135 (1.035–1.263) · faster | 0.768 (0.705–0.818) · slower | 0.146 (0.130–0.168) · slower |
| Preact | move | 963.34 | 899.84 | 1,119.84 | 271.77 | 1.071 (0.989–1.217) · unclear | 1.244 (1.157–1.339) · faster | 0.302 (0.271–0.316) · slower |
| Preact | filter | 631.01 | 763.37 | 818.57 | 145.00 | 0.827 (0.760–0.917) · slower | 1.072 (0.991–1.170) · unclear | 0.190 (0.174–0.219) · slower |
| Preact | restore | 1,218.19 | 1,065.59 | 884.69 | 180.38 | 1.143 (1.019–1.346) · faster | 0.830 (0.783–0.887) · slower | 0.169 (0.157–0.182) · slower |
| Vue | update | 442.73 | 332.69 | 383.87 | 76.20 | 1.331 (1.258–1.462) · faster | 1.154 (0.972–1.287) · unclear | 0.229 (0.210–0.245) · slower |
| Vue | move | 505.64 | 367.41 | 409.91 | 130.58 | 1.376 (1.208–1.437) · faster | 1.116 (0.905–1.231) · unclear | 0.355 (0.324–0.381) · slower |
| Vue | filter | 368.44 | 274.54 | 281.88 | 91.55 | 1.342 (1.141–1.448) · faster | 1.027 (0.806–1.117) · unclear | 0.333 (0.270–0.385) · slower |
| Vue | restore | 495.08 | 462.64 | 425.78 | 138.14 | 1.070 (0.894–1.124) · unclear | 0.920 (0.712–0.994) · slower | 0.299 (0.258–0.331) · slower |
| Svelte | update | 123.70 | 135.91 | 123.55 | 66.44 | 0.910 (0.830–1.108) · unclear | 0.909 (0.767–1.150) · unclear | 0.489 (0.429–0.586) · slower |
| Svelte | move | 199.84 | 114.98 | 140.98 | 114.94 | 1.738 (1.457–1.940) · faster | 1.226 (0.954–1.325) · unclear | 1.000 (0.882–1.163) · unclear |
| Svelte | filter | 187.22 | 144.72 | 115.70 | 165.99 | 1.294 (1.187–1.559) · faster | 0.799 (0.702–1.046) · unclear | 1.147 (1.087–1.380) · faster |
| Svelte | restore | 556.83 | 542.75 | 284.06 | 151.01 | 1.026 (0.933–1.156) · unclear | 0.523 (0.462–0.602) · slower | 0.278 (0.260–0.319) · slower |

## Separate five-operation release comparison

These are the [original 12 paired rounds](PAIRED.md) with a fresh page for each round. Each round includes load, update, move, filter and restore. Here we sum within a round and then take the median across rounds. The [operation summary](README.md#change-from-033) adds the five medians instead. Different seeds and resets make these results unsuitable for subtraction from the repeated trials above.

| Framework | 0.3.3 ms | 0.3.4 ms | Change | 0.3.3 / 0.3.4 |
| --- | ---: | ---: | ---: | --- |
| React | 845.81 | 678.37 | -19.8% | 1.247 (1.171–1.368) · faster |
| Preact | 622.92 | 481.52 | -22.7% | 1.294 (1.222–1.403) · faster |
| Vue | 335.59 | 298.26 | -11.1% | 1.125 (1.064–1.177) · faster |
| Svelte | 354.66 | 326.87 | -7.8% | 1.085 (1.009–1.211) · faster |

The measurements used Linux x64, Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz and Node v24.24.0. The native browsers and application hashes match the [main study](current/README.md).

[Raw trials](cycles.json) · [Driver](../cycles.mjs) · [Verifier](../cycles.py) · [Five-operation comparison with Blood and Chrome](current/README.md#all-five-operations)
