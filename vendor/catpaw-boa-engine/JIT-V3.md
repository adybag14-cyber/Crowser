# Crowser JIT v3 on Linux x86-64

The quieter stock fat-LTO pair improved 12 of 16 interactions over d2e550e, including every Preact and Vue interaction. Vue filter had the largest percentage decrease at 7.2%. React move and filter and Svelte update and restore were slower. Svelte move was the only interaction faster than Blood v0.1.14 at 2.78 versus 4.23 ms. All six JS microbenchmarks and DOM sibling traversal beat Blood, though five JS medians rose from d2e550e. Four rounds per framework cannot resolve small differences reliably.

All four pages exercised direct calls. Of 101,621 direct entries on React update, 52,245 returned without a VM frame. This falls short of the 70% goal. Individual inline additions appeared on all four pages over the full sequence. Vue and Svelte used cached whole objects during update and recorded zero individual additions in that operation.

## What the framework profiles showed

The original native call sequence recognized a captured binding followed by a register pair, a two-argument call and a result pop. Its callee had to be an integer reducer. That pattern never hit on these pages. The VM already had other fast paths for builtins, small expressions, checked frame transfers and whole object literals. A zero scalar count did not measure all those calls.

Temporary baseline instrumentation counted the ordinary functions seen by the JIT Call helper during update. Every one had an outer environment. Many could use those bindings without creating a new function scope. Named invokes, spread calls, constructors and interpreter dispatch have different coverage. These counts describe that probe only.

| Framework | Ordinary calls with outer environment | Compiled candidates without own scope or binding identifier | Own function scope | Frequent record sizes and counts |
| --- | ---: | ---: | ---: | --- |
| React | 111,379 | 102,385 | 8,903 | 4,000 × 6 fields, 999 × 3 |
| Preact | 31,795 | 20,885 | 10,908 | 6,999 × 13 fields, 1,000 × 3 |
| Vue | 78,514 | 63,917 | 7,938 | 4,001 × 27 fields, 1,000 × 3 |
| Svelte | 5,114 | 4,915 | 1 | 93 × 4 fields, 93 × 5, 1 × 3 |

Preact had 6,944 ten-argument and 3,971 eleven-argument calls. Vue had 7,932 nine-argument calls. React had 6,125 argument-count mismatches. The direct tier therefore handles up to 16 supplied arguments. Missing arguments become undefined and default initializers retain their normal behavior.

The old addition path needed feedback at compile time, an inline slot below four, a matching allocation vtable and an unchanged prototype epoch. The thin-LTO baseline recorded zero additions. The stock fat-LTO baseline already recorded additions on React and Preact. The build-dependent behavior is consistent with allocation vtable copies across compilation units. The new code learns the live vtable on a checked ordinary receiver. Most large literals already use StoreRecord, which installs the final layout in one operation. Counting those as individual additions would inflate the results.

React had 16,091 exits at GetPropertyByName, 15,352 at IteratorNext, 9,487 at SwitchLiteral and 3,999 at New. Preact had 13,114 at IteratorNext, 8,998 at CreateForInIterator and 8,002 each at GetLengthProperty and GetNameGlobal. Vue had 22,941 at ValueNotNullOrUndefined, 12,025 at GetPropertyByName and 8,986 at In. The Vue named fallback probe did not identify proxy traps as the dominant cause. React indexed slow paths saw 4,004 numeric and 4,053 string keys. Svelte saw 800 symbols, 200 strings and one number, alongside 3,122 InvokeNamedArg exits. Many accesses counted against the dense index IC cannot use a dense array slot.

## Implementation and limits

