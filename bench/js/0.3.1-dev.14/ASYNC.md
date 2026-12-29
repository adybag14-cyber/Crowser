# Array.fromAsync in Crowser 0.3.1-dev.14

These are the asynchronous variants excluded from the [script checks](TEST262.md). Their results are reported separately. A pass requires a single upstream Test262 completion message without a failure or an observed script error.

| Crowser | Passed | Failed | Timeout | Process exit | Invalid output |
| --- | ---: | ---: | ---: | ---: | ---: |
| [0.3.1-dev.5](../0.3.1-dev.5/async-array.json.gz) | 0 | 184 | 0 | 0 | 0 |
| [0.3.1-dev.14](../0.3.1-dev.14/async-array.json.gz) | 184 | 0 | 0 | 0 | 0 |

The runner executes 94 upstream files in 184 strict and non-strict variants. It loads the original harness, completion handler, declared helpers and test source as classic scripts in a new process for each variant. The page receives 4.5 seconds and the parent process waits at most eight seconds. The process address space is limited to 1 GiB.

[Runner](../test262_async.py) · [Report checker](../async_report.py) · [Lab instructions](../README.md)
