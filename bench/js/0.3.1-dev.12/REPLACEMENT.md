# Replacing a list in a long-lived Crowser 0.3.1-dev.12 page

Each row follows a new process through 48 complete replacements of a 1,000-row list in one tab. Layout dimensions and all 1,000 rows were checked after every replacement.

| Path | Initial MiB | Last MiB | Peak sampled MiB | Growth MiB | First four ms | All 48 ms | Last four ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [HTML template](replace-template.json) | 42.7 | 102.2 | 102.2 | +59.5 | 15.49 | 11.69 | 10.53 |
| [DOM operations](replace-mount.json) | 42.7 | 102.4 | 102.4 | +59.7 | 24.21 | 17.13 | 17.19 |

Initial memory is measured after navigation. Each later sample reads the browser process’s Linux resident set after verifying the rows. It includes allocator capacity and any live or collectable objects. Growth by itself does not establish a leak. No collection was forced.

The first and last groups show arithmetic means. The full run shows its median. Each elapsed time includes the local DevTools request, JavaScript, the layout read and the reply. Row verification is outside the timer. This single-process diagnostic has no cross-browser ranking. The [balanced timing trial](README.md) creates fresh contexts every 12 measurements.

[Driver](../replacement.mjs) · [Report checker](../replacement_report.py) · [Lab instructions](../README.md)