- Each compiled call site has four non-owning entries. A live ordinary function, code generation, realm and captured environment are checked before using an entry. Generated code jumps to the selected mapping via a Rust transfer helper. The VM value stack retains the callee, receiver, arbitrary values, arguments and registers. Register bases are reloaded after possible stack growth.
- Up to 16 deferred activations hold control state, including loop counters and any active private for-in iterators. Ordinary calls can reuse argument storage and read the captured environment. Returning consumes an optional result pop. Interrupts, checked calls and unsupported operations rebuild frames in caller order. Recursion limits include deferred frames and host depth. Catch and finally handlers discard unwound callee slots and partially evaluated arguments above the surviving registers.
- Strict calls preserve the receiver. Sloppy nullish calls select the callee realm's global this. Cases needing boxing, a new scope, dynamic name resolution or observable user code retain checked paths. Native entries still involve Rust helper work. Operand-stack growth, iterators and JS allocations can allocate.
- Set and DefineOwnPropertyByName use distinct feedback. Set verifies the prototype chain and epoch. Definitions may shadow inherited setters. The destination is traced and pinned by the IC. In-place appends check the source layout, object kind, borrow state, extensibility, watched state, length and capacity before mutating. The inline capacity remains four. Overflow storage can be used directly when it has spare capacity. Spills and resizing remain typed operations.
- Plain field constructors can reuse a verified final shape after rechecking the live prototype and parent layouts. Fast New also handles the intrinsic single-length Array case. General constructors, proxies, Reflect behavior, DOM calls and closure creation retain their existing semantic paths. No new nursery allocator or GC policy was introduced.
- Other changes include named invokes, Array.isArray and Object.is fast tags, guarded global loads, private for-in operations, literal switches, nullish checks and string or symbol data keys. The remaining dense index miss rate includes operations served by typed helpers.

## How to read the counters

Separate processes ran with `BOA_JIT_STATS=1` on the same framework pages at 800 × 600. Update is the difference between loading a page and loading it plus `showList("update",182)`. The full run includes load, update, reset, move, reset, filter and restore at seed 182. Both resets use `showList("initial",0)`. Timing runs omit instrumentation.

Call and named invoke count attempts at emitted sites, including calls to builtins. Direct counts successful transfers into compiled JS. PIC hits count cache probes that matched a live target. Rebuilt counts individual direct activations subsequently materialized as VM frames. Direct returns equals direct entries minus rebuilt activations. These are the calls that avoided a VM CallFrame throughout. Records count cached whole literals. Added fields count individual machine-code appends. Fast New includes length-only arrays. The old scalar counter remains separate.

### Update only

| Framework | Call | Named invoke | Direct entries | PIC hits | Rebuilt | Direct returns | Added fields before | Added fields after | Records | Fast New |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| react | 116,705 | 15,053 | 101,621 | 101,596 | 49,376 | 52,245 | 3,205 | 4,080 | 4,998 | 3,943 |
| preact | 48,186 | 0 | 28,092 | 28,089 | 18,370 | 9,722 | 3,000 | 1,001 | 4,999 | 4,001 |
| vue | 101,337 | 993 | 72,605 | 72,589 | 32,504 | 40,101 | 0 | 0 | 5,000 | 0 |
| svelte | 9,503 | 4,231 | 8,784 | 8,657 | 2,223 | 6,561 | 0 | 0 | 187 | 0 |

### Load and all four interactions

| Framework | Call | Named invoke | Direct entries | PIC hits | Rebuilt | Direct returns | Added fields before | Added fields after | Records | Fast New |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| react | 805,070 | 105,112 | 680,027 | 679,919 | 322,218 | 357,809 | 21,023 | 23,227 | 34,374 | 9,179 |
| preact | 350,157 | 4,275 | 198,326 | 198,312 | 145,030 | 53,296 | 20,000 | 6,674 | 34,300 | 26,672 |
| vue | 710,546 | 13,009 | 513,017 | 512,641 | 239,915 | 273,102 | 0 | 21 | 34,319 | 4 |
| svelte | 179,774 | 47,764 | 149,532 | 145,900 | 77,355 | 72,177 | 0 | 19 | 7,920 | 0 |

### Full-run IC hits and attempts

| Framework | Named before | Named after | Dense before | Dense after | Bindings after |
| --- | ---: | ---: | ---: | ---: | ---: |
| react | 4,758,268/4,979,944 (95.5%) | 4,714,514/4,935,496 (95.5%) | 27,531/97,829 (28.1%) | 27,526/194,986 (14.1%) | 890,670/890,670 (100.0%) |
| preact | 4,097,133/4,356,783 (94.0%) | 4,325,659/4,625,436 (93.5%) | 1,268,289/1,329,556 (95.4%) | 1,268,290/1,448,261 (87.6%) | 454,546/454,546 (100.0%) |
| vue | 417,311/544,133 (76.7%) | 811,391/1,020,520 (79.5%) | 104,358/136,183 (76.6%) | 111,176/143,034 (77.7%) | 596,796/596,796 (100.0%) |
| svelte | 306,495/320,630 (95.6%) | 374,044/388,504 (96.3%) | 12,962/36,204 (35.8%) | 19,367/42,730 (45.3%) | 434,285/434,285 (100.0%) |

