# Crowser port plan

Source snapshot [7930f96](https://github.com/context-dot-dev/blood-browser/tree/7930f96fe879378198cea02b83ea434246986418), reference executable v0.1.1 on Linux x86-64. Target a standalone Cargo build with no runtime dependency on Blood, Node or Chromium.

- [x] Inventory source packages, user interfaces and reference runtime. Verify upstream SHA-256.
- [ ] Build a Rust page pipeline with a shared DOM, network policy, JavaScript, actions and waits.
- [ ] Port extraction from pkg/extract including structured records, tables, metadata and Markdown.
- [ ] Port pkg/app page commands, batch rendering, file output, diagnostics and flags.
- [ ] Render screenshots, PDFs and combined outputs.
- [ ] Port HTTP jobs, sessions, CDP, WebDriver and BiDi. Exercise real client libraries.
- [ ] Port MCP transports, page tools, scripts and agent workflows.
- [ ] Check representative upstream behaviours, record coverage and gaps.
- [ ] Benchmark the release build against the verified executable on matching inputs, checking outputs before comparing. Include samples, method and limits.
- [ ] Package documentation, build instructions and results.

Prioritise reachable end-to-end features. Track partial coverage separately from passing examples.
