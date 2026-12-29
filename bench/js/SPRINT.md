# JavaScript rendering across the sprint

Each result compares three browsers on the same inputs in the same trial. The four counts in each cell mean **Crowser faster / slower / inconclusive / unranked**. A failed output check cannot be ranked. The application column measures correctness only.

| Crowser | Apps / 92 | 9 interactions vs Blood | vs Chrome | 20 framework tasks vs Blood | vs Chrome |
| --- | ---: | ---: | ---: | ---: | ---: |
| [0.3.0](0.3.0/README.md) | 90 | 0 / 9 / 0 / 0 | 1 / 7 / 1 / 0 | 0 / 20 / 0 / 0 | 0 / 20 / 0 / 0 |
| [0.3.1-dev.1](0.3.1-dev.1/README.md) | 92 | 1 / 8 / 0 / 0 | 2 / 6 / 1 / 0 | 0 / 20 / 0 / 0 | 0 / 20 / 0 / 0 |
| [0.3.1-dev.2](0.3.1-dev.2/README.md) | 92 | 1 / 8 / 0 / 0 | 2 / 5 / 2 / 0 | 0 / 20 / 0 / 0 | 0 / 20 / 0 / 0 |
| [0.3.1-dev.3](0.3.1-dev.3/README.md) | 92 | 2 / 7 / 0 / 0 | 2 / 6 / 1 / 0 | 0 / 20 / 0 / 0 | 0 / 20 / 0 / 0 |
| [0.3.1-dev.4](0.3.1-dev.4/README.md) | 92 | 2 / 5 / 2 / 0 | 1 / 5 / 3 / 0 | 0 / 20 / 0 / 0 | 0 / 20 / 0 / 0 |
| [0.3.1-dev.5](0.3.1-dev.5/README.md) | 92 | 2 / 5 / 2 / 0 | 4 / 4 / 1 / 0 | 0 / 20 / 0 / 0 | 0 / 20 / 0 / 0 |
| [0.3.1-dev.6](0.3.1-dev.6/README.md) | 92 | 2 / 5 / 2 / 0 | 3 / 4 / 2 / 0 | 0 / 20 / 0 / 0 | 0 / 20 / 0 / 0 |
| [0.3.1-dev.7](0.3.1-dev.7/README.md) | 92 | 2 / 5 / 2 / 0 | 4 / 4 / 1 / 0 | 0 / 20 / 0 / 0 | 0 / 20 / 0 / 0 |
| [0.3.1-dev.8](0.3.1-dev.8/README.md) | 92 | 2 / 4 / 3 / 0 | 3 / 4 / 2 / 0 | 0 / 20 / 0 / 0 | 0 / 20 / 0 / 0 |
| [0.3.1-dev.9](0.3.1-dev.9/README.md) | 92 | 1 / 4 / 4 / 0 | 4 / 3 / 2 / 0 | 0 / 20 / 0 / 0 | 0 / 20 / 0 / 0 |
| [0.3.1-dev.10](0.3.1-dev.10/README.md) | 92 | 2 / 2 / 5 / 0 | 4 / 4 / 1 / 0 | 0 / 20 / 0 / 0 | 0 / 20 / 0 / 0 |
| [0.3.1-dev.11](0.3.1-dev.11/README.md) | 92 | 2 / 3 / 4 / 0 | 5 / 3 / 1 / 0 | 0 / 20 / 0 / 0 | 0 / 20 / 0 / 0 |
| [0.3.1-dev.12](0.3.1-dev.12/README.md) | 92 | 2 / 4 / 3 / 0 | 5 / 4 / 0 / 0 | 0 / 20 / 0 / 0 | 0 / 20 / 0 / 0 |
| [0.3.1-dev.13](0.3.1-dev.13/README.md) | 92 | 2 / 2 / 5 / 0 | 5 / 3 / 1 / 0 | 0 / 20 / 0 / 0 | 0 / 20 / 0 / 0 |
| [0.3.1-dev.14](0.3.1-dev.14/README.md) | 92 | 2 / 4 / 3 / 0 | 5 / 3 / 1 / 0 | 0 / 20 / 0 / 0 | 0 / 20 / 0 / 0 |
| [0.3.1-dev.16](0.3.1-dev.16/README.md) | 92 | 2 / 2 / 5 / 0 | 5 / 3 / 1 / 0 | 0 / 20 / 0 / 0 | 0 / 20 / 0 / 0 |

## Endpoint medians

