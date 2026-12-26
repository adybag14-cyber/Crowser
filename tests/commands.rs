//! End-to-end contracts shared with Blood Browser. All pages are local.
use serde_json::{Value, json};
use std::process::{Command, Output};

fn invoke(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_crowser"))
        .args(args)
        .output()
        .unwrap()
}
fn run(args: &[&str]) -> Vec<u8> {
    let output = invoke(args);
    assert!(
        output.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    output.stdout
}
fn json(args: &[&str]) -> Value {
    serde_json::from_slice(&run(args)).unwrap()
}

#[test]
fn combined_reads_share_one_live_document() {
    let v = json(&[
        "render",
        "--html",
        "<h1>Draft</h1>",
        "--actions",
        r#"[{"evaluate":"document.querySelector('h1').textContent='Final'"}]"#,
        "--outputs",
        "text,html,markdown,data",
        "--selector",
        "h1",
        "--script",
        "document.querySelector('h1').textContent='Last'",
    ]);
    assert_eq!(
        v,
        json!({"text":"Final","markdown":"# Final\n","html":"<h1>Final</h1>","data":"Last"})
    )
}
#[test]
fn link_resolution_origins_deduplication_and_visibility() {
    let v = json(&[
        "links",
        "https://example.org/a",
        "--html",
        r#"<base href='/docs/'><a href=book>One</a>
        <a href=book>Again</a><p hidden><a href=hide>Hidden</a></p>
        <a href='https://other.example/' rel='nofollow'>Two</a><a href='javascript:alert(1)'>X</a>"#,
    ]);
    assert_eq!(
        v,
        json!([
            {"text":"One","url":"https://example.org/docs/book","rel":"","internal":true},
            {"text":"Two","url":"https://other.example/","rel":"nofollow","internal":false}
        ])
    )
}
#[test]
fn scoped_fields_use_independent_match_lists() {
    let v = json(&[
        "extract",
        "--html",
        "<li data-id='1'><a href='/tea'>Tea</a><b>USD 4.75</b><li data-id='2'><a href='/mint'>Mint</a>",
        "https://cafe.test/",
        "--spec",
        r#"{"menu":{"selector":"li","all":true,"fields":{"id":{"attr":"data-id","type":"number"},"url":{"selector":"a","attr":"href","absolute":true},"price":{"selector":"b","regex":"USD (.+)","group":1,"type":"number"}}}}"#,
    ]);
    assert_eq!(
        v,
        json!({"menu":[{"id":1,"url":"https://cafe.test/tea","price":4.75},{"id":2,"url":"https://cafe.test/mint","price":null}]})
    )
}
#[test]
fn table_expansion_and_csv_quoting() {
    let h = "<table><tr><th>Item<th>Size<th>USD<tr><td rowspan=2>Tea, hot<td>S<td>3<tr><td colspan=2>L</table>";
    let v = json(&["tables", "--html", h]);
    assert_eq!(
        v,
        json!([[
            ["Item", "Size", "USD"],
            ["Tea, hot", "S", "3"],
            ["Tea, hot", "L", ""]
        ]])
    );
    let csv = run(&["tables", "--format", "csv", "--html", h]);
    assert_eq!(
        csv,
        b"Item,Size,USD\r\n\"Tea, hot\",S,3\r\n\"Tea, hot\",L,\r\n"
    )
}
#[test]
fn metadata_supports_microdata_and_json_ld() {
    let v = json(&[
        "metadata",
        "--html",
        r#"<html lang='en'><meta property="og:title" content="Tea">
        <script type="application/ld+json">{"ok":1}</script><article itemscope itemtype="Product">
        <span itemprop="name">Mint</span></article>"#,
    ]);
    assert_eq!(v["title"], "Tea");
    assert_eq!(v["language"], "en");
    assert_eq!(v["json_ld"][0]["ok"], 1);
    assert_eq!(v["microdata"][0]["properties"]["name"][0], "Mint")
}
#[test]
fn markdown_handles_inline_and_block_boundaries() {
    assert_eq!(
        run(&[
            "markdown",
            "--html",
            "<h1><b>Menu</b></h1><p>A<i> word </i>B</p><ul><li>one<ul><li>two</ul></ul>"
        ]),
        b"# Menu\n\nA *word* B\n\n- one\n  - two\n"
    );
    assert_eq!(
        run(&[
            "markdown",
            "--html",
            r#"<pre><code class="language-rust">fn main() {}</code></pre>"#
        ]),
        b"\x60\x60\x60rust\nfn main() {}\n\x60\x60\x60\n"
    )
}
#[test]
fn timers_promises_and_form_events() {
    assert_eq!(
        run(&[
            "text",
            "--html",
            r#"<input><button onclick="setTimeout(()=>document.querySelector('p').textContent=document.querySelector('input').value,30)">Go</button><p>Wait</p>"#,
            "--selector",
            "p",
            "--actions",
            r#"[{"type":"input","text":"Ada"},{"click":"button"},{"wait_function":"document.querySelector('p').textContent==='Ada'"}]"#
        ]),
        b"Ada"
    );
    assert_eq!(
        json(&[
            "eval",
            "--html",
            "",
            "--script",
            "Promise.resolve([1,true,null])"
        ]),
        json!([1, true, null])
    )
}
#[test]
fn disabled_scripts_and_hidden_nodes() {
    let h = "<style>.no{display:none}</style><p>Before <span class=no>hide</span></p><script>document.querySelector('p').textContent='After'</script>";
    assert_eq!(run(&["text", "--html", h, "--no-js"]), b"Before");
    assert_eq!(run(&["text", "--html", h]), b"After")
}
#[test]
fn capture_clips_and_scales() {
    let h = "<body style='margin:0'><div style='width:30px;height:10px;background:#de3400'></div>";
    let png = run(&[
        "screenshot",
        "--html",
        h,
        "--selector",
        "div",
        "--scale",
        "2",
    ]);
    let img = image::load_from_memory(&png).unwrap().to_rgb8();
    assert_eq!(img.dimensions(), (60, 20));
    assert_eq!(img.get_pixel(5, 5).0, [222, 52, 0]);
    let jpeg = run(&[
        "screenshot",
        "--html",
        h,
        "--viewport",
        "32x20",
        "--format",
        "jpeg",
    ]);
    assert_eq!(&jpeg[..2], &[255, 216]);
    assert_eq!(image::load_from_memory(&jpeg).unwrap().height(), 20)
}
#[test]
fn print_produces_indexed_pages_with_text() {
    let out = run(&[
        "pdf",
        "--html",
        "<h1>Print</h1>",
        "--paper",
        "a4",
        "--page-ranges",
        "1",
    ]);
    assert!(out.starts_with(b"%PDF-"));
    let str = String::from_utf8_lossy(&out);
    assert!(str.contains("/Count 1") && str.contains("/ToUnicode") && str.contains("startxref"));
}
#[test]
fn multiple_urls_keep_order() {
    let rows = String::from_utf8(run(&[
        "text",
        "-j",
        "2",
        "data:text/plain,North",
        "data:text/plain,South",
    ]))
    .unwrap();
    let rows = rows
        .lines()
        .map(|s| serde_json::from_str::<Value>(s).unwrap())
        .collect::<Vec<_>>();
    assert_eq!(rows[0]["content"], "North");
    assert_eq!(rows[1]["content"], "South");
    assert_eq!(rows[1]["status"], 200)
}
#[test]
fn invalid_requests_and_timeout_status() {
    for args in [
        vec!["text", "--html", "x", "--scale", "10"],
        vec!["render", "--html", "x", "--outputs", "text,text"],
        vec!["extract", "--html", "x"],
        vec!["eval", "--html", "x"],
    ] {
        assert_eq!(invoke(&args).status.code(), Some(2))
    }
    assert_eq!(
        invoke(&["text", "--html", "x", "--selector", "h1"])
            .status
            .code(),
        Some(6)
    );
    assert_eq!(
        invoke(&[
            "text",
            "--html",
            "x",
            "--timeout",
            "100",
            "--delay-ms",
            "500"
        ])
        .status
        .code(),
        Some(5)
    )
}
