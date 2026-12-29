# WPT files and subtests for Crowser 0.3.1 on CPU-specific Linux x64

The [comparison inventory](../../../tests/wpt/README.md) uses 50,743 URL IDs. It contains 21,686 functional testharness IDs, 27,375 visual comparisons and 1,682 crash checks. One source file can generate several URLs. A functional URL can register many named subtests. One subtest can contain several assertions.

## All selected functional IDs

| Browser | Files fully passed | Nonempty reports | Zero-subtest reports | No count reported | Subtests passed | Subtests reported |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Crowser | 16,610 | 21,377 | 63 | 246 | 1,553,986 | 1,606,500 |
| Blood | 14,866 | 20,990 | 64 | 632 | 1,255,926 | 1,351,824 |
| Chrome | 18,723 | 21,614 | 19 | 53 | 1,631,039 | 1,656,934 |

For example, Crowser reported 11,205 of 11,333 subtests passing in `html/dom/reflection-text.html`. That contributes one functional file outcome.

The file score requires a successful harness, at least one reported subtest and all subtests passing. Timeouts and errors remain file misses. Subtest counts include reported passes on partially failing pages. No subtests are assigned to a missing report. The totals can therefore differ between browsers, so their raw subtest percentages do not measure equivalent coverage.

## Same IDs with equal nonzero totals

All three browsers reported the same positive subtest count for 20,696 IDs (1,300,138 subtests per browser). This excludes 990 IDs. Matching counts do not guarantee the same subtest names. This diagnostic favors pages all three engines could load, so it does not replace the full file comparison.

| Browser | Passed subtests | Reported subtests | All subtests passed and harness OK |
| --- | ---: | ---: | ---: |
| Crowser | 1,249,929 | 1,300,138 | 16,123 |
| Blood | 1,234,034 | 1,300,138 | 14,767 |
| Chrome | 1,276,695 | 1,300,138 | 17,987 |

## Sensitivity to generated encoding cases

The encoding directory contains large generated tables. This second view excludes that one directory from the equal-count subset above. Both views retain every other eligible ID.

| Browser | IDs | Passed subtests outside encoding | Reported subtests outside encoding |
| --- | ---: | ---: | ---: |
| Crowser | 19,674 | 398,362 | 447,927 |
| Blood | 19,674 | 381,869 | 447,927 |
| Chrome | 19,674 | 424,804 | 447,927 |

## What contributes most to the subtest counts

The ten largest areas by Crowser subtests reported. Large generated tables can dominate raw counts.

| Directory | Functional IDs | Crowser passed / reported | Blood passed / reported | Chrome passed / reported |
| --- | ---: | ---: | ---: | ---: |
| encoding | 1,345 | 1,151,809 / 1,152,453 | 852,205 / 852,259 | 1,152,150 / 1,152,490 |
| css | 7,732 | 159,981 / 189,285 | 138,329 / 192,506 | 178,520 / 193,458 |
| html | 7,778 | 101,809 / 113,264 | 115,238 / 146,608 | 144,884 / 149,324 |
| dom | 653 | 56,658 / 60,040 | 61,898 / 66,365 | 65,868 / 66,345 |
| selection | 104 | 33,722 / 33,833 | 33,750 / 33,945 | 33,921 / 33,945 |
| url | 79 | 11,766 / 13,183 | 12,952 / 13,183 | 12,487 / 13,183 |
| fetch | 777 | 9,172 / 10,763 | 9,959 / 10,713 | 10,998 / 11,856 |
| shadow-dom | 148 | 8,668 / 8,809 | 8,737 / 8,808 | 8,526 / 8,799 |
| streams | 297 | 5,644 / 5,760 | 5,734 / 5,758 | 5,358 / 5,616 |
| custom-elements | 217 | 3,889 / 4,828 | 4,372 / 4,884 | 4,728 / 4,899 |

[Crowser rows](per-file.csv.gz) · [Repeated controls](../0.3.1/recheck.csv.gz) · [WPT testharness documentation](https://web-platform-tests.org/writing-tests/testharness.html)

Verify with `python3 -B tests/wpt/subtests.py 0.3.1 --check`.