All times are in milliseconds. Lower is better. The two Crowser columns come from separate trials. The Blood and Chrome columns use only the final trial. The verdicts compare the final Crowser build against those two references.

| Interaction | 0.3.0 | 0.3.1-dev.16 | Blood | Chrome | vs Blood | vs Chrome |
| --- | ---: | ---: | ---: | ---: | --- | --- |
| Create and lay out 1,000 rows | 35.81 | 16.63 | 10.94 | 17.84 | slower | unclear |
| Parse and lay out a 1,000-row template | 28.20 | 13.29 | 8.27 | 17.85 | slower | faster |
| Update 100 of 1,000 live rows | 11.86 | 3.56 | 3.71 | 5.19 | unclear | faster |
| Select and read 500 matching rows | 3.29 | 1.89 | 1.99 | 2.84 | unclear | faster |
| Dispatch 1,000 bubbling events | 18.62 | 10.40 | 9.35 | 7.15 | unclear | slower |
| Restyle and measure 1,000 rows | 23.12 | 5.06 | 4.20 | 11.75 | unclear | faster |
| Parse and aggregate 10,000 objects | 47.13 | 14.53 | 22.35 | 5.73 | faster | slower |
| Build, filter and sort 10,000 records | 55.78 | 19.26 | 24.99 | 5.25 | faster | slower |
| Repaint and capture 300 tiles | 18.27 | 9.29 | 10.46 | 44.26 | unclear | faster |

| Framework | 0.3.0 | 0.3.1-dev.16 | Blood | Chrome | vs Blood | vs Chrome |
| --- | ---: | ---: | ---: | ---: | --- | --- |
| react load | 545.67 | 414.25 | 148.97 | 145.47 | slower | slower |
| react update | 398.86 | 237.49 | 96.93 | 25.03 | slower | slower |
| react move | 491.55 | 264.45 | 105.88 | 35.78 | slower | slower |
| react filter | 234.59 | 162.37 | 42.69 | 20.68 | slower | slower |
| react restore | 420.65 | 285.83 | 72.45 | 23.60 | slower | slower |
| preact load | 481.00 | 294.17 | 90.32 | 107.17 | slower | slower |
| preact update | 328.09 | 186.27 | 51.72 | 17.86 | slower | slower |
| preact move | 534.59 | 312.66 | 115.51 | 30.65 | slower | slower |
| preact filter | 307.95 | 199.61 | 58.30 | 17.89 | slower | slower |
| preact restore | 503.19 | 300.67 | 89.06 | 21.87 | slower | slower |
| vue load | 276.49 | 189.77 | 83.13 | 113.28 | slower | slower |
| vue update | 173.86 | 102.77 | 43.61 | 14.71 | slower | slower |
| vue move | 194.77 | 108.40 | 44.00 | 23.90 | slower | slower |
| vue filter | 126.87 | 83.99 | 30.84 | 18.00 | slower | slower |
| vue restore | 225.34 | 137.20 | 47.45 | 16.76 | slower | slower |
| svelte load | 356.97 | 323.08 | 105.46 | 144.50 | slower | slower |
| svelte update | 54.44 | 34.37 | 15.71 | 11.63 | slower | slower |
| svelte move | 31.06 | 28.14 | 13.59 | 19.32 | slower | slower |
| svelte filter | 32.41 | 27.09 | 13.02 | 16.15 | slower | slower |
| svelte restore | 150.92 | 129.76 | 35.86 | 25.72 | slower | slower |

## Interpretation

Dev.15 failed the large JSON return check on Windows and Linux before its native trial. See the [work log](../../WORKLOG.md). The paired comparison uses dev.14 and dev.16.

All 16 builds used the same controls, test inputs, round counts and CPU. Each Crowser binary hash matches its full WPT report. A faster result requires the entire paired bootstrap interval to favor Crowser. These intervals describe individual operations. No adjustment is made for the number of comparisons. Differences between builds can reflect system load.

See the final [24-round interactions](0.3.1-dev.16/README.md), [12-round framework checks](0.3.1-dev.16/FRAMEWORKS.md), [direct interaction comparison](0.3.1-dev.16/PAIRED-INTERACTIONS.md) and [direct framework comparison](0.3.1-dev.16/PAIRED.md) with the preceding build. The [lab guide](README.md) describes output checks, order balancing and the WebGL fallback expected by one application.

Run `python3 -B bench/js/sprint_report.py --through 16 --check` from the repository root.
