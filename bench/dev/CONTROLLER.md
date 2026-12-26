# Browser client compatibility

The native [controller build at db9b616](https://github.com/adybag14-cyber/Crowser/tree/db9b6169340fa108fa14561943d6336c59ca6310) passed **244 of 360** upstream cases on Linux x64. It recovered 22 cases without losing an earlier pass. The original Blood Browser 0.1.1 passed 345. Protocol coverage alone does not predict the outcome of a full client suite.

| Client | Cases | Crowser 0.3.0-dev.2 | Crowser 0.3.0-dev.4 | Blood 0.1.1 | Both newer Crowser and Blood |
| --- | ---: | ---: | ---: | ---: | ---: |
| Playwright | 163 | 89 | 90 | 156 | 86 |
| Puppeteer | 157 | 108 | 114 | 157 | 114 |
| Direct CDP | 40 | 25 | 40 | 32 | 32 |
| Total | 360 | 222 | 244 | 345 | 232 |

The 40 direct protocol cases now include the formerly failing target lifecycle, context disposal, deadline, input, exception, descriptor, DOM update and pipelining scenarios. Playwright gained double click. Puppeteer gained double click, long strings, thrown strings, exception names, unusual number serialization and modified keystrokes.

The full run still missed 73 Playwright and 43 Puppeteer cases. One Playwright history case hit the client memory limit even when run alone. It is recorded as a failure. Cross-origin frames, navigation and network events remain areas of incomplete coverage.

## Method

The [driver](../../tests/cdp_matrix.py) runs the original [upstream tests](https://github.com/context-dot-dev/blood-browser/tree/7930f96fe879378198cea02b83ea434246986418/tests/cdp) with four requested jobs and an eight-second case timeout. Groups that exceed client limits are retried in smaller parts. The [comparison](../protocols.py) pairs each library and test name in occurrence order. All Blood outcomes use the existing control on this host. The two Crowser runs use separate native release builds. Portable archives are different binaries.

- [Earlier results](0.3.0-dev.2-protocol.json) use SHA-256 `00d575eb6bcb759d090c9725bea3fa215e67baad3f5decb8b3905e0099edce2f`.
- [Controller results](0.3.0-dev.4-protocol.json) use SHA-256 `b1616a18a65edc73ddc38482fec4c1083258db41733ed6faf8f7b9b211863309`.

The direct [WebSocket test](../../tests/cdp_remote.mjs) also checks that reading an accessor descriptor leaves the getter untouched, a closed page disappears from discovery, and command order survives a burst of requests. See [test setup](../../TESTING.md) and [engine limits](../../ENGINE.md).
