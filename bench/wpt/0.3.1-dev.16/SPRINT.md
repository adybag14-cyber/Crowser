# Heavy JavaScript sprint through 0.3.1-dev.16

Compared 16 native Crowser builds from [0.3.0](../0.3.0/RECHECK.md) through [the latest full run](RECHECK.md). All 50,743 file IDs and both repeated controls must agree across builds. A gain or loss compares the two endpoints. Separate retries never replace a score.

Dev.15 failed the large JSON return check before its full trial. The [log](../../../WORKLOG.md) records the failure. Dev.16 follows dev.14 in this series.

| Group | Start | Gained | Lost | End | Change |
| --- | ---: | ---: | ---: | ---: | ---: |
| Functional files | 16,390 | 253 | 15 | 16,628 | +238 |
| Visual references | 19,160 | 226 | 2 | 19,384 | +224 |
| Crash checks | 1,682 | 0 | 0 | 1,682 | +0 |

White matches count as passes throughout. 119 visual pairs changed from white passes to visible passes and 0 changed the other way.

## Reference files still missing

A shared miss means both controls passed the same file. The union counts it once. Never passed covers files in that union that failed on every Crowser build here. Different builds can fail for different reasons, including a deadline. The [missing file inventory](missing.csv.gz) gives both endpoint results and the count of builds passing each file.

| Group | Blood | Chrome | Shared | Union | Never passed | Latest timeouts |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Functional files | 1,526 | 3,125 | 1,236 | 3,415 | 3,397 | 492 |
| Visual references | 2,454 | 5,069 | 2,276 | 5,247 | 5,247 | 44 |
| Crash checks | 0 | 0 | 0 | 0 | 0 | 0 |

## Progress on the same files

| Group | Reference | Misses at start | Recovered | Lost | Misses at end |
| --- | --- | ---: | ---: | ---: | ---: |
| Functional files | Blood | 1,706 | 189 | 9 | 1,526 |
| Functional files | Chrome | 3,349 | 236 | 12 | 3,125 |
| Functional files | Either | 3,649 | 248 | 14 | 3,415 |
| Visual references | Blood | 2,627 | 173 | 0 | 2,454 |
| Visual references | Chrome | 5,279 | 210 | 0 | 5,069 |
| Visual references | Either | 5,460 | 213 | 0 | 5,247 |
| Crash checks | Blood | 0 | 0 | 0 | 0 |
| Crash checks | Chrome | 0 | 0 | 0 | 0 |
| Crash checks | Either | 0 | 0 | 0 | 0 |

## Largest groups of remaining misses

The first two directory levels group related tests. HTML uses three levels. Each table lists up to 12 groups by shared misses, then by misses against Blood and by total union. These counts describe the selected files. They do not count distinct engine bugs.

### Functional files

| Directory | Blood | Chrome | Shared | Union | Never passed | Latest timeouts |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `fetch/api` | 58 | 70 | 48 | 80 | 79 | 33 |
| `css/css-grid` | 43 | 121 | 41 | 123 | 123 | 0 |
| `css/css-sizing` | 40 | 68 | 39 | 69 | 69 | 0 |
| `css/css-flexbox` | 38 | 62 | 38 | 62 | 62 | 0 |
| `html/semantics/embedded-content` | 37 | 122 | 35 | 124 | 124 | 39 |
| `css/cssom-view` | 35 | 61 | 35 | 61 | 61 | 3 |
| `html/semantics/forms` | 38 | 55 | 30 | 63 | 63 | 9 |
| `css/css-tables` | 29 | 53 | 29 | 53 | 53 | 0 |
| `html/browsers/history` | 37 | 38 | 28 | 47 | 47 | 19 |
| `html/browsers/browsing-the-web` | 35 | 80 | 28 | 87 | 85 | 30 |
| `html/semantics/scripting-1` | 31 | 65 | 28 | 68 | 68 | 5 |
| `css/css-values` | 33 | 68 | 26 | 75 | 75 | 1 |

### Visual references

| Directory | Blood | Chrome | Shared | Union | Never passed | Latest timeouts |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `css/CSS2` | 475 | 572 | 460 | 587 | 587 | 0 |
| `css/css-writing-modes` | 179 | 295 | 174 | 300 | 300 | 0 |
| `css/css-text` | 159 | 314 | 129 | 344 | 344 | 0 |
| `css/css-flexbox` | 115 | 170 | 115 | 170 | 170 | 0 |
| `css/css-sizing` | 106 | 152 | 105 | 153 | 153 | 0 |
| `css/css-transforms` | 104 | 116 | 103 | 117 | 117 | 0 |
| `css/css-fonts` | 106 | 167 | 102 | 171 | 171 | 11 |
| `css/css-grid` | 97 | 192 | 92 | 197 | 197 | 0 |
| `css/css-position` | 80 | 130 | 79 | 131 | 131 | 0 |
| `css/css-borders` | 61 | 124 | 61 | 124 | 124 | 0 |
| `css/filter-effects` | 59 | 106 | 56 | 109 | 109 | 0 |
| `css/css-pseudo` | 59 | 125 | 55 | 129 | 129 | 0 |
