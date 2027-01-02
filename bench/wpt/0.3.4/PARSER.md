# Packaged browser checks on the HTML parser

All three published Linux x64 executables ran the same 173 html5lib parser URLs with four local workers. The Crowser programs came from the musl archives. This is a separate check of the same-origin iterator fix. These outcomes never replace entries in the native CPU run.

| Input | URLs | Checks | 0.3.3 URLs | 0.3.4 URLs | Blood 0.1.14 URLs | 0.3.3 checks | 0.3.4 checks | Blood checks |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Blob URL | 61 | 1,945 | 4 | 54 | 60 | 203 | 1,923 | 1,944 |
| Document write | 56 | 1,739 | 13 | 47 | 56 | 956 | 1,716 | 1,739 |
| Character at a time | 56 | 1,739 | 13 | 47 | 56 | 956 | 1,716 | 1,739 |
| Total | 173 | 5,423 | 30 | 148 | 172 | 2,115 | 5,355 | 5,422 |

An earlier cross-frame property reader provided array iteration for node lists but missed other iterable collections, including element attributes. The HTML parser checks walk the document in a child frame. Reading a missing iterator could stop that walk before a tree comparison. The release resolves the actual iterator in the child realm.

A complete page requires an OK harness result and a pass on every reported subtest. The verifier compares exact subtest names and occurrences across the three runs.

[All results](parser-packages.json.gz) · [Verifier](../../../tests/wpt/packaged_parser.py) · [Full WPT comparison](README.md)