On React update the 101,621 direct entries are 78.6% of the earlier 129,330-call reference. Only 52,245, or 40.4% of that reference, returned without materialization. The reference uses different instrumentation. Against the 131,758 emitted Call and named invoke attempts measured here, the corresponding figures are 77.1% and 39.7%. The 70% goal for complete calls remains open.

All four frameworks entered the new tier. Preact recorded fewer individual additions than the stock baseline. Vue and Svelte recorded none during update, though both had hits over the full run. The per-operation IC denominators change as more code stays native. For example, React tried about twice as many indexed accesses with nearly the same number of dense hits.

## CPU and collection profiles

The process CPU timer sampled instruction pointers during 24 fresh-page updates per framework in each stock build. The table lists selected exclusive counts from named CPU symbols. Totals include generated code and external symbols. Optimized code can attribute inlined work to its caller. These samples were taken under variable machine load, and especially the Svelte counts are too small for a reliable time estimate.

| Framework | Build | Samples | Selected symbols and sample counts |
| --- | --- | ---: | --- |
| react | d2e550e | 340 | local_frame 26, property hash 15, mi_page_free_list_extend 14, CopyNamedField 10, enter_stacked_call 9, Context::run 8 |
| preact | d2e550e | 332 | local_frame 30, mi_page_free_list_extend 25, alloc_gc 14, Context::run 8, property hash 8, enter_stacked_call 8 |
| vue | d2e550e | 238 | mi_page_free_list_extend 34, local_frame 17, environment get 10, Context::run 10, PushBinding 6, drop_handle 6 |
| svelte | d2e550e | 48 | mi_page_free_list_extend 4, start_parameters 3, local_frame 3, try_local_call 2, mi_wmalloc 1 |
| react | v3 | 235 | mi_page_free_list_extend 15, Context::run 9, drop_handle 8, direct entry 8, property hash 8, local_frame 7 |
| preact | v3 | 211 | mi_page_free_list_extend 22, Context::run 7, property hash 7, mi_wmalloc 6, drop_handle 5, alloc_gc 4 |
| vue | v3 | 206 | mi_page_free_list_extend 33, local_frame 7, leave 7, direct entry 7, PushRegisterPair 6, Context::run 5 |
| svelte | v3 | 38 | mi_page_free_list_extend 4, local_frame 3, mi_wmalloc 2, try_local_call 1, Context::run 1, transfer_return 1 |

The allocator's page free-list extension remains prominent, especially on Vue. The local VM dispatch loop fell from 26/340 to 7/235 on React and from 30/332 to 4/211 on Preact. React still sampled CopyNamedField and the return helper six times each. The Vue entry and return helpers each accounted for seven samples.

A separate debugger pass counted entries into the full and nursery collectors, keyed to each CDP operation, over three pages per framework per build. Both builds had zero major collections during update, move, filter and restore. The full collector ran once per page close. React and Vue entered the nursery collector once per page during a reset. Preact did so once per page during move. No framework entered either collector during update or restore. The probe measured frequency on these pages. It did not measure pause latency.

## Validation

All Cargo commands used Rust 1.99.1, a dedicated target directory, `--locked` and six jobs. Clippy with `--all-targets -- -D warnings` exited successfully. Cargo still printed dependency warnings from unchanged vendored packages. Project tests passed 42 unit and 819 integration cases. The separate boa_gc suite passed 44.

The engine is a vendored dependency. A temporary harness linked the project-built debug rlibs and adapted the module's private switches to process-level `BOA_NO_JIT` and `BOA_JIT_STATS`. It compared 17 cases with the JIT disabled and enabled, ran 20 native tests in total and checked anonymous executable mappings in `/proc/self/maps`. The call and spill probe recorded 737 direct entries, 735 matching PIC probes, two rebuilt frames and 1,471 additions. The constructor and enumeration probe recorded 446 fast constructions. The repeated-catch test recorded 8,409 direct entries. All 8,409 activations in that case were rebuilt for exception handling.

