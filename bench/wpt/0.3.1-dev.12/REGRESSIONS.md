# Repeat of lost passes in 0.3.1-dev.12

Each file passed on [0.3.1-dev.11](../0.3.1-dev.11/README.md) and missed a pass in the [0.3.1-dev.12 full run](README.md). The original scores are unchanged. A repeat pass signals a difference between runs. It does not establish the cause.

| Group | Lost | Full run timeouts | Passed on repeat | Still failed | Repeat timeouts | Repeat errors |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Functional files | 6 | 3 | 4 | 2 | 0 | 0 |
| Visual references | 0 | 0 | 0 | 0 | 0 | 0 |
| Crash checks | 1 | 1 | 1 | 0 | 0 | 0 |

The repeat runs each nonempty group separately with three workers. It uses the same optimized executable, manifest entries, harness, server and per-file deadlines as the original run. The last two columns are subsets of the remaining failures.

[Every lost file and both outcomes](lost.csv) · [Reproduction](../../../tests/wpt/README.md#repeating-lost-passes)
