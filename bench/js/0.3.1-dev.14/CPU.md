# CPU samples during repeated framework operations

The [diagnostic driver](../framework-profile.mjs) loads each local application once. It repeats the indicated operation with changing inputs and checks the final list length and geometry. The profile includes startup, bundle loading and all iterations. These runs overlap other work. Use the separate [balanced timings](FRAMEWORKS.md) for latency.

| Work | Loops | Samples | VM run | Properties | Other VM | GC | Web | Rendering | Other |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| preact move | 7 | 3,477 | 33.3% | 15.6% | 33.5% | 1.9% | 2.4% | 3.7% | 9.5% |
| react update | 8 | 2,333 | 26.6% | 13.6% | 41.7% | 2.1% | 1.1% | 3.4% | 11.6% |
| vue move | 12 | 1,830 | 25.6% | 8.0% | 45.6% | 3.0% | 1.1% | 4.5% | 12.2% |
| svelte filter | 48 | 6,732 | 16.8% | 7.8% | 40.2% | 3.9% | 4.8% | 8.3% | 18.2% |

Each user-mode CPU sample is counted once at its instruction pointer. Linux perf used a 501 Hz CPU clock and 8 KiB DWARF stacks. Percentages round independently.

VM run counts the interpreter loop and inlined work there. Properties covers named property access and inline cache symbols. Other VM covers the remaining JavaScript engine, parser, AST and strings. GC counts collector symbols. Web covers bindings, platform APIs and DOM. Rendering includes the style, layout, text and paint crates. Other includes libraries, allocators and unresolved symbols. Inlining and symbol names affect attribution. A smaller share does not establish a speedup.

[Sample counts](cpu.json) · [Grouping and checks](../cpu_report.py) · [Lab notes](../README.md)
