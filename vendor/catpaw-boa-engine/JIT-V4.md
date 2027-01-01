# JIT v4 on Linux x86-64

On the quietest of three 12-round runs, v4 improved 15 of 16 interactions over 4cda888. Svelte filter rose from 5.09 to 5.28 ms. Only Svelte move beat Blood v0.1.14 among these interactions. All six JS cases beat Blood in the balanced run.

Property storage keeps four inline values. Overflow buffers up to 32 slots share 64-buffer pages in three capacity classes. Large buffers use ThinVec. The non-moving GC pools boxes of 120, 144, 152, 200 and 208 bytes. Measured sizes were 120 for ordinary objects, 144 for environments, 152 for mapped arguments and 208 for functions. Sweep releases empty pages and retains typed destruction. A for-in cursor lives inside the iterator record and allocates its snapshot only on fallback.

A four-way call cache checks the live allocation type, closure identity, realm, capacity, depth and instruction budget. Eligible calls use x86-64 call and ret with up to 16 deferred activations. The VM stack owns values throughout. Counted releases handle object edges. Strings, symbols and bigints can still need typed Drop. Host getters, unclassified natives, exceptions and stack inspection resume with visible VM frames. The nextSibling DOM getter alone accounted for 12,761 rebuilt Preact frames in the debug probe.

## Update profiling

Separate processes measured the difference between load plus update at seed 182 and load alone. Direct includes both entry paths. The last column counts returns that used no typed drop call.

| Framework | Direct v3 → v4 | Rebuilt v3 → v4 | Avoided rebuild in v4 | Native entries | Native returns | No typed drop |
|---|---:|---:|---:|---:|---:|---:|
| React | 101622 → 122834 | 49377 → 6396 | 94.8% | 113832 | 108660 | 70478 |
| Preact | 28101 → 47021 | 18375 → 16874 | 64.1% | 36024 | 24453 | 12729 |
| Vue | 72188 → 88974 | 32510 → 3888 | 95.6% | 73023 | 70682 | 23495 |
| Svelte | 8780 → 8983 | 2227 → 1090 | 87.9% | 6572 | 5753 | 5255 |

The top five exits are weighted by frames reconstructed. V3 causes come from a temporary debug probe. V4 counters use `BOA_JIT_STATS=1`. Helpers count calls including successful fast paths.

| Framework | V3 rebuilds | V4 rebuilds | V4 helpers |
|---|---:|---:|---:|
| React | PushBinding 17837, GetLocator 9144, GetPropertyByName 8834, GetPropertyByValue 5974, BitOr 3908 | Call 2142, Poll 1897, PrepareNamedCall 971, New 445, InvokeNamedArg 303 | StoreLiteral 51671, Case 36338, GetPropertyByName 25024, IteratorDone 23993, IteratorNext 23992 |
| Preact | GetNameGlobal 7988, GetNameAndLocator 2999, GetPropertyByName 2994, StoreZero 2918, In 993 | GetPropertyByName 12761, Poll 1431, Call 1357, SetPropertyByName 983, GetPropertyByValue 290 | StoreLiteral 65679, JumpIfLooseDifferent 62393, JumpIfLooseNull 29884, DefVar 28001, DefInitVar 28001 |
| Vue | GetPropertyByName 10988, GetNameGlobal 7910, In 6968, PushBinding 4937, Stacked 1013 | Call 1931, Poll 1526, SetPropertyByName 290, SetAccumulator 78, InvokeNamedArg 40 | StoreLiteral 72376, GetArgument 44994, PutLexicalValue 31989, GetPropertyByName 28988, JumpIfFalse 27948 |
| Svelte | GetPropertyByValuePush 500, GetLocator 469, GetNameAndLocator 303, GetPrivateField 271, Call 213 | SetPropertyByName 300, Call 216, PushScope 201, SetPropertyByValue 200, IncrementLoopIteration 102 | BitwiseLiteral 6208, SetNameByLocator 4045, GetLocator 3650, This 2728, GetArgument 2087 |

React CopyNamedField helper calls fell from 53,974 to 1 and SwitchLiteral calls from 5,502 to zero. PushRegisterPair helper calls reached zero on all four frameworks. V3 already inlined nullish checks and dense array length. The guarded In, iterator and global lookup paths still use Rust. Preact had 7,999 GetLengthProperty and 7,999 GetNameGlobal helper calls on both revisions.

A gated Linux SIGPROF sampler recorded exclusive instruction pointers during 96 updates per framework and build. It unwound selected allocator and drop symbols. Counts are noisy and include host work. Inlined code loses separate symbol attribution.

V3 page extension stacks included function environments on React (23), Preact (18) and Vue (27), plus Vue lexical scopes (6). Other callers included cached instance buffers on React (12), cached record creation on Preact (19) and Vue (28), and mapped arguments on Preact (12) and Vue (10). Allocation stacks also reached React for-in creation and mapped arguments on Preact and Vue. Handle drops appeared under transfer_return and leave. Remaining page extension stacks in v4 included environment page allocation, binding buffers, and layout. Svelte had few samples and an increased share.