A separate Node comparison ran 37 programs against both modes of the linked engine with a collecting host function and Node's exposed GC. This included 12,000 seeded calls, polymorphic and replaced closures, 0–8 arguments and extra arguments, primitive and object values, strict and sloppy receivers, dynamic scope, defaults, nested calls, exceptions, finally, prototype changes, enumeration, constructors and proxies. Node 12 lacks the WeakRef case and has a different recursion limit. Weak references and the engine-specific overflow limit were checked in the Rust harness. The release CLI comparison ran 33 programs with collection hooks stubbed in both engines.

A 24-round stress test built a fresh 50,000-element linked list in each round, forced collections from nested calls and checked the sum of all fields. After each round and collection the heap held 130,128 managed bytes or 145,824 including tracking, and anonymous executable mappings occupied 8,192 bytes. After dropping the context and collecting, all three readings were zero.

Stock release CLI results matched the original stock binary on every row at Test262 revision `3bdf15a6e251c469fea90cc613486b84272785a7`. The requested selection had 19,233 unique variants, with 17,497 passes, 1,718 skips and 18 existing failures. The additional unwind selection had 2,976 variants, including 1,532 outside that set. The union had 20,765 unique variants, 18,785 passes, 1,959 skips and 21 existing failures. No outcomes changed.

The browser script runner used the default directories, plus for-in, Proxy, function statements and expressions, arrow functions, Function, object literals, super, Object.defineProperty, Object.freeze, Reflect.set, Object.defineProperties, Proxy/set and WeakRef. The extra pass covered try, throw, for-of, generator statements and expressions, and await.

With `tests/burst_memory.py` and 200 clients, combined RSS for four workers was 72,220,672 bytes after each of five bursts and after idle, for zero growth over 5,000 requests. The listener varied separately from 22,581,248 to 24,494,080 bytes.

Stock native fat LTO compiled successfully. Native thin LTO with 16 codegen units hit SIGILL in LLVM 23.1 at the same offset (`0xa4deeb5`) on the unmodified baseline and JIT v3. Thin LTO with `RUSTFLAGS="-C target-cpu=x86-64-v3"` and 16 units succeeded, and that binary matched all 33 release Node comparisons. Its update direct-entry and direct-return counts matched stock. It recorded 4,078 React additions, 1,001 Preact additions and zero additions on Vue and Svelte update. The thin binaries were excluded from the stock timing tables.

## Paired stock release measurements

The original binary came from the clean `d2e550e` checkout. Its Cargo fingerprint matched the final build, including the compiler, release profile, dependencies and `target-cpu=native`. Both used stock fat LTO and one codegen unit. The paired `run_bench_fast.sh` invocations each included their own Blood v0.1.14 control. The CDP script labels that binary 0.1.13. These tables use the actual 0.1.14 input.

| Binary | SHA-256 |
| --- | --- |
| d2e550e | `d092fc3f6483fa5d74a6bc3cb6c10e47145119001e25540508ab6cb5d3a4cb8a` |
| JIT v3 | `61fd242cd998724c90d85ab0b6d7c14bd3320013bf8f34f69df21c94a1208f2c` |
| Blood v0.1.14 | `54abd7f0cb42145f693a6f00c7dc41aefec8b1a920459214084040d1412be7ef` |

The numbers below are medians in milliseconds. Negative changes indicate faster execution. The runner used seven microbenchmark rounds, eight interaction rounds, four framework rounds and 24 CDP rounds. At every framework step it checked expected row count, total height, final row position and row height. It also compared every row's contents on the first measured round.

## Quieter pair

One-second CPU idle samples before, between and after the runs were 98.81%, 99.88% and 99.94%. Across the timed processes, mean CPU idle including the workload was 94.76% for d2e550e and 94.54% for JIT v3.

### Frameworks

