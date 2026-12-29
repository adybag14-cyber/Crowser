# CPU samples during repeated framework operations

The [diagnostic driver](../framework-profile.mjs) loads each local application once. It repeats the indicated operation with changing inputs and checks the final list length and geometry. The profile includes startup, bundle loading and all iterations. These runs overlap other work. Use the separate [balanced timings](FRAMEWORKS.md) for latency.

| Work | Loops | Samples | VM run | Properties | Other VM | GC | Web | Rendering | Other |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| preact move | 7 | 2,727 | 31.8% | 15.7% | 34.5% | 1.9% | 2.1% | 4.1% | 9.9% |
| react update | 8 | 1,725 | 26.3% | 14.3% | 42.6% | 2.1% | 1.2% | 3.2% | 10.5% |
| vue move | 12 | 1,675 | 24.7% | 7.6% | 45.5% | 2.3% | 0.7% | 5.6% | 13.7% |
| svelte filter | 48 | 5,181 | 18.3% | 8.2% | 39.1% | 3.8% | 4.6% | 8.6% | 17.4% |

Each user-mode CPU sample is counted once at its instruction pointer. Linux perf used a 501 Hz CPU clock and 8 KiB DWARF stacks. Percentages round independently.

VM run counts the interpreter loop and inlined work there. Properties covers named property access and inline cache symbols. Other VM covers the remaining JavaScript engine, parser, AST and strings. GC counts collector symbols. Web covers bindings, platform APIs and DOM. Rendering includes the style, layout, text and paint crates. Other includes libraries, allocators and unresolved symbols. Inlining and symbol names affect attribution. A smaller share does not establish a speedup.

[Sample counts](cpu.json) · [Grouping and checks](../cpu_report.py) · [Lab notes](../README.md)