| Framework | All samples | mi_page_free_list_extend | mi_wmalloc | drop_handle | Page extension share |
|---|---:|---:|---:|---:|---:|
| React | 1256 → 782 | 59 → 26 | 18 → 20 | 31 → 1 | 4.7% → 3.3% |
| Preact | 966 → 851 | 76 → 48 | 22 → 15 | 23 → 1 | 7.9% → 5.6% |
| Vue | 785 → 614 | 89 → 36 | 6 → 9 | 21 → 0 | 11.3% → 5.9% |
| Svelte | 172 → 152 | 5 → 10 | 8 → 2 | 3 → 1 | 2.9% → 6.6% |

## Checks

- Rust 1.99.1 with six jobs and locked dependencies. All-target Clippy with warnings denied, 862 workspace tests and 45 GC tests passed. Cargo reported existing dependency deprecations in parley and catpaw-net. The 26 JIT unit tests passed in isolation using the same dependency artifacts. Unrelated tests requiring vendored dev dependencies were excluded from that temporary harness.
- All 155 differential cases matched 4cda888. Node 24.13.0 agreed on 154. Replacing the prototype during active for-in added a key only in Boa on both builds. The linked tests used real GC and both VM modes. The release CLI used a no-op collection hook.
- Across two collections, 512 cyclic records produced 384 then 128 cleanups, with no duplicates. Extra empty job drains between collections suppressed the second batch on both Boa revisions.
- Test262 at 3bdf15a6e251c469fea90cc613486b84272785a7 matched baseline row for row. The core 19,233 had 17,497 passes, 1,718 skips and 18 failures. Including unwind cases, 20,765 had 18,785 passes, 1,959 skips and 21 failures.
- Each of 24 rounds retained 133,952 managed bytes, 203,032 including tracking and pages, and 16,384 executable bytes after collecting a 50,000-node list of 27-field records. All readings reached zero after context teardown.
- With 200 clients and 5,000 requests, aggregate RSS for four workers stayed at 74,252,288 bytes after each burst and after idle.

## Stock fat LTO timings

All values are median milliseconds. The 12-round framework run interleaved all three binaries using all six orders, one warmup and the lab framework driver. Every step checked row count, total height, last row position and height. The first measured round checked all row contents. The paired `run_bench_fast.sh` runs used separate Blood v0.1.14 controls A and B for 4cda888 and v4.

Mean CPU idle including the benchmark was 93.88% for the baseline, 93.54% for v4 and 93.15% for the 12-round run. These are the quietest complete measurements by CPU idle. The other two 12-round runs averaged 80.86% and 85.32% idle. React, Preact and Vue improved over baseline on every interaction across all three runs. Svelte was load sensitive. In the 85.32% run, move, filter and restore were 8.3%, 12.3% and 11.9% slower than baseline.

| Framework task | 4cda888 | V4 | Blood | 4r base | 4r Blood A | 4r v4 | 4r Blood B |
|---|---:|---:|---:|---:|---:|---:|---:|
| React load | 106.16 | 95.84 | 49.35 | 101.59 | 47.94 | 90.98 | 46.75 |
| React update | 41.11 | 31.25 | 24.92 | 39.50 | 23.94 | 28.98 | 23.27 |
| React move | 41.89 | 34.01 | 29.54 | 37.66 | 21.57 | 27.55 | 20.11 |
| React filter | 29.05 | 23.07 | 14.06 | 27.47 | 13.39 | 20.77 | 13.39 |
| React restore | 46.01 | 35.81 | 23.95 | 43.04 | 22.08 | 33.57 | 21.22 |
| Preact load | 66.27 | 59.05 | 42.11 | 66.22 | 41.89 | 56.65 | 41.56 |
| Preact update | 35.44 | 29.49 | 23.49 | 35.81 | 23.03 | 28.34 | 23.17 |
| Preact move | 58.34 | 54.16 | 40.77 | 62.31 | 46.39 | 53.58 | 49.47 |
| Preact filter | 31.41 | 26.68 | 20.43 | 30.24 | 20.37 | 26.58 | 20.95 |
| Preact restore | 50.75 | 44.10 | 32.58 | 50.81 | 33.30 | 44.30 | 34.23 |
| Vue load | 62.03 | 56.39 | 37.80 | 62.33 | 37.39 | 56.66 | 37.40 |
| Vue update | 28.48 | 21.37 | 20.47 | 28.36 | 20.32 | 21.57 | 20.06 |
| Vue move | 27.87 | 20.03 | 16.41 | 27.51 | 16.12 | 20.65 | 15.96 |
| Vue filter | 20.36 | 15.56 | 11.67 | 20.77 | 11.86 | 15.55 | 11.41 |
| Vue restore | 30.19 | 23.29 | 17.14 | 30.27 | 17.10 | 23.95 | 16.32 |
| Svelte load | 79.96 | 77.89 | 41.95 | 81.09 | 37.00 | 79.26 | 37.04 |
| Svelte update | 5.74 | 5.51 | 4.76 | 5.84 | 5.00 | 5.67 | 4.86 |
| Svelte move | 3.06 | 2.95 | 3.80 | 2.67 | 4.01 | 2.73 | 4.31 |
| Svelte filter | 5.09 | 5.28 | 4.91 | 5.27 | 4.10 | 5.59 | 4.27 |
| Svelte restore | 20.42 | 19.69 | 10.78 | 20.80 | 12.16 | 20.41 | 11.97 |