| Workload | d2e550e | Blood with d2e550e | JIT v3 | Blood with v3 | Time change vs d2e550e |
| --- | ---: | ---: | ---: | ---: | ---: |
| react load | 97.35 | 44.56 | 95.15 | 45.36 | -2.3% |
| react update | 38.35 | 22.46 | 38.18 | 22.47 | -0.4% |
| react move | 36.12 | 19.37 | 36.76 | 19.83 | +1.8% |
| react filter | 25.99 | 12.87 | 26.72 | 12.56 | +2.8% |
| react restore | 42.56 | 21.53 | 41.59 | 20.70 | -2.3% |
| preact load | 63.82 | 40.25 | 62.91 | 41.27 | -1.4% |
| preact update | 35.21 | 22.29 | 33.15 | 22.44 | -5.9% |
| preact move | 61.84 | 45.04 | 59.96 | 45.49 | -3.0% |
| preact filter | 30.42 | 19.77 | 29.46 | 19.10 | -3.2% |
| preact restore | 49.72 | 32.14 | 48.62 | 31.69 | -2.2% |
| vue load | 61.16 | 36.84 | 60.64 | 37.83 | -0.9% |
| vue update | 28.55 | 19.96 | 27.53 | 19.80 | -3.6% |
| vue move | 27.10 | 15.75 | 26.16 | 15.88 | -3.5% |
| vue filter | 21.45 | 11.44 | 19.91 | 11.51 | -7.2% |
| vue restore | 30.91 | 16.46 | 29.14 | 15.99 | -5.7% |
| svelte load | 75.55 | 36.78 | 76.90 | 36.06 | +1.8% |
| svelte update | 5.96 | 4.85 | 6.01 | 4.76 | +0.8% |
| svelte move | 2.85 | 4.15 | 2.78 | 4.23 | -2.5% |
| svelte filter | 5.29 | 4.23 | 5.25 | 4.27 | -0.8% |
| svelte restore | 19.11 | 11.74 | 19.16 | 11.81 | +0.3% |

### Microbenchmarks

| Workload | d2e550e | Blood with d2e550e | JIT v3 | Blood with v3 | Time change vs d2e550e |
| --- | ---: | ---: | ---: | ---: | ---: |
| `loop_add_1m` | 0.242 | 0.280 | 0.260 | 0.278 | +7.4% |
| `obj_alloc_50k` | 5.471 | 5.943 | 5.341 | 6.063 | -2.4% |
| `prop_read_500k` | 0.485 | 13.569 | 0.494 | 13.623 | +1.9% |
| `closure_call_200k` | 0.670 | 3.668 | 0.754 | 3.819 | +12.5% |
| `map_get_set_50k` | 4.467 | 6.364 | 4.687 | 6.652 | +4.9% |
| `proxy_get_50k` | 3.920 | 9.292 | 3.948 | 9.273 | +0.7% |
| `dom_create_1k` | 2.422 | 1.567 | 2.619 | 1.474 | +8.1% |
| `dom_clone_1k` | 1.196 | 1.026 | 1.366 | 0.952 | +14.2% |
| `dom_append_1k` | 1.784 | 0.955 | 1.877 | 0.876 | +5.2% |
| `dom_remove_333` | 2.436 | 2.893 | 2.392 | 2.686 | -1.8% |
| `dom_remove_only_333` | 0.578 | 0.468 | 0.569 | 0.468 | -1.6% |
| `dom_insertBefore_move` | 0.266 | 0.273 | 0.249 | 0.246 | -6.4% |
| `dom_text_patch_1k` | 0.681 | 0.577 | 0.729 | 0.582 | +7.0% |
| `dom_sibling_walk_10k` | 0.429 | 0.459 | 0.417 | 0.437 | -2.8% |
| `dom_classname_1k` | 0.535 | 0.600 | 0.599 | 0.607 | +12.0% |
| `dom_innerHTML_1k` | 1.235 | 1.441 | 1.240 | 1.370 | +0.4% |

### Interactions

