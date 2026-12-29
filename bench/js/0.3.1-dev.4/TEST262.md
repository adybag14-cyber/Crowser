# Selected Test262 scripts in Crowser 0.3.1-dev.4

**16,996 of 17,515 executed variants passed.** The runner excluded 1,718 other variants. Compared with [0.3.0](../0.3.0/TEST262.md), 2 gained a pass and 0 lost one.

| Outcome | 0.3.0 | 0.3.1-dev.4 |
| --- | ---: | ---: |
| exit | 1 | 0 |
| fail | 519 | 519 |
| pass | 16,994 | 16,996 |
| skip | 1,718 | 1,718 |
| timeout | 1 | 0 |

## Changed passes

| File | Mode | 0.3.0 | 0.3.1-dev.4 |
| --- | --- | --- | --- |
| `built-ins/ArrayIteratorPrototype/next/next-reads-index-before-length.js` | sloppy | timeout | pass |
| `built-ins/ArrayIteratorPrototype/next/next-reads-index-before-length.js` | strict | exit | pass |

## Coverage

The [Test262 revision](https://github.com/tc39/test262/tree/3bdf15a6e251c469fea90cc613486b84272785a7) is the same for each build. The [script runner](../test262_scripts.py) launches a separate process for each executed variant. It loads a classic script harness and invokes the test by indirect evaluation. This limited selection cannot establish full JavaScript or Web Platform Tests conformance.

Each file and execution mode counts once. The 54 Proxy set variants in both extra groups must agree. An exception, process failure or timeout remains in the denominator. The [setup instructions](../README.md) explain exclusions and reproduction.

[Arrays, iterators and JSON](test262.json.gz) · [Functions and proxies](language-262.json.gz) · [Object literals and descriptors](records-262.json.gz) · [Report checker](../test262_report.py)
