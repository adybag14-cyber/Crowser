# IndexedDB repeat checks

The [full comparison](README.md) used five workers. These repeats used 2 workers per group with the same binaries, pages and timeouts. Each listed prefix includes all its variants, including any that passed on the first attempt. These results do not replace the first run.

Of 8 files, 7 changed to pass and 0 lost a pass.

| ID | First attempt | ms | Repeat | ms |
| --- | --- | ---: | --- | ---: |
| IndexedDB/idbindex-multientry.any.html | pass | 8933 | pass | 6847 |
| IndexedDB/idbindex-multientry.any.serviceworker.html | timeout | 10016 | pass | 8321 |
| IndexedDB/idbindex-multientry.any.sharedworker.html | timeout | 10029 | pass | 7108 |
| IndexedDB/idbindex-multientry.any.worker.html | timeout | 10019 | pass | 6901 |
| IndexedDB/interleaved-cursors-small.any.html | timeout | 23015 | pass | 20411 |
| IndexedDB/interleaved-cursors-small.any.serviceworker.html | timeout | 23014 | pass | 21862 |
| IndexedDB/interleaved-cursors-small.any.sharedworker.html | timeout | 23012 | pass | 20511 |
| IndexedDB/interleaved-cursors-small.any.worker.html | timeout | 23013 | pass | 20237 |

[Reproduction](../../../../tests/wpt/README.md#indexeddb-repeat-checks)