| Workload | d2e550e | Blood with d2e550e | JIT v3 | Blood with v3 | Time change vs d2e550e |
| --- | ---: | ---: | ---: | ---: | ---: |
| Create and lay out 1,000 rows | 3.416 | 2.659 | 3.643 | 2.639 | +6.6% |
| Parse and lay out a 1,000-row template | 2.210 | 2.018 | 2.390 | 2.052 | +8.1% |
| Update 100 of 1,000 live rows | 0.788 | 0.860 | 0.807 | 0.890 | +2.4% |
| Select and read 500 matching rows | 0.487 | 0.442 | 0.465 | 0.414 | -4.5% |
| Dispatch 1,000 bubbling events | 2.350 | 2.154 | 2.427 | 2.195 | +3.3% |
| Restyle and measure 1,000 rows | 0.781 | 0.922 | 0.875 | 0.942 | +12.0% |
| Parse and aggregate 10,000 objects | 2.470 | 4.034 | 1.806 | 4.005 | -26.9% |
| Build, filter and sort 10,000 records | 1.562 | 2.991 | 1.852 | 2.763 | +18.6% |
| Repaint and capture 300 tiles | 2.512 | 2.914 | 2.421 | 2.939 | -3.6% |

### CDP latency

| Workload | d2e550e | Blood with d2e550e | JIT v3 | Blood with v3 | Time change vs d2e550e |
| --- | ---: | ---: | ---: | ---: | ---: |
| Navigate + verify 100 paragraphs | 2.010 | 1.279 | 1.987 | 1.382 | -1.1% |
| Evaluate one expression | 0.183 | 0.199 | 0.184 | 0.202 | +0.5% |
| Query 100 DOM nodes | 0.245 | 0.267 | 0.255 | 0.275 | +4.1% |
| Build and read 200 list items | 0.458 | 0.371 | 0.527 | 0.377 | +15.1% |
| Dispatch 50 DOM events | 0.263 | 0.362 | 0.279 | 0.380 | +6.1% |
| Change style and measure geometry | 0.239 | 0.285 | 0.235 | 0.314 | -1.7% |
| Parse and sum 1,000 integers | 0.244 | 0.349 | 0.242 | 0.347 | -0.8% |
| Capture 640x480 PNG | 0.683 | 0.896 | 0.666 | 0.834 | -2.5% |

## First pair under higher background load

The first pair had idle samples of 94.50%, 93.22% and 96.33%. Mean CPU idle including the workload was 90.02% and 89.84%. It also recorded 12 improved interactions and one win against Blood. This pair is shown separately to make run-to-run variability visible.

### Frameworks

| Workload | d2e550e | Blood with d2e550e | JIT v3 | Blood with v3 | Time change vs d2e550e |
| --- | ---: | ---: | ---: | ---: | ---: |
| react load | 101.41 | 47.37 | 99.91 | 46.69 | -1.5% |
| react update | 39.60 | 23.84 | 38.60 | 23.26 | -2.5% |
| react move | 37.15 | 21.26 | 37.74 | 21.17 | +1.6% |
| react filter | 27.78 | 13.56 | 27.82 | 13.40 | +0.1% |
| react restore | 44.21 | 22.44 | 43.88 | 21.70 | -0.7% |
| preact load | 65.80 | 41.27 | 66.63 | 41.10 | +1.3% |
| preact update | 36.01 | 22.93 | 34.67 | 23.06 | -3.7% |
| preact move | 66.28 | 47.24 | 64.54 | 46.42 | -2.6% |
| preact filter | 31.29 | 20.46 | 31.41 | 20.90 | +0.4% |
| preact restore | 51.31 | 33.58 | 49.87 | 32.49 | -2.8% |
| vue load | 63.71 | 38.95 | 62.46 | 38.49 | -2.0% |
| vue update | 29.16 | 20.54 | 27.81 | 20.12 | -4.6% |
| vue move | 28.05 | 16.53 | 26.99 | 17.38 | -3.8% |
| vue filter | 21.59 | 11.86 | 20.46 | 11.99 | -5.2% |
| vue restore | 31.61 | 17.09 | 30.25 | 17.39 | -4.3% |
| svelte load | 77.53 | 36.18 | 78.87 | 35.76 | +1.7% |
| svelte update | 6.04 | 4.80 | 5.84 | 4.69 | -3.3% |
| svelte move | 2.76 | 4.05 | 2.63 | 4.06 | -4.7% |
| svelte filter | 5.42 | 4.00 | 5.17 | 3.95 | -4.6% |
| svelte restore | 19.43 | 12.10 | 19.56 | 12.08 | +0.7% |

### Microbenchmarks