The six JS cases used the same balanced 12-round order and checked results on every call. CPU idle averaged 94.36%. The last four columns give the paired script’s seven-round medians. Object allocation changed rank between the two runs.

| JS task | 4cda888 | V4 | Blood | 7r base | 7r Blood A | 7r v4 | 7r Blood B |
|---|---:|---:|---:|---:|---:|---:|---:|
| loop_add_1m | 0.249 | 0.261 | 0.269 | 0.255 | 0.260 | 0.271 | 0.279 |
| obj_alloc_50k | 5.460 | 5.376 | 5.703 | 5.611 | 5.964 | 6.033 | 5.911 |
| prop_read_500k | 0.432 | 0.462 | 13.406 | 0.497 | 13.553 | 0.503 | 14.019 |
| closure_call_200k | 0.801 | 0.810 | 3.848 | 0.785 | 3.795 | 0.879 | 4.031 |
| map_get_set_50k | 4.601 | 4.640 | 6.691 | 4.780 | 6.782 | 4.444 | 6.921 |
| proxy_get_50k | 4.281 | 4.318 | 9.882 | 4.312 | 9.888 | 4.261 | 9.723 |

The remaining rows cover seven-round DOM cases, eight-round interactions and 24-round CDP operations. The CDP script labels its v0.1.14 input v0.1.13.

| Task | 4cda888 | Blood A | V4 | Blood B |
|---|---:|---:|---:|---:|
| dom_create_1k | 2.846 | 1.532 | 2.572 | 1.552 |
| dom_clone_1k | 1.383 | 0.964 | 1.399 | 0.974 |
| dom_append_1k | 1.852 | 0.937 | 2.020 | 0.921 |
| dom_remove_333 | 2.681 | 2.784 | 2.541 | 2.663 |
| dom_remove_only_333 | 0.529 | 0.501 | 0.462 | 0.441 |
| dom_insertBefore_move | 0.271 | 0.270 | 0.263 | 0.259 |
| dom_text_patch_1k | 0.740 | 0.607 | 0.794 | 0.580 |
| dom_sibling_walk_10k | 0.454 | 0.461 | 0.438 | 0.442 |
| dom_classname_1k | 0.636 | 0.612 | 0.675 | 0.588 |
| dom_innerHTML_1k | 1.288 | 1.428 | 1.235 | 1.369 |
| Create and lay out 1,000 rows | 3.018 | 2.665 | 3.454 | 2.890 |
| Parse and lay out a 1,000-row template | 1.837 | 2.155 | 1.894 | 2.186 |
| Update 100 of 1,000 live rows | 0.872 | 0.957 | 1.061 | 0.998 |
| Select and read 500 matching rows | 0.482 | 0.417 | 0.513 | 0.430 |
| Dispatch 1,000 bubbling events | 2.732 | 2.314 | 2.870 | 2.415 |
| Restyle and measure 1,000 rows | 0.889 | 0.974 | 1.041 | 1.253 |
| Parse and aggregate 10,000 objects | 2.085 | 4.117 | 1.788 | 4.397 |
| Build, filter and sort 10,000 records | 1.925 | 2.886 | 2.093 | 3.025 |
| Repaint and capture 300 tiles | 2.695 | 2.945 | 2.642 | 2.975 |
| Navigate + verify 100 paragraphs | 1.860 | 1.331 | 1.952 | 1.346 |
| Evaluate one expression | 0.188 | 0.195 | 0.196 | 0.210 |
| Query 100 DOM nodes | 0.254 | 0.269 | 0.265 | 0.277 |
| Build and read 200 list items | 0.484 | 0.366 | 0.490 | 0.376 |
| Dispatch 50 DOM events | 0.290 | 0.383 | 0.309 | 0.390 |
| Change style and measure geometry | 0.245 | 0.314 | 0.258 | 0.330 |
| Parse and sum 1,000 integers | 0.256 | 0.346 | 0.260 | 0.352 |
| Capture 640x480 PNG | 0.779 | 0.999 | 0.702 | 0.897 |

SHA-256 prefixes for 4cda888, v4 and Blood v0.1.14 were `218378e3166aad32`, `6f4210fed2688883`, `54abd7f0cb42145f`.