| Workload | d2e550e | Blood with d2e550e | JIT v3 | Blood with v3 | Time change vs d2e550e |
| --- | ---: | ---: | ---: | ---: | ---: |
| `loop_add_1m` | 0.232 | 0.275 | 0.253 | 0.269 | +9.1% |
| `obj_alloc_50k` | 5.039 | 5.888 | 5.518 | 5.915 | +9.5% |
| `prop_read_500k` | 0.462 | 13.249 | 0.519 | 13.898 | +12.3% |
| `closure_call_200k` | 0.653 | 3.649 | 0.748 | 3.817 | +14.5% |
| `map_get_set_50k` | 4.745 | 6.700 | 5.180 | 6.810 | +9.2% |
| `proxy_get_50k` | 4.062 | 9.878 | 4.301 | 10.037 | +5.9% |
| `dom_create_1k` | 2.506 | 1.505 | 3.067 | 1.747 | +22.4% |
| `dom_clone_1k` | 1.081 | 0.975 | 1.804 | 1.047 | +66.9% |
| `dom_append_1k` | 1.702 | 1.002 | 2.170 | 1.140 | +27.5% |
| `dom_remove_333` | 2.776 | 2.817 | 2.754 | 3.120 | -0.8% |
| `dom_remove_only_333` | 0.588 | 0.486 | 0.605 | 0.508 | +2.9% |
| `dom_insertBefore_move` | 0.283 | 0.275 | 0.288 | 0.304 | +1.8% |
| `dom_text_patch_1k` | 0.694 | 0.586 | 0.797 | 0.604 | +14.8% |
| `dom_sibling_walk_10k` | 0.437 | 0.444 | 0.457 | 0.450 | +4.6% |
| `dom_classname_1k` | 0.563 | 0.591 | 0.609 | 0.603 | +8.2% |
| `dom_innerHTML_1k` | 1.394 | 1.513 | 1.402 | 1.430 | +0.6% |

### Interactions

| Workload | d2e550e | Blood with d2e550e | JIT v3 | Blood with v3 | Time change vs d2e550e |
| --- | ---: | ---: | ---: | ---: | ---: |
| Create and lay out 1,000 rows | 3.665 | 2.843 | 4.047 | 2.897 | +10.4% |
| Parse and lay out a 1,000-row template | 2.649 | 2.173 | 2.618 | 2.261 | -1.2% |
| Update 100 of 1,000 live rows | 0.838 | 0.874 | 0.840 | 0.902 | +0.2% |
| Select and read 500 matching rows | 0.473 | 0.405 | 0.484 | 0.417 | +2.3% |
| Dispatch 1,000 bubbling events | 2.552 | 2.288 | 2.536 | 2.175 | -0.6% |
| Restyle and measure 1,000 rows | 0.830 | 0.970 | 0.865 | 0.973 | +4.2% |
| Parse and aggregate 10,000 objects | 2.598 | 4.297 | 2.205 | 4.219 | -15.1% |
| Build, filter and sort 10,000 records | 2.048 | 2.914 | 2.111 | 3.004 | +3.1% |
| Repaint and capture 300 tiles | 2.391 | 2.876 | 2.471 | 2.889 | +3.3% |

### CDP latency

| Workload | d2e550e | Blood with d2e550e | JIT v3 | Blood with v3 | Time change vs d2e550e |
| --- | ---: | ---: | ---: | ---: | ---: |
| Navigate + verify 100 paragraphs | 2.267 | 1.405 | 2.035 | 1.401 | -10.2% |
| Evaluate one expression | 0.192 | 0.204 | 0.198 | 0.212 | +3.1% |
| Query 100 DOM nodes | 0.265 | 0.279 | 0.274 | 0.286 | +3.4% |
| Build and read 200 list items | 0.512 | 0.375 | 0.545 | 0.379 | +6.4% |
| Dispatch 50 DOM events | 0.284 | 0.389 | 0.306 | 0.422 | +7.7% |
| Change style and measure geometry | 0.259 | 0.343 | 0.282 | 0.353 | +8.9% |
| Parse and sum 1,000 integers | 0.261 | 0.356 | 0.277 | 0.394 | +6.1% |
| Capture 640x480 PNG | 0.725 | 0.931 | 0.796 | 0.988 | +9.8% |
