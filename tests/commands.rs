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

#[test]
fn constructors_are_stable_across_first_dom_access() {
    let value = json(&[
        "eval",
        "--html",
        "<article>yes</article>",
        "--script",
        r#"
        const element=document.querySelector('article');
        const original=HTMLInputElement;
        const kept=Object.getPrototypeOf(document.createElement('input'));
        HTMLInputElement=null;
        [element instanceof Element,element instanceof HTMLElement,
         kept===original.prototype, document.createElement('input') instanceof original,
         HTMLInputElement===null,typeof document.body.appendChild]"#,
    ]);
    assert_eq!(value, json!([true, true, true, true, true, "function"]));
}
#[test]
fn offscreen_canvas_owns_real_pixels() {
    let value = json(&[
        "eval",
        "--html",
        "<canvas></canvas>",
        "--script",
        r#"
        const canvas=new OffscreenCanvas(5,3);
        const ctx=canvas.getContext('2d');
        ctx.fillStyle='rgb(15,95,155)';ctx.fillRect(1,1,1,1);
        const shown=document.querySelector('canvas').transferControlToOffscreen();
        shown.getContext('2d').drawImage(canvas,0,0);
        [canvas.width,canvas.height,ctx.canvas===canvas,...shown.getContext('2d').getImageData(1,1,1,1).data]"#,
    ]);
    assert_eq!(value, json!([5, 3, true, 15, 95, 155, 255]));
}
#[test]
fn frame_documents_respect_origin_and_sandbox() {
    let data = json(&[
        "eval",
        "https://host.test/",
        "--html",
        r#"
        <iframe srcdoc="<p>local</p>"></iframe>
        <iframe sandbox srcdoc="<p>blocked</p>"></iframe>
        <iframe src="data:text/html,opaque"></iframe>"#,
        "--script",
        r#"Array.from(document.querySelectorAll("iframe"), f=>
            [f.contentDocument?.body.textContent??null, f.contentWindow?.document?.body.textContent??null])"#,
    ]);
    assert_eq!(
        data,
        json!([["local", "local"], [null, null], [null, null]])
    );
}
#[test]
fn visibility_optimisation_yields_to_the_cascade() {
    let h = "<style>.hide{display:none} section > p:first-child { display: none }</style><section><p>one</p><p>two</p><p class=hide>three</p></section>";
    assert_eq!(run(&["text", "--html", h]), b"two");
    let conflict = format!("{h}<style>.hide{{display:block}}</style>");
    assert_eq!(run(&["text", "--html", &conflict]), b"two\n\nthree");
}

#[test]
fn lazy_bindings_work_when_wrappers_precede_constructors() {
    let outcome = json(&[
        "eval",
        "--html",
        r#"<table><tr><td>tea</td></tr></table><label for="p">Text</label><input id="p">"#,
        "--script",
        r#"(()=>{
        const table=document.querySelector('table'), input=document.querySelector('input');
        const r=new ReadableStream().values();
        const source={};source.self=source;
        const copy=structuredClone(source);
        const option=new Option('label','value');
        const same=Image===Image;
        Audio=23;
        return [table.rows[0].cells[0].textContent, input.labels[0].control===input,
        new Image(24,24).width, option.value,new TouchEvent('x').touches.length,
        NodeFilter.FILTER_SKIP,typeof r.next, new CountQueuingStrategy({highWaterMark:2}).highWaterMark,
        new ByteLengthQueuingStrategy({highWaterMark:1}).size(new Uint8Array(5)),
        copy.self===copy,structuredClone([4])[0],same,Audio,
        new DOMException('hello','SyntaxError').code,DOMException.DATA_CLONE_ERR];
        })()"#,
    ]);
    assert_eq!(
        outcome,
        json!([
            "tea", true, 24, "value", 0, 3, "function", 2, 5, true, 4, true, 23, 12, 25
        ])
    );
}

#[test]
fn typed_css_values_share_the_live_style_declaration() {
    let outcome = json(&[
        "eval",
        "--html",
        "<div style='font-size:10px; width:16px'></div>",
        "--script",
        r#"(()=>{
        const e=document.querySelector('div'),map=e.attributeStyleMap;
        const before=map.get('width').value;
        map.set('width',CSS.px(40).add(CSS.px(2)));
        map.set('height','2em');
        const width=e.style.width, height=e.computedStyleMap().get('height');
        const parsed=CSSStyleValue.parse('margin-left','5px');
        const sum=CSS.in(1).add(CSS.px(4));
        let incompatible=false;
        try{CSS.px(1).to('s')}catch(err){incompatible=err instanceof TypeError;}
        map.delete('width');
        return [map===e.attributeStyleMap, before,width, height.value, parsed.value, parsed.unit, sum.to('px').value,
        sum instanceof CSSMathSum, map.has('width'), CSS.s(1).to('ms').value, incompatible,
        CSSNumericValue.parse('2.5%').unit,CSS.percent(5).toString(),CSS.turn(1).to('deg').value];
    })()"#,
    ]);
    assert_eq!(
        outcome,
        json!([
            true, 16, "42px", 20, 5, "px", 100, true, false, 1000, true, "percent", "5%", 360
        ])
    );
}

#[test]
fn geometry_and_typed_transforms_compose_in_document_order() {
    let result = json(&[
        "eval",
        "--html",
        "<main></main>",
        "--script",
        r#"(()=>{
        const transform=new CSSTransformValue([new CSSTranslate(CSS.px(12),CSS.px(20)),new CSSScale(2,3)]);
        const m=transform.toMatrix();
        const p=new DOMPoint(4,5).matrixTransform(m);
        const reverse=m.inverse().transformPoint(p);
        const r=new DOMMatrix('translate(12px,20px) scale(2,3)');
        const source=new DOMMatrixReadOnly([1,2,3,4,5,6]);
        const component=new CSSMatrixComponent(source);
        component.matrix.a=7;
        const turn=new CSSRotate(CSS.deg(90)).toMatrix().transformPoint({x:4});
        const quad=DOMQuad.fromRect({x:10,y:12,width:4,height:5});
        return [p.x,p.y,Math.round(reverse.x),Math.round(reverse.y),r.e,r.d,source.a,component.matrix.a,
                Math.round(turn.y),quad.getBounds().width,m.is2D,m.toFloat64Array().length];
    })()"#,
    ]);
    assert_eq!(result, json!([20, 35, 4, 5, 12, 3, 1, 7, 4, 4, true, 16]));
}

#[test]
fn typed_expressions_keep_units_and_reject_non_css_input() {
    let out = json(&[
        "eval",
        "--html",
        "<div></div>",
        "--script",
        r#"(()=>{
        const sum=CSSStyleValue.parse("width","calc(1% + 2em + 3px)");
        const p=CSSNumericValue.parse("calc(2 * 5px + 1in)");
        const value=CSSStyleValue.parse("color","var(--ink, var(--fallback))");
        let rejected=false;
        try{CSSNumericValue.parse("calc(console.log('x'))");}catch(e){rejected=e.name==="SyntaxError";}
        return [sum instanceof CSSMathSum,sum.values.length,sum.values[1].unit,p.to("px").value,
            value[0].variable,value[0].fallback[1].variable,rejected];
    })()"#,
    ]);
    assert_eq!(
        out,
        json!([true, 3, "em", 106, "--ink", "--fallback", true])
    );
}

#[test]
fn default_viewport_and_dom_hooks_are_available_before_inline_scripts() {
    let result = json(&[
        "eval",
        "--viewport",
        "640x420",
        "--scale",
        "2",
        "--html",
        r#"
       <div contenteditable><span id="item">tea</span></div>
       <script>
          const item=document.getElementById('item');
          const inherited=item.isContentEditable;
          item.contentEditable="false";
          const disabled=!item.isContentEditable;
          item.contentEditable="inherit";
          globalThis.result=[innerWidth,innerHeight,screen.width,devicePixelRatio,visualViewport.width,
            inherited,disabled,item.contentEditable,item.isContentEditable,item.checkVisibility(),
            matchMedia('screen').matches,CSS.px(8).value];
       </script>"#,
        "--script",
        "result",
    ]);
    assert_eq!(
        result,
        json!([
            640, 420, 640, 2, 640, true, true, "inherit", true, true, true, 8
        ])
    );
}
#[test]
fn requested_media_preferences_apply_before_script() {
    let result = json(&[
        "eval",
        "--dark",
        "--html",
        "<script>window.dark=matchMedia('(prefers-color-scheme: dark)').matches</script>",
        "--script",
        "dark",
    ]);
    assert_eq!(result, json!(true));
}

#[test]
fn repeated_lazy_access_keeps_constructor_and_namespace_identity() {
    let result = json(&[
        "eval",
        "--html",
        "<main></main>",
        "--script",
        r#"(()=>{
        const uses=Array.from({length:4},(_,i)=>[
            new Image(i+5).width, new Option("text",String(i)).value, NodeFilter.FILTER_ACCEPT,
            new OffscreenCanvas(3,4).height,CSS.px(i).value,CSS.supports("width","4px"),
            visualViewport === visualViewport,typeof TouchEvent
        ]);
        const original=Image;
        Image=class {constructor(){this.width=12}};
        const widths=Array.from({length:2},()=>new Image().width);
        Image=original;
        return [uses,widths,new Image(15).width];
    })()"#,
    ]);
    for i in 0..4 {
        assert_eq!(
            result[0][i],
            json!([i + 5, i.to_string(), 1, 4, i, true, true, "function"])
        );
    }
    assert_eq!(result[1], json!([12, 12]));
    assert_eq!(result[2], 15);
}

#[test]
fn media_queries_follow_default_and_emulated_motion_preferences() {
    let expr = r#"["(prefers-reduced-motion: no-preference)", "(prefers-reduced-motion: reduce)"].map(q=>matchMedia(q).matches)"#;
    assert_eq!(
        json(&["eval", "--html", "<p>doc</p>", "--script", expr]),
        json!([true, false])
    );
    assert_eq!(
        json(&[
            "eval",
            "--html",
            "<p>doc</p>",
            "--reduced-motion",
            "--script",
            expr
        ]),
        json!([false, true])
    );
}

#[test]
fn image_bitmap_snapshots_transfer_and_tile_pixels() {
    let result = json(&[
        "eval",
        "--html",
        "<canvas></canvas>",
        "--script",
        r##"
    (async()=>{
        const src=new OffscreenCanvas(2,1), x=src.getContext("2d");
        x.fillStyle="#ff0000";x.fillRect(0,0,1,1);
        x.fillStyle="#00ff00";x.fillRect(1,0,1,1);
        const blob = await src.convertToBlob();
        const bitmap = await createImageBitmap(blob,{resizeWidth:4,resizeQuality:"pixelated"});
        const other=src.transferToImageBitmap();
        const d=document.querySelector("canvas").getContext("2d");
        d.fillStyle=d.createPattern(other,"repeat-x");
        other.close();
        d.fillRect(0,0,7,4);
        const offscreen=new OffscreenCanvas(1,1);
        const renderer=offscreen.getContext("bitmaprenderer");
        renderer.transferFromImageBitmap(bitmap);
        let err;
        try { d.drawImage(bitmap,0,0) } catch(e) { err=e.name }
        return [err,bitmap.width,offscreen.width,offscreen.height,
          ...x.getImageData(0,0,1,1).data,...d.getImageData(2,0,2,1).data,
          ...d.getImageData(2,2,1,1).data];
    })()"##,
    ]);
    assert_eq!(
        result,
        json!([
            "InvalidStateError",
            0,
            4,
            2,
            0,
            0,
            0,
            0,
            255,
            0,
            0,
            255,
            0,
            255,
            0,
            255,
            0,
            0,
            0,
            0
        ])
    );
}

#[test]
fn drawing_handles_negative_dimensions_crops_and_live_pattern_transforms() {
    let result = json(&[
        "eval",
        "--html",
        "<canvas></canvas>",
        "--script",
        r##"
        const image=new OffscreenCanvas(2,2), context=image.getContext("2d");
        context.fillStyle="#090";context.fillRect(0,0,2,2);
        const out=document.querySelector("canvas").getContext("2d");
        out.drawImage(image,2,2,-2,-2,2,2,-2,-2);
        out.drawImage(image,-1,0,2,1,4,0,2,1);
        const pattern=out.createPattern(image,"no-repeat");
        out.fillStyle=pattern;
        pattern.setTransform({e:8,f:1});
        out.fillRect(6,0,10,5);
        [[0,0],[4,0],[5,0],[7,1],[8,1],[9,2],[10,1]].map(([x,y])=>out.getImageData(x,y,1,1).data[1]);
    "##,
    ]);
    assert_eq!(result, json!([153, 0, 153, 0, 153, 153, 0]));
}

#[test]
fn shared_worker_clients_get_distinct_ports_and_one_realm() {
    let out = json(&[
        "eval",
        "https://fixture.test/",
        "--html",
        r#"<script>
let result = [];
const url = URL.createObjectURL(new Blob([`
    let count=0;
    onconnect=e=>{
      const port=e.ports[0], serial=++count;
      port.onmessage = event=>port.postMessage([event.data, serial, name, self instanceof SharedWorkerGlobalScope]);
    };`], {type:'text/javascript'}));
for(let x of [1,2]){
 const w=new SharedWorker(url,{name:"one"});
 w.onerror=e=>result.push("error "+e.message);
 w.port.onmessage=e=>result.push(e.data);
 w.port.postMessage("ping"+x);
}
</script>"#,
        "--wait-function",
        "result.length===2",
        "--script",
        "result.sort()",
    ]);
    assert_eq!(
        out,
        json!([["ping1", 1, "one", true], ["ping2", 2, "one", true]])
    );
}

#[test]
fn dedicated_worker_creates_image_bitmap_from_its_own_pixels() {
    let out = json(&[
        "eval",
        "https://fixture.test/",
        "--html",
        r##"<script>
    const url=URL.createObjectURL(new Blob([`onmessage=async()=>{
        let canvas=new OffscreenCanvas(4,3),c=canvas.getContext("2d");
        c.fillStyle="#00ff00"; c.fillRect(0,0,4,3);
        const image=await createImageBitmap(canvas);
        c.clearRect(0,0,4,3);c.drawImage(image,0,0);
        postMessage([image.width,image.height,...c.getImageData(2,1,1,1).data]);
    }`],{type:"text/javascript"}));
    const w=new Worker(url);w.onmessage=e=>self.answer=e.data;w.postMessage(1);
    </script>"##,
        "--wait-function",
        "!!self.answer",
        "--script",
        "self.answer",
    ]);
    assert_eq!(out, json!([4, 3, 0, 255, 0, 255]));
}

#[test]
fn decoded_image_is_available_to_the_canvas() {
    let out = json(&[
        "eval",
        "--html",
        "<canvas></canvas>",
        "--script",
        r##"
    (async()=>{
        let c=document.querySelector('canvas');c.width=4;c.height=3;
        let x=c.getContext('2d');x.fillStyle="#0f0";x.fillRect(0,0,4,3);
        let img=new Image();img.src=c.toDataURL();await img.decode();
        x.clearRect(0,0,4,3);x.drawImage(img,0,0);
        return [img.naturalHeight,img.complete,...x.getImageData(2,1,1,1).data]
    })()"##,
    ]);
    assert_eq!(out, json!([3, true, 0, 255, 0, 255]));
}

#[test]
fn canvas_shadows_survive_save_restore_and_paths_keep_device_position() {
    let out = json(&[
        "eval",
        "--html",
        "<canvas width='40' height='10'></canvas>",
        "--script",
        r##"
      let c=document.querySelector('canvas').getContext('2d');
      c.shadowColor='#0000ff'; c.shadowOffsetX=10;
      c.save(); c.shadowColor='#ff0000'; c.shadowOffsetX=0; c.restore();
      c.fillStyle='#00ff00'; c.beginPath(); c.rect(0,0,8,8);
      c.translate(20,0); c.fill();
      [...c.getImageData(3,3,1,1).data,...c.getImageData(13,3,1,1).data,
       ...c.getImageData(23,3,1,1).data]"##,
    ]);
    assert_eq!(out, json!([0, 255, 0, 255, 0, 0, 255, 255, 0, 0, 0, 0]));
}

#[test]
fn typed_image_data_retains_the_original_view_and_clamps_channels() {
    let out = json(&[
        "eval",
        "--html",
        "<canvas></canvas>",
        "--script",
        r#"
      let c=document.querySelector('canvas').getContext('2d');
      let bytes=new Uint8ClampedArray([0,50,80,255]);
      let img=new ImageData(bytes,1,1);bytes[0]=500;
      c.putImageData(img,0,0);
      const image=c.getImageData(0,0,1,1);
      [img.data===bytes,image.data instanceof Uint8ClampedArray,...image.data]"#,
    ]);
    assert_eq!(out, json!([true, true, 255, 50, 80, 255]));
}

#[test]
fn css_matrix_changes_visual_geometry_and_hit_testing_but_not_layout_size() {
    let out = json(&[
        "eval",
        "--html",
        r#"<style>body{margin:0}#item{width:50px;height:30px;transform-origin:0 0;transform:translate(10px,10px) scale(2)}</style><div id="item"></div>"#,
        "--script",
        r#"
        const item=document.querySelector('#item'), r=item.getBoundingClientRect();
        [r.x,r.y,r.width,r.height,item.offsetWidth,getComputedStyle(item).width,
         document.elementFromPoint(95,20)?.id]"#,
    ]);
    assert_eq!(out, json!([10, 10, 100, 60, 50, "50px", "item"]));
}

#[test]
fn xml_document_preserves_case_namespaces_and_cdata() {
    let url = r#"data:application/xhtml+xml,<html xmlns='http://www.w3.org/1999/xhtml'><body><Entry xmlns='urn:example' id='e'/><script><![CDATA[window.number=1<2?42:0;]]></script></body></html>"#;
    let out = json(&[
        "eval",
        url,
        "--script",
        "[document.contentType,document.getElementById('e').localName,document.getElementById('e').namespaceURI,window.number]",
    ]);
    assert_eq!(
        out,
        json!(["application/xhtml+xml", "Entry", "urn:example", 42])
    );
}

#[test]
fn streaming_codecs_preserve_split_unicode_and_destination_tail() {
    let out = json(&[
        "eval",
        "--html",
        "<p>doc</p>",
        "--script",
        r#"(async()=>{
       let target=new Uint8Array([0,0,0,7,9]);
       const summary=new TextEncoder().encodeInto('★🍵',target);
       const stream=new TextDecoderStream("utf-8",{fatal:true});
       const reader=stream.readable.getReader(), writer=stream.writable.getWriter();
       const value=reader.read();
       await writer.write(new Uint8Array([0xf0,0x9f]));
       await writer.write(new Uint8Array([0x8d,0xb5]));
       const decoded=await value;
       await writer.close();
       return [summary.read, summary.written, ...target, decoded.value];
    })()"#,
    ]);
    assert_eq!(out, json!([1, 3, 226, 152, 133, 7, 9, "🍵"]));
}

#[test]
fn first_letter_styles_unicode_punctuation_without_mutating_dom() {
    let initial = "“A\u{0301}”";
    let doc = format!(
        "<style>div::first-letter{{color:green;font-size:36px;line-height:2}}</style><div>{initial}fter</div>"
    );
    let reference = format!(
        "<style>span{{color:green;font-size:36px;line-height:2}}</style><div><span>{initial}</span>fter</div>"
    );
    let shot = |html: &str| run(&["screenshot", "--html", html, "--viewport", "320x140"]);
    let styled = shot(&doc);
    assert!(
        styled == shot(&reference),
        "Initial grapheme and quotes were styled incorrectly"
    );
    assert!(
        styled != shot(&format!("<div>{initial}fter</div>")),
        "Missing first-letter styling"
    );
    let result = json(&[
        "eval",
        "--html",
        &doc,
        "--script",
        r#"(()=>{
        const d=document.querySelector('div');
        return [d.textContent,d.childNodes.length,getComputedStyle(d,'::first-letter').color]
    })()"#,
    ]);
    assert_eq!(
        result,
        json!([format!("{initial}fter"), 1, "rgb(0, 128, 0)"])
    );
}

#[test]
fn elliptical_round_rect_clamps_overlapping_radii_and_checks_bad_lists() {
    let out = json(&[
        "eval",
        "--html",
        "<canvas width=100 height=50></canvas>",
        "--script",
        r##"
        const x=document.querySelector("canvas").getContext("2d");
        x.roundRect(0,0,100,50,new DOMPoint(40,20));x.fillStyle="#0f0";x.fill();
        let errors=[];
        for(const v of [[],[1,2,3,4,5],[-1],{x:3,y:-2}]){
            try{x.roundRect(0,0,5,5,v)}catch(e){errors.push(e.name)}
        }
        [[20,1],[41,1],[1,10],[1,21],[79,48],[98,28]].map(([a,b])=>x.getImageData(a,b,1,1).data[1]).concat(errors)
    "##,
    ]);
    assert_eq!(
        out,
        json!([
            0,
            255,
            0,
            255,
            0,
            255,
            "RangeError",
            "RangeError",
            "RangeError",
            "RangeError"
        ])
    );
}

#[test]
fn canvas_reports_transforms_and_uses_live_gradient_and_current_color() {
    let result = json(&[
        "eval",
        "--html",
        "<canvas style='color:rgb(0, 255, 0)'></canvas>",
        "--script",
        r##"
      const ctx=document.querySelector('canvas').getContext('2d',{alpha:false});
      ctx.setTransform(2,3,4,5,6,7);
      const m=ctx.getTransform();
      ctx.resetTransform();
      ctx.fillStyle='currentColor';ctx.fillRect(0,0,2,2);
      const g=ctx.createLinearGradient(2,0,4,0); ctx.fillStyle=g;
      g.addColorStop(0,'#123456');g.addColorStop(1,'#123456');ctx.fillRect(2,0,2,2);
      [m.a,m.b,m.c,m.d,m.e,m.f,ctx.getContextAttributes().alpha,
        ...ctx.getImageData(0,0,1,1).data,...ctx.getImageData(3,0,1,1).data]
    "##,
    ]);
    assert_eq!(
        result,
        json!([2, 3, 4, 5, 6, 7, false, 0, 255, 0, 255, 18, 52, 86, 255])
    );
}

#[test]
fn canvas_text_spacing_bounds_and_baseline_follow_the_drawing_state() {
    let out = json(&[
        "eval",
        "--html",
        "<canvas style='direction:rtl'></canvas>",
        "--script",
        r##"
        const c=document.querySelector('canvas').getContext('2d');
        c.font='20px sans-serif';
        const measure=()=>c.measureText("Ab c");
        const rtl=measure();
        c.save();
        c.direction="ltr"; const ltr=measure();
        c.letterSpacing='0.25EM'; c.wordSpacing='3px'; c.letterSpacing='oops';
        const spaced=measure();
        c.textBaseline='top'; const top=measure();
        c.restore();const restored=measure();
        [Math.round(rtl.actualBoundingBoxLeft-ltr.actualBoundingBoxLeft)==Math.round(ltr.width),
         Math.round(spaced.width-ltr.width),top.alphabeticBaseline<0,top.emHeightAscent,
         c.direction,c.letterSpacing,c.wordSpacing,restored.width==rtl.width,
         c.measureText('A ').width>c.measureText('A').width]
    "##,
    ]);
    assert_eq!(
        out,
        json!([true, 23, true, 0, "inherit", "0px", "0px", true, true])
    );
}

#[test]
fn move_before_keeps_focus_and_runs_connected_move_reactions() {
    let out = json(&[
        "eval",
        "--html",
        "<main><div id=a></div><div id=b><i></i></div></main>",
        "--script",
        r#"
        const log=[];
        class Example extends HTMLElement {
          connectedCallback(){log.push('connected')}
          connectedMoveCallback(){log.push('moved')}
          disconnectedCallback(){log.push('disconnected')}
        }
        customElements.define('x-example',Example);
        const old=document.querySelector('#a'), dest=document.querySelector('#b');
        const moved=old.appendChild(new Example()), input=moved.appendChild(document.createElement('input'));
        input.value='before'; input.focus();
        const observer=new MutationObserver(()=>{});
        observer.observe(document.body,{childList:true,subtree:true});
        dest.moveBefore(moved,dest.firstChild);
        const events=observer.takeRecords();
        for (const [node,ref] of [[dest,null],[document.createElement('span'),null],[input,old]]) {
          try{dest.moveBefore(node,ref);}catch(e){log.push(e.name)}
        }
        [dest.firstChild===moved,document.activeElement===input,input.value,
         events.length,events[0].removedNodes[0]===moved,events[1].addedNodes[0]===moved,log]
    "#,
    ]);
    assert_eq!(
        out,
        json!([
            true,
            true,
            "before",
            2,
            true,
            true,
            [
                "connected",
                "moved",
                "HierarchyRequestError",
                "HierarchyRequestError",
                "NotFoundError"
            ]
        ])
    );
}

#[test]
fn explicit_grids_limit_repeated_tracks_without_losing_first_items() {
    let out = json(&[
        "eval",
        "--html",
        "<style>div{--rows:2147483647;display:grid;grid-template-rows:repeat(var(--rows),8px) repeat(90000,10px 20px)}</style><div><i></i><i></i></div>",
        "--script",
        r#"
        const [a,b]=document.querySelectorAll('i');
        [b.offsetTop-a.offsetTop,a.offsetHeight]
    "#,
    ]);
    assert_eq!(out, json!([8, 8]));
}

#[test]
fn table_layout_uses_shared_columns_row_groups_and_spanning_cells() {
    let doc = r#"<style>table{border-spacing:3px 2px}td{padding:0;height:12px} #a{width:20px}#b{width:45px}#f{width:15px}</style>
        <table><tbody><tr><td id=a rowspan=2></td><td id=b></td></tr>
        <tr><td id=c></td></tr><tr><td id=d colspan=2></td></tr></tbody>
        <tfoot><tr><td id=f></td><td id=g></td></tr></tfoot></table>"#;
    let out = json(&[
        "eval",
        "--html",
        doc,
        "--script",
        r#"
        const rect=id=>document.getElementById(id).getBoundingClientRect();
        const [a,b,c,d,f,g]=[...'abcdfg'].map(rect);
        const table=document.querySelector('table').getBoundingClientRect();
        [a.x-table.x,a.y-table.y,b.x-a.x,c.x-b.x,a.height,c.y-b.y,
         d.width,d.y-a.y,f.width,g.width,f.y-d.y,table.width,table.height]
    "#,
    ]);
    assert_eq!(
        out,
        json!([3, 2, 23, 0, 26, 14, 68, 28, 20, 45, 14, 74, 58])
    );
}

#[test]
fn table_fixed_layout_and_dynamic_spans_reflow() {
    let out = json(&[
        "eval",
        "--html",
        r#"<style>table{border-spacing:0;table-layout:fixed;width:240px}td{height:10px;padding:0}</style>
        <table><tr><td style="width:60px"></td><td></td><td></td></tr><tr><td colspan=2></td><td></td></tr></table>"#,
        "--script",
        r#"
        const cells=document.querySelectorAll('td'),sizes=()=>Array.from(cells,c=>c.offsetWidth);
        const a=sizes(); cells[3].setAttribute('colspan','1');[a,sizes()]
    "#,
    ]);
    assert_eq!(out, json!([[60, 90, 90, 150, 90], [60, 90, 90, 60, 90]]));
}

#[test]
fn svg_path_and_conic_canvas_use_the_transformed_drawing_space() {
    let out = json(&[
        "eval",
        "--html",
        "<canvas width=40 height=40></canvas>",
        "--script",
        r##"
        const x=document.querySelector("canvas").getContext("2d");
        const p=new Path2D("M 0 0 h 20 v20 H0 z M15 10a5 5 0 1 0-10 0a5 5 0 1 0 10 0z");
        x.scale(2,2);
        const g=x.createConicGradient(0,10,10);
        g.addColorStop(0,"red");g.addColorStop(.5,"red");g.addColorStop(.5,"blue");g.addColorStop(1,"blue");
        x.fillStyle=g;x.fill(p,"evenodd");
        [[20,20],[20,38],[24,2]].map(([a,b])=>Array.from(x.getImageData(a,b,1,1).data))
    "##,
    ]);
    assert_eq!(
        out,
        json!([[0, 0, 0, 0], [255, 0, 0, 255], [0, 0, 255, 255]])
    );
}

#[test]
fn size_container_queries_follow_measured_parent_and_changes() {
    let out = json(&[
        "eval",
        "--html",
        r#"<style>
        main{width:400px;container: frame / inline-size}
        section{width:50%;height:40px;container-type:size}
        p{color:red;width:50cqw}
        @container frame (min-width:300px){section{width:75%}}
        @container (width > 150px) and (height >= 40px){p{color:green}}
        </style><main><section><p>card</p></section></main>"#,
        "--script",
        r#"
        const m=document.querySelector('main'),p=document.querySelector('p');
        const measure=()=>[getComputedStyle(p).color,p.offsetWidth];
        const initial=measure();m.style.width="200px";const narrow=measure();m.style.width="360px";
        [CSS.supports("container-type:size"),initial,narrow,measure()]
    "#,
    ]);
    assert_eq!(
        out,
        json!([
            true,
            ["rgb(0, 128, 0)", 150],
            ["rgb(255, 0, 0)", 50],
            ["rgb(0, 128, 0)", 135]
        ])
    );
}

#[test]
fn canvas_color_parser_enforces_css_grammar_and_converts_modern_colors() {
    let r = json(&[
        "eval",
        "--html",
        "<canvas></canvas>",
        "--script",
        r##"
        const ctx=document.querySelector("canvas").getContext("2d");
        ctx.fillStyle="lime";
        for (const color of ["hsl(0,100%,50% / 1)","rgb(255 0 0, 1)","ff0000","red extra"])ctx.fillStyle=color;
        ctx.fillRect(0,0,1,1);
        ctx.fillStyle="color(srgb 0 0 1)";ctx.fillRect(1,0,1,1);
        Array.from(ctx.getImageData(0,0,2,1).data)
    "##,
    ]);
    assert_eq!(r, json!([0, 255, 0, 255, 0, 0, 255, 255]));
}

#[test]
fn html_hints_are_below_author_css_and_react_to_table_changes() {
    let r = json(&[
        "eval",
        "--html",
        r##"<style>td{background-color:green} #override{width:63px}</style>
        <table cellpadding="5" cellspacing="4" bgcolor="001122"><tr><td bgcolor="red">A</td><td>B</td></tr></table>
        <canvas id=override width=200 height=30></canvas><font color="#abcdef" size="+1">test</font>
        <div align="right; color:red">value</div>"##,
        "--script",
        r##"
        const table=document.querySelector('table'),cell=document.querySelector('td');
        const read=()=>getComputedStyle(cell).paddingLeft;
        const old=read();table.setAttribute("cellpadding","7");
        [old,read(),getComputedStyle(table).backgroundColor,getComputedStyle(cell).backgroundColor,
         document.querySelector('canvas').offsetWidth,getComputedStyle(document.querySelector('font')).color,
         getComputedStyle(document.querySelector('div')).color]
    "##,
    ]);
    assert_eq!(
        r,
        json!([
            "5px",
            "7px",
            "rgb(0, 17, 34)",
            "rgb(0, 128, 0)",
            63,
            "rgb(171, 205, 239)",
            "rgb(0, 0, 0)"
        ])
    );
}

#[test]
fn frames_expose_initial_documents_and_parse_writes_and_local_blob_urls() {
    let r = json(&[
        "eval",
        "https://host.test/",
        "--html",
        r#"<body><script>
        const f=document.body.appendChild(document.createElement('iframe'));
        const child=f.contentDocument;
        const initial=[!!child.body,child===f.contentWindow.document,child.defaultView===f.contentWindow];
        child.open();child.write("<!doctype html><p>ab");child.writeln("c &amp; d</p>");child.close();
        const url=URL.createObjectURL(new Blob(['<title>Object</title><p>local</p>'],{type:'text/html'}));
        const local=document.createElement('iframe');
        local.src=url;document.body.appendChild(local);
    </script>"#,
        "--script",
        r#"[
        ...initial,child===f.contentDocument,child.querySelector('p').textContent,
        local.contentDocument.title,local.contentWindow.document.body.textContent
    ]"#,
    ]);
    assert_eq!(
        r,
        json!([true, true, true, true, "abc & d", "Object", "local"])
    );
}

#[test]
fn empty_canvas_measurements_do_not_include_the_synthetic_baseline_glyph() {
    let r = json(&[
        "eval",
        "--html",
        "<canvas></canvas>",
        "--script",
        r#"
        const ctx=document.querySelector("canvas").getContext("2d");
        ["","\0"," ","aa","a\0a"].map(t=>ctx.measureText(t).width)
    "#,
    ]);
    assert_eq!(r[0], 0);
    assert_eq!(r[1], 0);
    assert!(r[2].as_f64().unwrap() > 0.);
    assert_eq!(r[3], r[4]);
}

#[test]
fn frame_snapshot_preserves_template_and_raw_text() {
    let r = json(&[
        "eval",
        "https://host.test/",
        "--html",
        r#"
    <iframe srcdoc="&lt;!DOCTYPE html&gt;&lt;body&gt;&lt;template&gt;&lt;i&gt;example&lt;/i&gt;&lt;/template&gt;&lt;plaintext&gt;&lt;b&gt;raw"></iframe>
    "#,
        "--script",
        r#"
    const d=document.querySelector("iframe").contentDocument;
    [d.doctype?.name, d.querySelector("template").content.firstChild.textContent,
     d.querySelector("plaintext").textContent, d.querySelector("b")===null]
    "#,
    ]);
    assert_eq!(r, json!(["html", "example", "<b>raw", true]));
}

#[test]
fn individual_transforms_apply_before_list_in_paint_and_geometry() {
    let r = json(&[
        "eval",
        "--html",
        r#"<style>div{position:absolute;top:15px;left:20px;width:30px;height:10px;transform-origin:0 0;transform:translateX(3px);scale:2;rotate:90deg;translate:100% 5px}</style><div id=box></div>"#,
        "--script",
        r#"
        const b=document.querySelector('div'),r=b.getBoundingClientRect();
        [r.x,r.y,r.width,r.height].map(Math.round).concat([document.elementFromPoint(42,32)===b,b.offsetWidth])
    "#,
    ]);
    assert_eq!(r, json!([30, 26, 20, 60, true, 30]));
}

#[test]
fn live_form_validity_and_submission_share_constraints() {
    let value = json(&[
        "eval",
        "--html",
        r#"<form><fieldset disabled><legend><input required></legend><input required></fieldset>
    <input type=email multiple required><input pattern="[a-z]{3}"></form>"#,
        "--script",
        r#"
        const form=document.querySelector('form'),[legend,disabled,email,code]=document.querySelectorAll('input');
        const live=email.validity;
        let count=0;email.addEventListener("invalid",()=>count++);
        const a=[legend.willValidate,disabled.willValidate,live instanceof ValidityState,live.valueMissing,email.checkValidity()];
        legend.value='ok';email.value='a@b, invalid';code.value='12';
        a.push(live.typeMismatch,code.validity.patternMismatch,form.checkValidity(),count);
        code.value="abc";email.value='a@b, c@d';
        a.push(live===email.validity,form.checkValidity());
        email.setCustomValidity('use your work address');
        a.push(live.customError,email.validationMessage,form.reportValidity());
        form.reset();a.push(live.customError);a
    "#,
    ]);
    assert_eq!(
        value,
        json!([
            true,
            false,
            true,
            true,
            false,
            true,
            true,
            false,
            2,
            true,
            true,
            true,
            "use your work address",
            false,
            true
        ])
    );
}

#[test]
fn temporal_and_numeric_controls_sanitize_and_step() {
    let r = json(&[
        "eval",
        "--html",
        r#"<input type=number min=0.1 max=1 step=0.1><input type=date><input type=week><input type=time>"#,
        "--script",
        r#"
        const [n,d,w,t]=document.querySelectorAll('input');
        n.valueAsNumber=0.15;const bad=n.validity.stepMismatch;n.stepUp();const good=n.valueAsNumber;
        n.value="1.2";d.value="2023-02-29";const invalid=d.value;
        d.value="2024-02-29";d.stepUp();
        w.value="1970-W01";t.value='09:00';t.stepDown(2);
        [bad,good,n.validity.rangeOverflow,invalid,d.value,d.valueAsDate.toISOString(),
         w.valueAsNumber,t.value,t.valueAsNumber]
    "#,
    ]);
    assert_eq!(
        r,
        json!([
            true,
            0.2,
            true,
            "",
            "2024-03-01",
            "2024-03-01T00:00:00.000Z",
            -259200000,
            "08:58",
            32280000
        ])
    );
}

#[test]
fn disabled_controls_decimal_steps_and_custom_newlines() {
    let r = json(&[
        "eval",
        "--html",
        r#"<input type=number min=0 step=3e-15 value=17><input type=text disabled required><input pattern="[(]" value=x>"#,
        "--script",
        r#"
        const [n,d,p]=document.querySelectorAll('input');
        const status=[n.validity.stepMismatch,d.validity.valueMissing,d.willValidate,p.validity.patternMismatch];
        n.value="18";p.setCustomValidity("first\r\nsecond\rlast");status.concat([n.validity.stepMismatch,p.validationMessage])
    "#,
    ]);
    assert_eq!(
        r,
        json!([true, false, false, false, false, "first\nsecond\nlast"])
    );
}

#[test]
fn generated_counters_and_quotes_follow_scope_and_do_not_mutate_nodes() {
    let generated = r#"<style>body{counter-reset:s 2;quotes:'[' ']' '(' ')'}
        p{counter-increment:s}p::before{content:counter(s,upper-roman) ' '}
        span{counter-reset:s 8}span::before{content:counters(s,'.') ' '}
        q:before{content:open-quote}q:after{content:close-quote}</style><p>x<span>y</span></p><p><q>a<q>b</q></q></p>"#;
    let reference = "<p>III x<span>3.8 y</span></p><p>IV [a(b)]</p>";
    let shot = |doc: &str| run(&["screenshot", "--html", doc, "--viewport", "240x150"]);
    assert!(
        shot(generated) == shot(reference),
        "Generated text did not match its literal reference"
    );
    let r = json(&[
        "eval",
        "--html",
        generated,
        "--script",
        "document.querySelector('p').textContent",
    ]);
    assert_eq!(r, "xy");
}

#[test]
fn list_markers_use_reversed_start_and_value() {
    let shot = |doc: &str| run(&["screenshot", "--html", doc, "--viewport", "290x160"]);
    let a = shot(
        "<ol reversed start=4 style='list-style-position:inside'><li>A<li value=8>B<li>C</ol>",
    );
    let b = shot("<ol style='list-style:none'><li>4.&nbsp;A<li>8.&nbsp;B<li>7.&nbsp;C</ol>");
    assert!(a == b, "Ordered markers differ from the explicit list");
    assert!(
        shot("<ul><li>Item</li></ul>") != shot("<ul style='list-style:none'><li>Item</li></ul>")
    );
}

#[test]
fn focus_and_control_pseudo_classes_follow_live_state() {
    let out = json(&[
        "eval",
        "--html",
        r#"<style>input:focus{color:green}</style><div><input placeholder=Name></div><form><input type=checkbox checked></form>"#,
        "--script",
        r#"
        const [a,b]=document.querySelectorAll('input'),d=document.querySelector('div'),form=document.querySelector('form');
        const result=[a.matches(':placeholder-shown'),a.matches(':read-write'),b.matches(':checked')];
        a.focus();a.value='Ada';b.checked=false;
        result.push(document.querySelector(':focus')===a,d.matches(':focus-within'),a.matches(':placeholder-shown'),
                    b.matches(':checked'),b.hasAttribute('checked'),getComputedStyle(a).color);
        form.moveBefore(a,null);
        result.push(d.matches(':focus-within'),form.matches(':focus-within'),a.matches(':focus'));
        a.blur();form.reset();
        result.push(a.matches(':focus'),b.matches(':checked'));result
    "#,
    ]);
    assert_eq!(
        out,
        json!([
            true,
            true,
            true,
            true,
            true,
            false,
            false,
            true,
            "rgb(0, 128, 0)",
            false,
            true,
            true,
            false,
            true
        ])
    );
}

#[test]
fn byob_reading_transfers_ownership_and_respects_body_locks() {
    let out = json(&[
        "eval",
        "--html",
        "<p>body</p>",
        "--script",
        r#"(async()=>{
        const response = new Response("abc");
        const stream = response.body;
        const reader = stream.getReader({mode:'byob'});
        const result = [stream===response.body,stream instanceof ReadableStream,stream.locked,response.bodyUsed];
        const rejected = p => p.then(()=>false,e=>e instanceof TypeError);
        // Promise conversion while another call is on the evaluation stack.
        result.push(await rejected(response.text()));
        const target = new Uint8Array(5);
        const first = await reader.read(target);
        result.push(target.buffer.detached,...first.value,first.done,response.bodyUsed);
        result.push((await reader.read(new Uint8Array(1))).done);
        reader.releaseLock();
        result.push(stream.locked,await rejected(response.bytes()));
        const empty=new Response(null);
        result.push(empty.body,await empty.text(),empty.bodyUsed);
        return result;
    })()"#,
    ]);
    assert_eq!(
        out,
        json!([
            true, true, true, false, true, true, 97, 98, 99, false, true, true, false, true, null,
            "", false
        ])
    );
}

#[test]
fn stream_tee_and_request_body_ownership() {
    let out = json(&[
        "eval",
        "https://example.test/",
        "--html",
        "<body>",
        "--script",
        r#"(async()=>{
        const source=new ReadableStream({
          start(c){ c.enqueue(new Uint8Array([65,66])); c.close() }
        });
        const response=new Response(source);
        const same=response.body===source;
        const copy=response.clone();
        const pair=await Promise.all([response.text(),copy.text()]);
        const r=new Request('/data',{method:'POST',body:'original'});
        const oldBody=r.body;
        let error;
        try{new Request(r,{method:'GET'})}catch(e){error=e.name}
        const replacement=new Request(r,{body:'new'});
        const unused=!r.bodyUsed && !oldBody.locked;
        const moved=new Request(r);
        return [same,source.locked,...pair,error,unused,r.bodyUsed,oldBody===r.body,
                moved.body!==oldBody,await replacement.text(),await moved.text()];
    })()"#,
    ]);
    assert_eq!(
        out,
        json!([
            true,
            true,
            "AB",
            "AB",
            "TypeError",
            true,
            true,
            true,
            true,
            "new",
            "original"
        ])
    );
}

#[test]
fn transfers_are_atomic_and_preserve_aliases() {
    let out = json(&[
        "eval",
        "--html",
        "<p>transfer</p>",
        "--script",
        r#"(async()=>{
        const buf=new Uint8Array([1,2,3,4]).buffer;
        const view=new Uint8Array(buf,1,2);
        const errors=[];
        for(const list of [[buf,buf],[buf,{}]]){
          try{structuredClone(buf,{transfer:list})}catch(e){errors.push(e.name,buf.byteLength)}
        }
        try{structuredClone({bad:()=>0},{transfer:[buf]})}catch(e){errors.push(e.name,buf.byteLength)}
        const a={buf,view};a.self=a;
        const result=structuredClone(a,{transfer:[buf]});
        const ts=new TransformStream({transform(n,c){c.enqueue(n+2)}});
        const transfer=structuredClone(ts,{transfer:[ts]});
        const writer=transfer.writable.getWriter();
        const read=transfer.readable.getReader().read();
        await writer.write(15);
        await writer.close();
        return [...errors,buf.detached,result.self===result,result.buf===result.view.buffer,
          ...result.view,ts.readable.locked,ts.writable.locked,(await read).value];
    })()"#,
    ]);
    assert_eq!(
        out,
        json!([
            "DataCloneError",
            4,
            "DataCloneError",
            4,
            "DataCloneError",
            4,
            true,
            true,
            true,
            2,
            3,
            true,
            true,
            17
        ])
    );
}

#[test]
fn header_iteration_tracks_mutations_and_separate_cookies() {
    let out = json(&[
        "eval",
        "https://example.test",
        "--html",
        "<body>",
        "--script",
        r#"(() => {
      const h=new Headers([['set-cookie','first=1'],['X-t','1'],['set-cookie','second=2'],['x-t','2']]);
      const it=h.entries(), first=it.next();
      h.append('test','foo');
      let invalid=0;
      for (const fn of [()=>h.append('field','\u0100'),()=>new Request('/',{cache:'only-if-cached'}),()=>new Response(null,{statusText:'\u0100'})]) {
        try {fn()} catch(e){if(e instanceof TypeError) invalid++}
      }
      return [first.value,...it,h.get('set-cookie'),invalid];
    })()"#,
    ]);
    assert_eq!(
        out,
        json!([
            ["set-cookie", "first=1"],
            ["set-cookie", "second=2"],
            ["test", "foo"],
            ["x-t", "1, 2"],
            "first=1, second=2",
            3
        ])
    );
}

#[test]
fn dynamic_table_parts_get_shared_anonymous_rows_and_columns() {
    let out = json(&[
        "eval",
        "--html",
        r#"<style>.row{display:table-row}i{display:table-cell;height:20px}</style>
      <div><span class=row><i style="width:20px"></i><i style="width:15px"></i></span>
      <span class=row><i style="width:60px"></i><i style="width:25px"></i></span></div>"#,
        "--script",
        r#"
      const nodes=[...document.querySelectorAll('i')];
      const rect=i=>nodes[i].getBoundingClientRect();
      const sizes=()=>[rect(1).left-rect(0).left,rect(3).left-rect(2).left,rect(2).top-rect(0).top];
      const before=sizes();nodes[2].style.width="35px";[...before,...sizes()]
    "#,
    ]);
    assert_eq!(out, json!([60, 60, 20, 35, 35, 20]));
}

#[test]
fn vertical_block_progression_converts_back_to_physical_coordinates() {
    let out = json(&[
        "eval",
        "--html",
        "<body>",
        "--script",
        r#"
      const box=document.createElement('div');
      box.style.cssText='writing-mode:vertical-lr;width:100px;height:80px';
      box.innerHTML='<div style="width:30px;height:20px"></div><div style="width:12px;height:15px"></div>';
      document.body.append(box);
      const offsets=()=>{const r=box.getBoundingClientRect();
        return [getComputedStyle(box).writingMode,...[...box.children].flatMap(e=>{
          const c=e.getBoundingClientRect();return [c.x-r.x,c.y-r.y,c.width,c.height]
        })]};
      const lr=offsets();box.style.writingMode='vertical-rl';
      const rl=offsets();box.style.writingMode='horizontal-tb';
      [lr,rl,offsets()]
    "#,
    ]);
    assert_eq!(
        out,
        json!([
            ["vertical-lr", 0, 0, 30, 20, 30, 0, 12, 15],
            ["vertical-rl", 70, 0, 30, 20, 58, 0, 12, 15],
            ["horizontal-tb", 0, 0, 30, 20, 0, 20, 12, 15]
        ])
    );
}

#[test]
fn xhr_parses_inert_documents_and_reports_request_progress() {
    let out = json(&[
        "eval",
        "https://host.test/",
        "--html",
        "<body>",
        "--script",
        r#"(async()=>{
      function load(url,kind){
        return new Promise((resolve,reject)=>{
          const xhr = new XMLHttpRequest();
          xhr.open("GET",url); xhr.responseType=kind;
          const events=[];
          xhr.onloadstart=e=>events.push([e.loaded,e.total,e.lengthComputable]);
          xhr.onerror=()=>reject(new Error("failed to load"));
          xhr.onload=()=>{
             const doc=xhr.responseXML;
             resolve([events,doc?.documentElement?.localName,doc?.contentType,
               doc===xhr.responseXML,kind==="document" ? xhr.response===doc : typeof xhr.response==="string",
               doc?.defaultView===null]);
          };
          xhr.send();
        });
      }
      return [await load("data:application/xml,%3Cx%3Ehi%3C/x%3E",""),
              await load("data:text/html,%3Cbody%3Einert","document")];
    })()"#,
    ]);
    assert_eq!(
        out,
        json!([
            [[[0, 0, false]], "x", "application/xml", true, true, true],
            [[[0, 0, false]], "html", "text/html", true, true, true]
        ])
    );
}

#[test]
fn cloned_body_stream_preserves_nonbyte_chunk_types() {
    let out = json(&[
        "eval",
        "--html",
        "<p>stream</p>",
        "--script",
        r#"(async()=>{
      const value=new Int16Array([13,14,15]);
      const r=new Response(new ReadableStream({start(c){c.enqueue(value);c.close()}}));
      const copy=r.clone();
      const first=(await r.body.getReader().read()).value;
      const other=(await copy.body.getReader().read()).value;
      return [first===value,other!==first,other instanceof Int16Array,...other]
    })()"#,
    ]);
    assert_eq!(out, json!([true, true, true, 13, 14, 15]));
}

#[test]
fn child_selections_do_not_disturb_the_parent_and_utf16_edits() {
    let out = json(&[
        "eval",
        "https://host.test/",
        "--html",
        "<body>",
        "--script",
        r#"
    const root=document.body.appendChild(document.createElement('div'));
    root.setAttribute('contenteditable','true');
    root.textContent='A\u{1f600}B';
    const s=getSelection();s.collapse(root.firstChild,1);s.modify('extend','forward','character');
    const values=[s.toString(),s.focusOffset,document.execCommand('insertText',false,'Z'),root.textContent];
    const frame=document.body.appendChild(document.createElement('iframe'));
    const fs=frame.contentWindow.getSelection(), fd=frame.contentDocument;
    fd.body.textContent='iframe';fs.selectAllChildren(fd.body);
    [...values,fs.toString(),fs!==s,fs===fd.getSelection(),s.toString()]
    "#,
    ]);
    assert_eq!(out, json!(["😀", 3, true, "AZB", "iframe", true, true, ""]));
}

#[test]
fn legacy_ui_initialization_and_dispatch_guard() {
    let out = json(&[
        "eval",
        "--html",
        "<body>",
        "--script",
        r#"
      const mouse=document.createEvent('MouseEvents');
      mouse.initMouseEvent('probe',true,true,window,3,10,20,5,6,false,true,false,false,0,null);
      document.addEventListener('probe', e => e.initUIEvent('different',false,false,null,0));
      document.body.dispatchEvent(mouse);
      const ui=document.createEvent('UIEvents'); ui.initUIEvent('test',false,true,window,5);
      [mouse.clientX,mouse.detail,mouse.view===window,mouse.altKey,mouse.type,ui.type,ui.detail,ui.cancelable]
    "#,
    ]);
    assert_eq!(out, json!([5, 3, true, true, "probe", "test", 5, true]));
}

#[test]
fn inline_spacing_and_vertical_measurements_follow_glyphs() {
    let out = json(&[
        "eval",
        "--html",
        r#"<style>#a{margin-left:96px}#b{position:relative;left:12px}
        #v{writing-mode:vertical-rl;width:50px;height:120px}</style>
        <div id=p><span id=a>Hello</span><span id=b>Hi</span></div>
        <div id=v><span id=c>word</span></div>"#,
        "--script",
        r#"
      const r=k=>document.getElementById(k).getBoundingClientRect();
      [Math.round(r("a").x-r("p").x),Math.round(r("b").x-r("a").right),
       r("c").height>r("c").width,r("c").x>r("v").x]
    "#,
    ]);
    assert_eq!(out, json!([96, 12, true, true]));
}

#[test]
fn xml_serializer_preserves_bindings_on_prefixed_subtrees() {
    let out = json(&[
        "eval",
        "--html",
        "<body>",
        "--script",
        r#"
       const ns='http://www.w3.org/2000/svg';
       const parsed=new DOMParser().parseFromString(
         '<doc xmlns:s="'+ns+'"><s:svg><s:path id="p"/></s:svg></doc>','application/xml');
       const fragment=parsed.documentElement.firstChild;
       const text=new XMLSerializer().serializeToString(fragment);
       const roundtrip=new DOMParser().parseFromString(text,'image/svg+xml').documentElement;
       [text.includes('xmlns:s='),roundtrip.namespaceURI===ns,roundtrip.firstChild.localName,roundtrip.firstChild.namespaceURI===ns]
    "#,
    ]);
    assert_eq!(out, json!([true, true, "path", true]));
}

#[test]
fn canvas_layers_isolate_blending_and_guard_state() {
    let out = json(&[
        "eval",
        "--html",
        "<canvas width=8 height=8></canvas>",
        "--script",
        r#"
       const canvas=document.querySelector('canvas');
       const c=canvas.getContext('2d'), result=[];
       c.fillStyle='white';c.fillRect(0,0,8,8);c.globalAlpha=.5;c.beginLayer();
       result.push(c.globalAlpha);
       c.fillStyle='red';c.fillRect(0,0,5,8);
       c.fillStyle='blue';c.fillRect(3,0,5,8);
       c.save();try { c.endLayer() } catch(e) { result.push(e.name) } c.restore();
       for(const op of [()=>c.restore(),()=>canvas.toDataURL(),()=>c.getImageData(0,0,1,1)])
         try { op() } catch(e) { result.push(e.name) }
       c.endLayer();
       const pixel=x=>Array.from(c.getImageData(x,1,1,1).data);
       result.push(c.globalAlpha,pixel(1),pixel(4));
       c.reset();c.filter='invert(100%)';c.fillStyle='red';c.fillRect(0,0,8,8);
       result.push(pixel(4));result
    "#,
    ]);
    assert_eq!(
        out,
        json!([
            1,
            "InvalidStateError",
            "InvalidStateError",
            "InvalidStateError",
            "InvalidStateError",
            0.5,
            [255, 128, 128, 255],
            [128, 128, 255, 255],
            [0, 255, 255, 255]
        ])
    );
}

#[test]
fn async_flags_and_nested_parser_writes_preserve_execution_order() {
    let out = json(&[
        "eval",
        "https://example.test/",
        "--html",
        r#"
      <body><script>
        window.order=[document.currentScript.async];
        const js=document.createElement('script');
        order.push(js.async);js.async=false;order.push(js.async);
        document.write('<script src="data:text/javascript,order.push(2)"><\/script><script>order.push(3)<\/script>');
        document.write('<script>order.push(4)<\/script>');
        order.push(1);
      </script><script>order.push(5)</script>"#,
        "--script",
        "order",
    ]);
    assert_eq!(out, json!([false, true, false, 1, 2, 3, 4, 5]));
}

#[test]
fn same_origin_frames_have_indexed_windows_and_isolated_language_prototypes() {
    let out = json(&[
        "eval",
        "https://host.test/",
        "--html",
        r#"<body><iframe name="sample" srcdoc="&lt;p&gt;ok&lt;/p&gt;"></iframe><iframe sandbox srcdoc="hidden"></iframe>"#,
        "--script",
        r#"
       const iframe=document.querySelector('iframe'), w=iframe.contentWindow;
       const a=new w.Array(3);
       const flags=[window.length,window.frames[0]===w,window.sample===w,
         w.Array===w.Array,w.Array!==Array,a instanceof w.Array,a instanceof Array,Array.isArray(a),
         w.getSelection() instanceof w.Selection,w.document.body.textContent,
         frames[1].document,typeof frames[1].Array,frames[1].getSelection()];
       iframe.remove();flags.push(window.length);flags
    "#,
    ]);
    assert_eq!(
        out,
        json!([
            2,
            true,
            true,
            true,
            true,
            true,
            false,
            true,
            true,
            "ok",
            null,
            "undefined",
            null,
            1
        ])
    );
}

#[test]
fn form_controls_track_live_owners_and_contribute_entries_in_tree_order() {
    let out = json(&[
        "eval",
        "https://host.test/form",
        "--html",
        r#"<body><form id="f"><input name=a value=one dirname=dir><button name=s value=go>send</button></form>
       <input form=f name=b value=two>"#,
        "--script",
        r#"
       const form=document.querySelector('form'), button=form[1];
       let reentrant='';
       form.addEventListener('formdata',e=>{
          try {new FormData(form)} catch(error) {reentrant=error.name}
          e.formData.append("extra","three");
       });
       const entries=Array.from(new FormData(form,button));
       const flags=[form.a===form[0],form.b===form[2],button.formAction,entries,reentrant];
       const shadow=document.body.insertBefore(document.createElement('div'),form);
       shadow.id='f'; flags.push(form.length,document.querySelector('[form]').form);
       flags
    "#,
    ]);
    assert_eq!(
        out,
        json!([
            true,
            true,
            "https://host.test/form",
            [
                ["a", "one"],
                ["dir", "ltr"],
                ["s", "go"],
                ["b", "two"],
                ["extra", "three"]
            ],
            "InvalidStateError",
            2,
            null
        ])
    );
}

#[test]
fn control_ranges_handle_direction_replacement_and_nontext_inputs() {
    let out = json(&[
        "eval",
        "--html",
        "<input value='abcdef'><input type=number><textarea>test</textarea>",
        "--script",
        r#"
       const [field,number]=document.querySelectorAll('input');
       const result=[field.selectionStart,field.selectionEnd,number.selectionStart];
       field.setSelectionRange(1,4,"backward");
       result.push(field.selectionDirection);
       field.setRangeText("xyz",1,3,"preserve");
       result.push(field.value,field.selectionStart,field.selectionEnd);
       try {number.setSelectionRange(1,2)} catch(e) {result.push(e.name)}
       const area=document.querySelector('textarea');area.select();area.setRangeText('OK',0,4,'select');
       result.push(area.value,area.selectionStart,area.selectionEnd);
       result
    "#,
    ]);
    assert_eq!(
        out,
        json!([
            0,
            0,
            null,
            "backward",
            "axyzdef",
            1,
            5,
            "InvalidStateError",
            "OK",
            0,
            2
        ])
    );
}

#[test]
fn hidden_content_uses_intrinsic_size_and_visibility_is_optional() {
    let out = json(&[
        "eval",
        "--html",
        r#"
      <style>#host{display:inline-block;content-visibility:hidden;contain-intrinsic-size:42px 27px}
      #child{width:81px;height:56px}</style><div id=host><div id=child></div></div>"#,
        "--script",
        r#"
      const p=document.querySelector('#host'), c=p.firstElementChild;
      const result=[p.offsetWidth,p.offsetHeight,p.checkVisibility(),c.checkVisibility(),c.getClientRects().length,c.offsetWidth,c.getBoundingClientRect().height];
      p.style.contentVisibility='visible';
      p.style.opacity=0;
      result.push(p.offsetWidth,p.offsetHeight,c.checkVisibility(),c.checkVisibility({opacityProperty:true}));
      c.style.visibility='hidden';
      result.push(c.checkVisibility(),c.checkVisibility({checkVisibilityCSS:true}));
      result
    "#,
    ]);
    assert_eq!(
        out,
        json!([
            42, 27, true, false, 1, 81, 56, 81, 56, true, false, true, false
        ])
    );
}

#[test]
fn module_resolution_and_typed_imports_are_separate() {
    let out = json(&[
        "eval",
        "https://host.test/dir/start",
        "--html",
        r#"
      <script type="importmap">{"imports":{"kit":"./pkg/index.js"}}</script>
      <script type="module">window.resolved=[import.meta.resolve('kit'),import.meta.resolve('../asset')];</script>"#,
        "--script",
        r#"(async()=>{
        const url="data:application/json,%7B%22answer%22%3A42%7D";
        const json=await import(url,{with:{type:'json'}});
        let wrong;
        try {await import(url)} catch(e) {wrong=e.name}
        const css=await import("data:text/css,div%7Bcolor:red%7D",{with:{type:'css'}});
        return [resolved,json.default.answer,wrong,css.default instanceof CSSStyleSheet,css.default.cssRules.length]
      })()"#,
    ]);
    assert_eq!(
        out,
        json!([
            [
                "https://host.test/dir/pkg/index.js",
                "https://host.test/asset"
            ],
            42,
            "TypeError",
            true,
            1
        ])
    );
}

#[test]
fn typed_style_uses_computed_dimensions_and_retains_authored_numeric_units() {
    let out = json(&[
        "eval",
        "--html",
        "<div>type</div>",
        "--script",
        r#"
    const element=document.querySelector("div");
    const map=element.attributeStyleMap;
    const widths=[element.computedStyleMap().get("width").toString()];
    map.set('width',CSS.px(-12));
    widths.push(map.get('width') instanceof CSSMathSum,getComputedStyle(element).width);
    map.set("opacity",CSS.percent(50));
    widths.push(map.get("opacity").unit,map.get("opacity").value);
    element.style.opacity="0.8";
    widths.push(map.get("opacity").unit,map.get("opacity").value);
    widths
    "#,
    ]);
    assert_eq!(
        out,
        json!(["auto", true, "0px", "percent", 50, "number", 0.8])
    );
}

#[test]
fn css_animations_seek_with_shared_document_timing() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html>
<style>
@keyframes shift { from { width: 20px; background-color: rgb(255,0,0); } to { width:100px; background-color:rgb(0,0,255);} }
body{margin:0}
#box {height:30px; animation: shift 1s linear both paused;}
</style><div id="box"></div>"#,
        "--script",
        r#"(()=>{const el=document.getElementById("box"), list=el.getAnimations(), a=list[0];if(!a)return ["missing",list.length,getComputedStyle(el).animationName];const s=getComputedStyle(el);
const result=[a.animationName,a.playState,a===document.getAnimations()[0],a.effect.target===el,a.timeline===document.timeline,a.effect.getTiming().duration,s.width];
a.currentTime=500;result.push(s.width,s.backgroundColor,a.currentTime,a.effect.getComputedTiming().progress);
a.currentTime=750;result.push(s.width);a.finish();result.push(s.width,a.playState);return result})()"#,
    ]);
    assert_eq!(
        out,
        json!([
            "shift",
            "paused",
            true,
            true,
            true,
            1000,
            "20px",
            "60px",
            "rgb(128, 0, 128)",
            500,
            0.5,
            "80px",
            "100px",
            "finished"
        ])
    );
}

#[test]
fn scripted_keyframes_interpolate_without_mutating_author_styles() {
    let out = json(&[
        "eval",
        "--html",
        "<body>",
        "--script",
        r#"(()=>{const out=[];
        const el=document.createElement('div'); el.style.cssText='width:10px;height:30px';document.body.append(el);
 const a=el.animate([{width:"20px",backgroundColor:"red"},{width:"100px",backgroundColor:"blue"}],{duration:2000,fill:"both",id:"motion"});
 out.push(a instanceof Animation,el.getAnimations()[0]===a,a.effect.target===el,a.id);
 a.pause(); a.currentTime=1000;
 out.push(a.playState,el.offsetWidth,getComputedStyle(el).backgroundColor,el.style.width,a.effect.getKeyframes().length);
 a.currentTime=1500;out.push(el.offsetWidth);a.cancel();out.push(el.offsetWidth,a.playState,el.getAnimations().length)
        return out})()"#,
    ]);
    assert_eq!(
        out,
        json!([
            true,
            true,
            true,
            "motion",
            "paused",
            60,
            "rgb(128, 0, 128)",
            "10px",
            2,
            80,
            10,
            "idle",
            0
        ])
    );
}

#[test]
fn transition_progress_updates_live_geometry() {
    let out = json(&[
        "eval",
        "--html",
        "<body>",
        "--script",
        r#"
        const el=document.createElement("div");
        el.style.cssText="width:20px;transition:width 1s linear";
        document.body.append(el);
        const start=el.offsetWidth;
        el.style.width="100px";
        const animation=el.getAnimations()[0];
        animation.pause(); animation.currentTime=500;
        [start,animation instanceof CSSTransition, animation.transitionProperty,el.offsetWidth,animation.currentTime,animation.playState]
    "#,
    ]);
    assert_eq!(out, json!([20, true, "width", 60, 500, "paused"]));
}

#[test]
fn language_and_direction_cross_shadow_roots_and_track_text() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><html lang="en-US" dir="RTL">
      <style>p:lang(en,fr){color:green}p:dir(rtl){background-color:blue}</style>
      <body><p dir="auto">123 العربية</p><div lang="fr-CA"></div></body></html>"#,
        "--script",
        r#"
        const p=document.querySelector("p"), c=getComputedStyle(p);
        const result=[document.dir,p.dir,c.direction,p.matches(':dir(rtl)'),p.matches(':lang(EN)'),
          p.matches(':lang(de, en)'),c.color,c.backgroundColor];
        p.firstChild.data='123 abc';
        result.push(c.direction,p.matches(':dir(ltr)'));
        const host=document.querySelector('div'), shadow=host.attachShadow({mode:'open'});
        const inner=shadow.appendChild(document.createElement('span'));
        result.push(inner.matches(':lang(fr)'),inner.matches(':dir(rtl)'));
        inner.lang='';
        result.push(inner.matches(':lang(fr)'),inner.matches(':lang("")'));
        document.dir='ltr';result.push(document.documentElement.dir);
        result
      "#,
    ]);
    assert_eq!(
        out,
        json!([
            "rtl",
            "auto",
            "rtl",
            true,
            true,
            true,
            "rgb(0, 128, 0)",
            "rgb(0, 0, 255)",
            "ltr",
            true,
            true,
            true,
            false,
            true,
            "ltr"
        ])
    );
}

#[test]
fn auto_direction_controls_supply_the_form_direction_field() {
    let out = json(&[
        "eval",
        "--html",
        "<form><input dir=auto name=q dirname=d></form>",
        "--script",
        r#"
       const field=document.querySelector("input");
       const direction=()=>new FormData(field.form).get("d");
       field.value="123 אבג";const rtl=direction();
       field.value="abc";[rtl,direction(),field.matches(":dir(ltr)")]
    "#,
    ]);
    assert_eq!(out, json!(["rtl", "ltr", true]));
}

#[test]
fn css_bytes_use_encoding_declaration_http_override_and_bom() {
    let css = b"@charset \"windows-1252\"; .caf\xe9{color:red}";
    let (text, label) = catpaw_web::decode_css(css, None, "utf-8");
    assert!(text.contains(".café"));
    assert_eq!(label, "windows-1252");
    let (_, label) = catpaw_web::decode_css(css, Some("text/css; charset=utf-8"), "windows-1252");
    assert_eq!(label, "UTF-8");
    let (text, label) = catpaw_web::decode_css(
        b"\xef\xbb\xbf\xc3\xa9",
        Some("text/css; charset=windows-1252"),
        "iso-8859-2",
    );
    assert_eq!((text.as_ref(), label), ("é", "UTF-8"));
    let (_, label) = catpaw_web::decode_css(b"@charset \"utf-16\"; .item{}", None, "windows-1251");
    assert_eq!(label, "UTF-8");
}

#[test]
fn adjacent_whitespace_after_removal_does_not_split_a_table() {
    let out = json(&[
        "eval",
        "--html",
        r#"<style>i{display:table-row}b{display:table-cell;height:10px}</style>
    <div><i><b style="width:15px"></b> <span></span> <b></b></i>
    <i><b style="width:30px"></b><b></b></i></div>"#,
        "--script",
        r#"
      document.querySelector('span').remove();
      const [a,b,c,d]=[...document.querySelectorAll('b')].map(e=>e.getBoundingClientRect());
      [b.x-a.x,d.x-c.x,b.x===d.x]
    "#,
    ]);
    assert_eq!(out, json!([30, 30, true]));
}

#[test]
fn table_edits_reorder_live_rows_without_including_nested_tables() {
    let out = json(&[
        "eval",
        "--html",
        "<table><tfoot><tr id=f></tr></tfoot><tbody></tbody></table>",
        "--script",
        r#"
        const t=document.querySelector('table'), rows=t.rows, bodies=t.tBodies;
        const a=t.createTHead().insertRow();a.id='head';
        const b=t.createTBody().insertRow();b.id='body';
        const cells=b.cells;
        b.insertCell().innerHTML='<table><tr><td>nested</td></tr></table>';
        const first=b.insertCell(0);
        const result=[rows instanceof HTMLCollection,t.rows===rows,rows.length,bodies.length,
          rows.namedItem('body')===b,rows[2].id,first.cellIndex,cells[1].cellIndex,b.rowIndex,
          b.sectionRowIndex,t.tHead===a.parentNode];
        t.deleteTHead(); b.deleteCell(-1); t.deleteRow(-1);
        result.push(rows.length,rows[0]===b,cells.length,a.rowIndex);
        try { b.insertCell(9); } catch(e){result.push(e.name)}
        result
        "#,
    ]);
    assert_eq!(
        out,
        json!([
            true,
            true,
            3,
            2,
            true,
            "f",
            0,
            1,
            1,
            0,
            true,
            1,
            true,
            1,
            -1,
            "IndexSizeError"
        ])
    );
}

#[test]
fn relational_style_tracks_siblings_and_unstyled_descendants() {
    let out = json(&[
        "eval",
        "--html",
        r#"<style>p { color: red } p:has(+ section .on) { color: green }
        p:has(+ section div:empty) { background-color: blue }</style>
        <p>A</p><section hidden><div>child</div></section>"#,
        "--script",
        r#"
        const style=getComputedStyle(document.querySelector("p")), inner=document.querySelector("div");
        const result=[style.color];
        inner.className="on";result.push(style.color);
        inner.textContent="";result.push(style.backgroundColor);
        inner.parentNode.remove();result.push(style.color);
        result
        "#,
    ]);
    assert_eq!(
        out,
        json!([
            "rgb(255, 0, 0)",
            "rgb(0, 128, 0)",
            "rgb(0, 0, 255)",
            "rgb(255, 0, 0)"
        ])
    );
}

#[test]
fn shape_outside_uses_the_actual_inline_band_and_keeps_float_clearance() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>
        body{margin:0}main{width:160px;line-height:0}
        #a{width:80px;height:80px;float:left;shape-outside:circle(40px at 40px 40px)}
        #b{width:80px;height:80px;float:right;shape-outside:inset(0 0 0 40px);shape-margin:10px}
        i{display:inline-block;width:10px;height:20px}
        footer{clear:both}
        </style><main><div id=a></div><div id=b></div><i></i><footer>clear</footer></main>"#,
        "--script",
        r#"
        const a = document.querySelector('#a'), b = document.querySelector('#b');
        const i = document.querySelector('i'), x=()=>Math.round(i.getBoundingClientRect().x);
        const result = [CSS.supports('shape-outside','ellipse(30% 40%)'),x(),
            document.querySelector('footer').getBoundingClientRect().top];
        a.style.shapeOutside = 'inset(0 60px 0 0)';
        result.push(x());
        a.style.shapeOutside = 'polygon(0 0,80px 80px,0 80px)';
        result.push(x());
        i.parentElement.style.textAlign = 'right';
        result.push(x());
        result
        "#,
    ]);
    assert_eq!(out, json!([true, 75, 80, 20, 20, 100]));
}

#[test]
fn scroll_into_view_honors_the_nearest_port_margin_and_padding() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>body{margin:0}
        #outer{width:220px;height:150px;overflow:auto}
        #inner{margin-top:180px;width:160px;height:100px;overflow:hidden;scroll-padding-top:10%}
        .space{height:200px}#target{height:20px;scroll-margin-block-start:12px}
        </style><div id=outer><div id=inner><div class=space></div><div id=target></div>
        <div class=space></div></div><div class=space></div></div>"#,
        "--script",
        r#"
        const inner=document.querySelector('#inner'),outer=document.querySelector('#outer');
        const target=document.querySelector('#target');
        target.scrollIntoView({block:'start',container:'nearest'});
        const result=[outer.scrollTop,inner.scrollTop,target.getBoundingClientRect().top-inner.getBoundingClientRect().top];
        target.scrollIntoView({block:'start'});
        result.push(outer.scrollTop, inner.scrollTop,target.getBoundingClientRect().top);
        result
        "#,
    ]);
    assert_eq!(out, json!([0, 178, 22, 190, 178, 12]));
}

#[test]
fn sticky_insets_respect_both_scrollport_and_parent_edges() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>body{margin:0}main{height:100px;width:180px;overflow:auto}
        section{height:160px}header{position:sticky;top:10px;height:30px}
        </style><main><section><div style="height:40px"></div><header></header></section>
        <div style="height:200px"></div></main>"#,
        "--script",
        r#"
        const scroller=document.querySelector('main'),item=document.querySelector('header');
        [0,15,80,130,150,0].map(y=>{scroller.scrollTop=y;return item.getBoundingClientRect().top})
        "#,
    ]);
    assert_eq!(out, json!([40, 25, 10, 0, -20, 40]));
}

#[test]
fn css_transition_survives_an_atomic_move_but_ends_on_removal() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>i{display:block;width:20px;transition:width 10s -5s linear}</style>
        <div><i></i></div><section></section>"#,
        "--script",
        r#"
        const el=document.querySelector('i'), parent=el.parentNode, other=document.querySelector('section');
        const width=()=>parseFloat(getComputedStyle(el).width);
        const values=[width()];
        el.style.width='120px';values.push(width());
        other.moveBefore(el,null);values.push(width());
        parent.appendChild(el); values.push(width());
        values
        "#,
    ]);
    assert_eq!(out, json!([20, 70, 70, 120]));
}

#[test]
fn origins_use_tuple_sites_and_preserve_only_copied_opaque_identity() {
    let out = json(&[
        "eval",
        "--html",
        "<a href='https://a.example.co.uk/entry'></a>",
        "--script",
        r#"
        const a=Origin.from(document.querySelector("a"));
        const b=Origin.from(new URL("https://a.example.co.uk:443/other"));
        const c=Origin.from("https://b.example.co.uk:4000/");
        const d=Origin.from("https://different.co.uk");
        const opaque=Origin.from("data:,hello"), copy=Origin.from(opaque);
        const result=[a.opaque,a.isSameOrigin(b),b.isSameOrigin(c),b.isSameSite(c),a.isSameSite(d),
          a.isSameSite(Origin.from("http://a.example.co.uk")),opaque.opaque,copy!==opaque,
          copy.isSameOrigin(opaque),opaque.isSameSite(new Origin()),
          Origin.from(globalThis).isSameOrigin(Origin.from(globalThis))];
        try{Origin.from({href:'https://example.org'})}catch(e){result.push(e.name)}
        result
        "#,
    ]);
    assert_eq!(
        out,
        json!([
            false,
            true,
            false,
            true,
            false,
            false,
            true,
            true,
            true,
            false,
            true,
            "TypeError"
        ])
    );
}

#[test]
fn canvas_dimensions_and_dictionary_conversion_are_shared_with_offscreen() {
    let out = json(&[
        "eval",
        "--html",
        "<canvas width='+80.5' height='40%'></canvas>",
        "--script",
        r#"
        const canvas=document.querySelector('canvas');
        const rect=canvas.getBoundingClientRect();
        const order=[];
        const options={
          get willReadFrequently(){order.push('read');return true},
          get alpha(){order.push('alpha');return false},
          get colorSpace(){order.push('space');return 'srgb'},
          get desynchronized(){order.push('sync');return false}
        };
        const offscreen=new OffscreenCanvas(20,10);
        const context=offscreen.getContext('2d',options);
        const settings=context.getContextAttributes();
        const result=[canvas.width,canvas.height,rect.width,rect.height,order,
          settings.alpha,settings.willReadFrequently,offscreen.getContext('2d',options)===context];
        try{offscreen.getContext('2D')}catch(e){result.push(e.name)}
        result
        "#,
    ]);
    assert_eq!(
        out,
        json!([
            80,
            40,
            80,
            40,
            // Option getters run on each call even though getContext returns
            // the existing bitmap context on the second call.
            [
                "alpha", "space", "sync", "read", "alpha", "space", "sync", "read"
            ],
            false,
            true,
            true,
            "TypeError"
        ])
    );
}

#[test]
fn responsive_sources_obey_media_sizes_and_density() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><picture><source type="image/unknown" srcset="data:,bad 1x">
        <source media="(min-width: 200px)" id="source"><img></picture>"#,
        "--script",
        r#"
        (async () => {
          const c=document.createElement("canvas"); c.width=60; c.height=20;
          const first=c.toDataURL();
          c.width=30; const second=c.toDataURL();
          const source=document.querySelector('#source'),img=document.querySelector("img");
          source.sizes="(max-width: 40px) 1px, 30px";
          source.srcset=first+" 60w, "+second+" 30w";
          await img.decode();
          const result=[img.currentSrc===second,img.naturalWidth,img.naturalHeight];
          source.srcset=first+" 2x";
          await img.decode();
          result.push(img.currentSrc===first,img.naturalWidth,img.naturalHeight);
          img.src=second;source.remove();await img.decode();
          result.push(img.currentSrc===second,img.naturalHeight);
          img.fetchPriority='HIGH';result.push(img.fetchPriority,img.getAttribute('fetchpriority'));
          return result;
        })()
        "#,
    ]);
    assert_eq!(
        out,
        json!([true, 30, 20, true, 30, 10, true, 20, "high", "HIGH"])
    );
}

#[test]
fn image_decode_rejects_a_superseded_request() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html><body>",
        "--script",
        r#"
        (async () => {
          const img=new Image(), c=document.createElement('canvas');
          c.width=23; img.src=c.toDataURL();
          const previous=img.decode().then(()=>"done",error=>error.name);
          c.width=12; img.src=c.toDataURL();await img.decode();
          document.body.appendChild(img);img.style.width="44px";img.style.transform="scale(3)";
          return [await previous,img.naturalWidth,img.width,img.getBoundingClientRect().width];
        })()
        "#,
    ]);
    assert_eq!(out, json!(["EncodingError", 12, 44, 132]));
}

#[test]
fn cell_alignment_moves_nested_replaced_and_block_content() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>
           body{margin:0}table{height:100px;border-spacing:0}
           td{padding:0;vertical-align:bottom}
           canvas{vertical-align:bottom}div{height:20px;width:20px}
        </style>
        <table><tr><td><canvas width=20 height=20></canvas></td><td><div></div></td></tr></table>"#,
        "--script",
        r#"
        const positions=()=>[...document.querySelectorAll('canvas,div')].map(e=>Math.round(e.getBoundingClientRect().bottom));
        const first=positions();
        document.querySelector('table').style.height="120px";
        [first,positions()]
        "#,
    ]);
    assert_eq!(out, json!([[100, 100], [120, 120]]));
}

#[test]
fn hit_testing_tracks_paint_order_across_static_tables() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>body{margin:0}main{width:100px;height:100px;overflow:hidden;position:relative}
        i{position:absolute;width:40px;height:40px}table{border-spacing:0}
        td{position:sticky;top:0;width:40px;height:40px}
        </style><main><i></i><table><tr><td></td></tr></table></main>"#,
        "--script",
        r#"
        const tag=()=>document.elementFromPoint(20,20).localName;
        const first=tag();
        document.querySelector('i').style.zIndex=2;
        [first,tag()]
        "#,
    ]);
    assert_eq!(out, json!(["td", "i"]));
}

#[test]
fn cdata_nodes_keep_their_type_when_moved_cloned_normalized_and_serialized() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html><div></div>",
        "--script",
        r#"
        const xml=new Document(), box=document.querySelector('div');
        const section=xml.createCDATASection('a<b&'), second=section.cloneNode();
        const errors=[];
        try{ document.createCDATASection("x"); }catch(e){ errors.push(e.name); }
        try{ xml.createCDATASection("x]]>"); }catch(e){ errors.push(e.name); }
        box.append("one",section,second,"end","!");
        box.normalize();
        const iter=document.createNodeIterator(box,NodeFilter.SHOW_CDATA_SECTION);
        const range=new Range();range.setStart(section,1);range.setEnd(second,1);
        [section instanceof Text,section instanceof CDATASection,section.nodeType,section.nodeName,
         section.ownerDocument===document,section.wholeText,box.childNodes.length,box.cloneNode(true).childNodes[1].nodeType,
         iter.nextNode()===section,iter.nextNode()===second,range.toString(),new XMLSerializer().serializeToString(second),errors]
        "#,
    ]);
    assert_eq!(
        out,
        json!([
            true,
            true,
            4,
            "#cdata-section",
            true,
            "onea<b&a<b&end!",
            4,
            4,
            true,
            true,
            "<b&a",
            "<![CDATA[a<b&]]>",
            ["NotSupportedError", "InvalidCharacterError"]
        ])
    );
}

#[test]
fn xml_parser_preserves_adjacent_empty_cdata_and_literal_markup() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html>",
        "--script",
        r#"
        const input='<root>a<![CDATA[<one>]]><![CDATA[]]>b<!--<![CDATA[skip]]>--></root>';
        const doc=new DOMParser().parseFromString(input,"application/xml");
        const root=doc.documentElement;
        root.normalize();
        [root.textContent,Array.from(root.childNodes,n=>n.nodeType),new XMLSerializer().serializeToString(root)===input]
        "#,
    ]);
    assert_eq!(out, json!(["a<one>b", [3, 4, 4, 3, 8], true]));
}

#[test]
fn line_edge_trimming_and_final_alignment_survive_reflow() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>body{margin:0}div{font:20px/80px serif;width:160px}
         i{display:inline-block;width:20px;height:20px}
         </style><div>sample</div><div style="text-align-last:right"><i></i></div>"#,
        "--script",
        r#"
        const a=document.querySelector("div"),i=document.querySelector("i");
        const rect=()=>a.getBoundingClientRect();
        const initial=rect().height;
        a.style.textBox="trim-both text";
        const trimmed=rect().height;
        const result=[initial,trimmed>0 && trimmed<40,getComputedStyle(a).textBoxTrim,
          i.getBoundingClientRect().left];
        a.style.lineHeight="90px";i.parentElement.style.textAlignLast="center";
        result.push(Math.abs(rect().height-trimmed)<0.1,i.getBoundingClientRect().left);
        a.style.textBox="normal";result.push(rect().height);
        result
        "#,
    ]);
    assert_eq!(out, json!([80, true, "trim-both", 140, true, 70, 90]));
}

#[test]
fn select_and_options_share_indexed_mutations_and_live_selection() {
    let out = json(&[
        "eval",
        "--html",
        "<select><option id=one>First</option><option>Second</option></select>",
        "--script",
        r#"
        const s=document.querySelector("select"), options=s.options, selected=s.selectedOptions;
        const a=s[0];
        const r=[a===options[0],a===s.namedItem('one'),a.selected,selected[0]===a,options===s.options,selected===s.selectedOptions];
        options.selectedIndex=1;
        r.push(s.value,selected[0]===options[1]);
        options.add(new Option('Inserted','i'),0);
        r.push(options.length,s.selectedIndex,options[0].value);
        options[1]=new Option('other','replaced');
        s[4]=new Option('last','z');
        r.push(s[1].value,s[3].text,options[4].value,s.length);
        options.remove(3);s[0]=null;
        r.push(s.length,options.selectedIndex);
        options.length=1;r.push(s.length,selected[0]===s[0]);
        r
        "#,
    ]);
    assert_eq!(
        out,
        json!([
            true, true, true, true, true, true, "Second", true, 3, 2, "i", "replaced", "", "z", 5,
            3, 1, 1, true
        ])
    );
}

#[test]
fn options_follow_wrappers_disabled_groups_and_listbox_size() {
    let out = json(&[
        "eval",
        "--html",
        "<select size=3></select>",
        "--script",
        r#"
        const s=document.querySelector("select"),g=document.createElement("optgroup"),d=document.createElement("div");
        const a=new Option("A"),b=new Option("B");
        g.disabled=true;d.append(a);g.append(d);s.append(g,b);
        const r=[s.length,s.selectedIndex,a.matches(":disabled")];
        s.size=1;r.push(s.selectedIndex,b.selected);
        g.disabled=false;r.push(a.matches(":enabled"));
        s.multiple=true; b.selected=true; a.selected=true;
        r.push(s.selectedOptions.length);
        r
        "#,
    ]);
    assert_eq!(out, json!([2, -1, true, 1, true, true, 2]));
}

#[test]
fn shadow_parts_resolve_through_exported_names_and_live_tokens() {
    let out = json(&[
        "eval",
        "--html",
        "<style>main::part(title){color:green}main::part(alt){color:red}</style><main></main>",
        "--script",
        r#"
        const outer=document.querySelector('main').attachShadow({mode:'open'});
        const inner=outer.appendChild(document.createElement('div'));
        inner.setAttribute('exportparts','heading: title, danger: alt');
        const label=inner.attachShadow({mode:'open'}).appendChild(document.createElement('span'));
        const parts=label.part;
        parts.add('heading');
        const c=getComputedStyle(label);
        const result=[label.part===parts,label.getAttribute('part'),c.color];
        label.part='danger';
        result.push(c.color,parts.contains('danger'));
        inner.setAttribute('exportparts','danger: title');
        result.push(c.color);
        result
        "#,
    ]);
    assert_eq!(
        out,
        json!([
            true,
            "heading",
            "rgb(0, 128, 0)",
            "rgb(255, 0, 0)",
            true,
            "rgb(0, 128, 0)"
        ])
    );
}

#[test]
fn normalize_relocates_live_utf16_boundaries_and_detached_splits_clamp() {
    let out = json(&[
        "eval",
        "--html",
        "<div></div>",
        "--script",
        r#"
        const element=document.querySelector('div');
        const a=document.createTextNode('ab'), b=document.createTextNode('😀'), c=document.createTextNode('xyz');
        element.append(a,b,c);
        const range=document.createRange(), gap=new Range();
        range.setStart(a,1);range.setEnd(c,2);gap.setStart(element,1);gap.setEnd(element,2);
        element.normalize();
        const d=new Document(), t=d.createTextNode('ABC'), detached=d.createRange();
        detached.selectNodeContents(t);
        const suffix=t.splitText(1);
        [range.toString(),range.endOffset,range.endContainer===a,gap.toString(),gap.startOffset,gap.endOffset,
         suffix.ownerDocument===d,detached.endContainer===t,detached.endOffset]
        "#,
    ]);
    assert_eq!(out, json!(["b😀xy", 6, true, "😀", 2, 4, true, true, 1]));
}

#[test]
fn option_text_selection_and_growth_work_on_detached_controls() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html>",
        "--script",
        r#"
        const s=document.createElement('select'), o=new Option("First");
        const span=document.createElement('span'),img=document.createElement('img');
        img.append("unreadable");span.append("  a",img,"b","  c d  ");
        o.append(span);s.append(o,new Option("Other"));
        const values=[o.text,o.label,o.value];
        o.label="";values.push(o.label);
        s.options[1].selected=true;s.options[1].selected=false;
        values.push(s.selectedIndex);
        s.options.length=300;s.options[200].selected=true;s.options.length=4;
        values.push(s.selectedIndex,s.options.length);
        s.options.length=-1;values.push(s.options.length);
        const b=new Option("B","b",true);
        values.push(b.defaultSelected,b.selected);
        values
        "#,
    ]);
    assert_eq!(
        out,
        json!([
            "First ab c d",
            "First ab c d",
            "First ab c d",
            "",
            0,
            0,
            4,
            4,
            true,
            false
        ])
    );
}

#[test]
fn option_constructor_and_attribute_selection_have_separate_state() {
    let out = json(&[
        "eval",
        "--html",
        "<select multiple><option selected>A</option><option selected>B</option></select>",
        "--script",
        r#"
         const o=new Option("value","v",false,true),s=document.querySelector('select');
         const r=[o.selected,o.defaultSelected];
         o.setAttribute('selected','');o.removeAttribute('selected');
         s.removeAttribute('multiple');
         r.push(o.selected,s.selectedIndex,s[0].selected,s[1].selected);
         o.selected=true;o.defaultSelected=false;
         r.push(o.selected);
         r
        "#,
    ]);
    assert_eq!(out, json!([true, false, false, 0, true, false, true]));
}

#[test]
fn storage_changes_are_shared_with_same_origin_frames_and_not_the_sender() {
    let out = json(&[
        "eval",
        "https://example.test/start",
        "--html",
        r#"<!doctype html><body><script>
        const received=[];
        addEventListener("storage",e=>received.push([e.key,e.oldValue,e.newValue,e.storageArea===localStorage,e.url,e.isTrusted]));
        localStorage.token="before";sessionStorage.stage="draft";
        </script>
        <iframe srcdoc="&lt;script>localStorage.token='after';localStorage.token='after';sessionStorage.stage+='2';localStorage.removeItem('missing')&lt;/script>"></iframe>"#,
        "--script",
        r#"[localStorage.token,sessionStorage.stage,received]"#,
    ]);
    assert_eq!(
        out,
        json!([
            "after",
            "draft2",
            [
                ["token", "before", "after", true, "about:srcdoc", true],
                ["stage", "draft", "draft2", false, "about:srcdoc", true]
            ]
        ])
    );
}

#[test]
fn storage_events_reinitialize_and_reject_opaque_frame_access() {
    let out = json(&[
        "eval",
        "https://example.test/start",
        "--html",
        r#"<!doctype html><body><script>localStorage.key1='root';</script>
        <iframe sandbox="allow-scripts" srcdoc="&lt;script>localStorage.key1='unsafe'&lt;/script>"></iframe>"#,
        "--script",
        r#"
        const e=new StorageEvent('storage');
        e.initStorageEvent('update',true,false,'key','a','b','source',localStorage);
        const r=[localStorage.key1,e.key,e.oldValue,e.newValue,e.url,e.storageArea===localStorage,e.bubbles];
        e.initStorageEvent('other');r.push(e.key,e.newValue,e.storageArea,e.url);r
        "#,
    ]);
    assert_eq!(
        out,
        json!([
            "root", "key", "a", "b", "source", true, true, null, null, null, ""
        ])
    );
}

#[test]
fn grouping_rules_and_declarations_keep_identity_through_edits() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>@media all { div { color: red } }</style><div>Sample</div>"#,
        "--script",
        r#"
         const el=document.querySelector('div'),style=document.querySelector('style'),sheet=style.sheet,
           group=sheet.cssRules[0], list=group.cssRules, rule=list[0], decl=rule.style;
         const result=[group instanceof CSSMediaRule,group instanceof CSSConditionRule,
          group.conditionText,decl.parentRule===rule,rule.parentRule===group,rule.parentStyleSheet===sheet,
          getComputedStyle(el).color];
         decl.setProperty("color","lime","important");result.push(getComputedStyle(el).color,rule.style===decl);
         group.insertRule('div { width: 42px }');
         result.push(list===group.cssRules,list[1]===rule,el.offsetWidth,style.textContent.includes('red'));
         group.deleteRule(1);
         result.push(rule.parentRule===null,rule.parentStyleSheet===null,decl.color,
           getComputedStyle(el).color);
         try{ group.deleteRule(4); }catch(e){result.push(e.name)}
         result
        "#,
    ]);
    assert_eq!(
        out,
        json!([
            true,
            true,
            "all",
            true,
            true,
            true,
            "rgb(255, 0, 0)",
            "rgb(0, 255, 0)",
            true,
            true,
            true,
            42,
            true,
            true,
            true,
            "lime",
            "rgb(0, 0, 0)",
            "IndexSizeError"
        ])
    );
}

#[test]
fn css_rule_style_replacement_works_on_adopted_sheets() {
    let out = json(&[
        "eval",
        "--html",
        "<div></div>",
        "--script",
        r#"
        const s=new CSSStyleSheet();s.replaceSync('div { width: 2px }');
        document.adoptedStyleSheets=[s];const r=s.cssRules[0],el=document.querySelector('div');
        const first=el.offsetWidth;r.style='width: 26px; height: 18px';
        const result=[first,el.offsetWidth,el.offsetHeight,r.style.width];
        r.selectorText='article';result.push(el.offsetWidth!==26,r.parentRule===null);
        result
        "#,
    ]);
    assert_eq!(out, json!([2, 26, 18, "26px", true, true]));
}

#[test]
fn media_rule_list_modifies_live_matching() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html><style>@media print { div { width: 99px } }</style><div></div>",
        "--script",
        r#"
        const media=document.styleSheets[0].cssRules[0],list=media.media,el=document.querySelector('div');
        const r=[list===media.media,list[0],el.offsetWidth!==99];
        list.appendMedium('screen');list.appendMedium('screen');
        r.push(list.length,media.conditionText,el.offsetWidth);
        list.deleteMedium('screen');r.push(el.offsetWidth!==99);
        media.media='all';r.push(list.mediaText,el.offsetWidth);r
        "#,
    ]);
    assert_eq!(
        out,
        json!([true, "print", true, 2, "print, screen", 99, true, "all", 99])
    );
}

#[test]
fn repeated_constructed_sheets_have_a_distinct_cascade_position() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html><div></div><main></main>",
        "--script",
        r#"
        const a=new CSSStyleSheet(),b=new CSSStyleSheet();
        a.replaceSync("div { z-index: 7 }");b.replaceSync("div { z-index: 3 }");
        const root=document.querySelector("main").attachShadow({mode:"open"});
        root.appendChild(document.createElement("div"));
        const results=[];
        for(const scope of [document,root]) {
            const computed=getComputedStyle(scope.querySelector('div'));
            scope.adoptedStyleSheets=[a,b,a];results.push(computed.zIndex);
            scope.adoptedStyleSheets=[a,b];results.push(computed.zIndex);
            scope.adoptedStyleSheets=[a,b,a];results.push(computed.zIndex);
        }
        const layer=new CSSStyleSheet();layer.replaceSync('@layer nav {}');
        results.push(layer.cssRules[0].cssText);results
        "#,
    ]);
    assert_eq!(
        out,
        json!([
            "7",
            "3",
            "7",
            "7",
            "3",
            "7",
            "@layer nav {
}"
        ])
    );
}

#[test]
fn svg_scripts_obey_parser_order_and_detached_fragment_inertness() {
    let out = json(&[
        "eval",
        "https://sample.test/",
        "--html",
        r#"<!doctype html><body>
        <script>window.sequence=['before']</script>
        <svg><script>sequence.push('svg')</script>
        <script href="data:text/javascript,sequence.push('url')"/></svg>
        <script>sequence.push('after')</script>"#,
        "--script",
        r#"
        const node=document.createElementNS('http://www.w3.org/2000/svg','svg');
        node.innerHTML='<script>sequence.push("inert")</script>';
        document.body.append(node);
        const script=document.createElementNS(node.namespaceURI,'script');
        script.textContent="sequence.push('new')";
        node.append(script);node.append(script.cloneNode(true));sequence
        "#,
    ]);
    assert_eq!(out, json!(["before", "svg", "url", "after", "new"]));
}

#[test]
fn inappropriate_resource_types_do_not_execute_as_scripts() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><body>
        <script>window.ran=[]</script>
        <script src="data:image/png,ran.push('image')" onerror="ran.push('blocked')"></script>
        <script type="module" src="data:text/css,ran.push('css')" onerror="ran.push('wrong-module')"></script>
        <script type="module" src="data:text/javascript,ran.push('module')"></script>"#,
        "--script",
        "ran",
    ]);
    assert_eq!(out, json!(["blocked", "wrong-module", "module"]));
}

#[test]
fn structured_messages_keep_worker_graphs_and_transfer_array_buffers() {
    let out = json(&[
        "eval",
        "https://example.test/",
        "--html",
        r#"<!doctype html><script>
        const code=`onmessage=async e=>{
          const d=e.data;
          d.result=[d.self===d,d.map instanceof Map,d.map.get(d)===d.set,d.set.has(d),
             d.view instanceof Uint16Array,d.view.buffer===d.bytes.buffer,d.bytes.byteOffset,
             d.view[1],d.date.getTime(),d.pattern.flags,await d.file.text(),d.file.name,
             d.num===9007199254740999n,Object.is(d.zero,-0),Number.isNaN(d.nan)];
          d.view[1]+=1;
          postMessage(d,{transfer:[d.view.buffer]});
        }`;
        const worker=new Worker(URL.createObjectURL(new Blob([code],{type:"text/javascript"})));
        const buffer=new ArrayBuffer(12), view=new Uint16Array(buffer,2,3), bytes=new Uint8Array(buffer,3,4);
        view[1]=513;
        const packet={view,bytes,map:new Map(),set:new Set(),date:new Date(42),pattern:/ab/gi,
           num:9007199254740999n,nan:NaN,zero:-0,file:new File(["data"],"demo.txt")};
        packet.self=packet; packet.map.set(packet,packet.set);packet.set.add(packet);
        worker.onmessage=e=>{const d=e.data;self.output=[...d.result,
           d.self===d,d.view[1],d.bytes.buffer===d.view.buffer,buffer.byteLength]};
        worker.onmessageerror=()=>self.output="decode failed";
        worker.onerror=e=>self.output=e.message;
        worker.postMessage(packet,[buffer]);
        </script>"#,
        "--wait-function",
        "self.output!==undefined",
        "--script",
        "self.output",
    ]);
    assert_eq!(
        out,
        json!([
            true, true, true, true, true, true, 3, 513, 42, "gi", "data", "demo.txt", true, true,
            true, true, 514, true, 0
        ])
    );
}

#[test]
fn worker_transfer_list_is_atomic_for_duplicates_and_failed_serialization() {
    let out = json(&[
        "eval",
        "https://example.test/",
        "--html",
        "<body>",
        "--script",
        r#"
        const w=new Worker(URL.createObjectURL(new Blob(["onmessage=()=>{}"],{type:'text/javascript'})));
        const a=new ArrayBuffer(4),b=new ArrayBuffer(6),r=[];
        try{w.postMessage({a,b},[a,b,a])}catch(e){r.push(e.name)}
        try{w.postMessage({a,method(){}},{transfer:[a,b]})}catch(e){r.push(e.name)}
        try{w.postMessage({a,b},[a,new Uint8Array(1)])}catch(e){r.push(e.name)}
        r.push(a.byteLength,b.byteLength);w.terminate();r
        "#,
    ]);
    assert_eq!(
        out,
        json!(["DataCloneError", "DataCloneError", "DataCloneError", 4, 6])
    );
}

#[test]
fn same_origin_frame_messages_use_the_receivers_prototypes() {
    let out = json(&[
        "eval",
        "https://example.test/",
        "--html",
        r#"<!doctype html><body><script>
        const f=document.createElement('iframe');
        f.srcdoc='<script>onmessage=e=>{const v=e.data;parent.postMessage([v instanceof Map,v.get(v).buffer],"*",[v.get(v).buffer])}<\/script>';
        const a=new Uint8Array([4,12,9]), map=new Map();map.set(map,a);
        onmessage=e=>self.output=[e.source===f.contentWindow,e.data[0],e.data[1] instanceof ArrayBuffer,new Uint8Array(e.data[1])[1],a.byteLength];
        f.onload=()=>f.contentWindow.postMessage(map,"*",[a.buffer]);
        document.body.appendChild(f);
        </script>"#,
        "--wait-function",
        "!!self.output",
        "--script",
        "self.output",
    ]);
    assert_eq!(out, json!([true, true, true, 12, 0]));
}

#[test]
fn same_origin_child_calls_use_an_active_document_and_expire_on_removal() {
    let out = json(&[
        "eval",
        "https://host.test/",
        "--html",
        r#"<!doctype html><body>
        <script>window.calls=[];function record(v){calls.push(v);return {n:calls.length}}</script>
        <iframe srcdoc="&lt;script>window.count=parent.record('child').n; function add(n){return window.count+n;}&lt;/script>"></iframe>
        <iframe sandbox="allow-scripts" srcdoc="&lt;script>parent.record('sandboxed')&lt;/script>"></iframe>
        "#,
        "--script",
        r#"
        const [f,g]=document.querySelectorAll('iframe'), w=f.contentWindow;
        const add=w.add;
        const result=[calls.join(','),w.count,add(4),typeof g.contentWindow.add];
        w.count=6;result.push(w.add(4));
        f.remove();try {add(5);result.push("still callable")}catch(e){result.push("expired")}
        result
        "#,
    ]);
    assert_eq!(out, json!(["child", 1, 5, "undefined", 10, "expired"]));
}

#[test]
fn transferred_ports_move_queues_and_keep_event_payload_identity() {
    let out = json(&[
        "eval",
        "https://host.test/",
        "--html",
        r#"<!doctype html><script>
        const bus=new MessageChannel(), channel=new MessageChannel();
        const result=[];
        bus.port2.onmessage=event=>{
            const port=event.ports[0];
            result.push(port===event.data.p,event.ports===event.ports,Object.isFrozen(event.ports));
            port.onmessage=e=>{result.push(e.data);port.postMessage('pong')};
        };
        channel.port2.onmessage=e=>{result.push(e.data);window.finished=true};
        channel.port2.postMessage("queued");
        bus.port1.postMessage({p:channel.port1},[channel.port1]);
        try{structuredClone(null,{transfer:[channel.port1]})}catch(e){result.push(e.name)}
        </script>"#,
        "--wait-function",
        "!!window.finished",
        "--script",
        "result",
    ]);
    assert_eq!(
        out,
        json!(["DataCloneError", true, true, true, "queued", "pong"])
    );
}

#[test]
fn sender_port_is_rejected_and_target_port_becomes_detached() {
    let out = json(&[
        "eval",
        "--html",
        "<body>",
        "--script",
        r#"
        const c=new MessageChannel(), bytes=new ArrayBuffer(8),result=[];
        try{c.port1.postMessage(0,[bytes,c.port1])}catch(e){result.push(e.name)}
        result.push(bytes.byteLength);
        c.port1.postMessage(1,{transfer:[c.port2]});
        try{structuredClone(c.port2,{transfer:[c.port2]})}catch(e){result.push(e.name)}
        result
        "#,
    ]);
    assert_eq!(out, json!(["DataCloneError", 8, "DataCloneError"]));
}

#[test]
fn worker_port_transfer_preserves_queued_data_and_entanglement_in_both_directions() {
    let result = json(&[
        "eval",
        "https://host.test/",
        "--html",
        r#"<!doctype html><script>
        const code = "onmessage=e=>{const p=e.ports[0],r=[e.ports.length,e.data.p===p,e.data.same===p,p instanceof MessagePort];"+
          "p.onmessage=m=>{ r.push(m.data); if(r.length===6) postMessage({r,p},[p]) };}";
        const worker = new Worker(URL.createObjectURL(new Blob([code],{type:"text/javascript"})));
        const c=new MessageChannel(), r=[];
        c.port1.onmessage=()=>r.push("stale");
        c.port2.postMessage("before");
        worker.postMessage({p:c.port1,same:c.port1},[c.port1]);
        c.port2.postMessage("after");
        c.port1.close();
        worker.onmessage=e=>{
          const port=e.ports[0];
          r.push(...e.data.r,e.data.p===port,port!==c.port1);
          port.onmessage=m=>{r.push(m.data);port.postMessage("reply")};
          c.port2.postMessage("back");
        };
        c.port2.onmessage=e=>{r.push(e.data);window.done=true};
        </script>"#,
        "--wait-function",
        "!!window.done",
        "--script",
        "r",
    ]);
    assert_eq!(
        result,
        json!([
            1, true, true, true, "before", "after", true, true, "back", "reply"
        ])
    );
}

#[test]
fn frame_port_transfer_handles_unreferenced_ports_and_nested_buffers() {
    let result = json(&[
        "eval",
        "https://host.test/",
        "--html",
        r#"<!doctype html><body><script>
        const f=document.createElement('iframe'), c=new MessageChannel(), out=[];
        f.srcdoc='<script>onmessage=e=>{const p=e.ports[0];p.onmessage=m=>{const v=m.data;v[1]+=2;p.postMessage([v,e.data,e.ports.length],[v.buffer])};}<\/script>';
        f.onload=()=>{
          f.contentWindow.postMessage("start","*",[c.port1]);
          const v=new Uint8Array([1,7,3]);
          c.port2.postMessage(v,{transfer:[v.buffer]});
          out.push(v.byteLength);
        };
        c.port2.onmessage=e=>{const [v,s,n]=e.data;out.push(v instanceof Uint8Array,...v,s,n);window.done=true};
        document.body.appendChild(f);
        </script>"#,
        "--wait-function",
        "!!window.done",
        "--script",
        "out",
    ]);
    assert_eq!(result, json!([0, true, 1, 9, 3, "start", 1]));
}

#[test]
fn port_transfer_validates_the_complete_graph_before_detaching_anything() {
    let result = json(&[
        "eval",
        "https://host.test/",
        "--html",
        "<body>",
        "--script",
        r#"
        const w=new Worker(URL.createObjectURL(new Blob(["onmessage=()=>{}"],{type:"text/javascript"})));
        const p=new MessageChannel().port1, q=new MessageChannel().port1, b=new ArrayBuffer(4),r=[];
        try{w.postMessage({p},[b])}catch(e){r.push(e.name)}
        try{w.postMessage({p},[b,p,p])}catch(e){r.push(e.name)}
        try{w.postMessage({p,method(){}},[p,b])}catch(e){r.push(e.name)}
        try{w.postMessage({get value(){structuredClone(q,{transfer:[q]});return 0}},[b,p,q])}catch(e){r.push(e.name)}
        r.push(b.byteLength,structuredClone(p,{transfer:[p]}) instanceof MessagePort);
        w.terminate();r
        "#,
    ]);
    assert_eq!(
        result,
        json!([
            "DataCloneError",
            "DataCloneError",
            "DataCloneError",
            "DataCloneError",
            4,
            true
        ])
    );
}

#[test]
fn cross_worker_stream_transfer_keeps_private_ports_out_of_the_event() {
    let result = json(&[
        "eval",
        "https://host.test/",
        "--html",
        r#"<!doctype html><script>
        const code = "onmessage=async e=>{try{const {input,output,link,again}=e.data;"+
          "const reader=input.getReader(),writer=output.getWriter();"+
          "const v=await reader.read();await writer.write(v.value+5);await writer.close();"+
          "e.ports[0].postMessage([e.ports.length,link===e.ports[0],again===input,(await reader.read()).done]);"+
          "}catch(ex){postMessage(String(ex))}}";
        const worker=new Worker(URL.createObjectURL(new Blob([code],{type:"text/javascript"})));
        const c=new MessageChannel(), input=new ReadableStream({start(ctrl){ctrl.enqueue(7);ctrl.close()}});
        const output=new WritableStream({write(v){self.chunk=v},close(){self.closedSink=true}});
        c.port2.onmessage=e=>self.observed=e.data;
        worker.onmessage=e=>self.error=e.data;
        worker.postMessage({input,again:input,link:c.port1,output},[input,c.port1,output]);
        self.locks=[input.locked,output.locked];
        </script>"#,
        "--wait-function",
        "!!self.error||!!(self.observed&&self.closedSink)",
        "--script",
        "self.error||[self.locks,self.observed,self.chunk]",
    ]);
    assert_eq!(result, json!([[true, true], [1, true, true, true], 12]));
}

#[test]
fn stream_transfer_rejects_locked_and_duplicate_sides_before_commit() {
    let out = json(&[
        "eval",
        "--html",
        "<body>",
        "--script",
        r#"
        const c=new MessageChannel(), t=new TransformStream(), b=new ArrayBuffer(8), r=[];
        for(const list of [[b,t,t.readable],[t,b,t.writable],[t,t]]){
          try{c.port1.postMessage({t},list)}catch(e){r.push(e.name)}
        }
        const reader=t.readable.getReader();
        try{c.port1.postMessage({t},[b,t])}catch(e){r.push(e.name)}
        reader.releaseLock();
        r.push(t.readable.locked,t.writable.locked,b.byteLength);
        r
        "#,
    ]);
    assert_eq!(
        out,
        json!([
            "DataCloneError",
            "DataCloneError",
            "DataCloneError",
            "DataCloneError",
            false,
            false,
            8
        ])
    );
}

#[test]
fn stream_cancellation_clones_only_own_error_message_data() {
    let result = json(&[
        "eval",
        "--html",
        "<body>",
        "--script",
        r#"
        (async()=>{
          let calls=0;
          const input=new TypeError();
          Object.defineProperty(input,"message",{get(){calls++;return "getter"}});
          const copy=structuredClone(input);
          const reason=new Promise(resolve=>{
            const source=new ReadableStream({cancel:resolve});
            structuredClone(source,{transfer:[source]}).cancel(input);
          });
          const value=await reason;
          return [calls,copy.message,value instanceof TypeError,value.message];
        })()
        "#,
    ]);
    assert_eq!(result, json!([0, "", true, ""]));
}

#[test]
fn collapsed_table_tracks_reserve_only_the_winning_half_borders() {
    let result = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>
         body{margin:0}main{display:table;table-layout:fixed;width:80px;border-collapse:collapse}
         header{display:table-row-group;border:4px solid blue}
         section{display:table-row}i{display:table-cell;height:10px}
         </style><main><header><section><i></i><i></i></section><section><i></i><i></i></section></header></main>"#,
        "--script",
        r#"
        const table=document.querySelector("main"), group=document.querySelector("header"),
          first=document.querySelector("i");
        function geometry(){
          const b=table.getBoundingClientRect(),cell=first.getBoundingClientRect();
          return [b.width,b.height,cell.left,cell.top,cell.width,cell.height];
        }
        const before=geometry();
        group.style.borderWidth="8px";
        const changed=geometry();
        group.style.borderStyle="hidden";
        [before,changed,geometry()]
        "#,
    ]);
    assert_eq!(
        result,
        json!([
            [84, 28, 2, 2, 40, 12],
            [88, 36, 4, 4, 40, 14],
            [80, 20, 0, 0, 40, 10]
        ])
    );
}

#[test]
fn editable_counter_descriptors_keep_identity_and_validate_before_replacement() {
    let out = json(&[
        "eval",
        "--html",
        r#"<style>@counter-style Foo {system:fixed 3;symbols: A B C}</style><body>"#,
        "--script",
        r#"
        const sheet=document.styleSheets[0], rule=sheet.cssRules[0];
        const r=[rule.constructor.name,rule instanceof CSSRule,rule instanceof CSSGroupingRule,
          CSSRule.COUNTER_STYLE_RULE===rule.type,rule.name,rule.system,rule.symbols,rule.prefix];
        rule.system="numeric";rule.name="none";rule.symbols="X Y; suffix: '!'";
        r.push(rule.name,rule.system,rule.symbols);
        rule.name="Demo";rule.system="fixed -1";rule.negative="'<' '>'";
        rule.suffix="'!'";rule.fallback="UPPER-ROMAN";
        r.push(sheet.cssRules[0]===rule,rule.name,rule.system,rule.negative,rule.suffix,rule.fallback,
          rule.cssText.includes("fixed -1"),rule.parentStyleSheet===sheet);
        sheet.deleteRule(0);r.push(rule.parentStyleSheet===null);r
        "#,
    ]);
    assert_eq!(
        out,
        json!([
            "CSSCounterStyleRule",
            true,
            false,
            true,
            "Foo",
            "fixed 3",
            "A B C",
            "",
            "Foo",
            "fixed 3",
            "A B C",
            true,
            "Demo",
            "fixed -1",
            "\"<\" \">\"",
            "\"!\"",
            "upper-roman",
            true,
            true,
            true
        ])
    );
}

#[test]
fn counter_rule_renaming_and_symbol_edits_restyle_live_generated_content() {
    let out = json(&[
        "eval",
        "--html",
        r#"<style>
        @counter-style item {system:fixed;symbols:"a"}
        span {display:inline-block; font:20px monospace;counter-reset:x 1}
        span::before {content:counter(x,item)}
        </style><span></span>"#,
        "--script",
        r#"
        const box=document.querySelector('span'), rule=document.styleSheets[0].cssRules[0];
        const w=box.offsetWidth;
        rule.symbols='"longer"';
        const larger=box.offsetWidth;
        rule.name='changed';
        [w>0,larger>5*w,box.offsetWidth===w]
        "#,
    ]);
    assert_eq!(out, json!([true, true, true]));
}

#[test]
fn aligned_blocks_use_content_sizes_and_limit_default_overflow() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>
 body{margin:0}
 .area{display:inline-block;position:relative;border:3px solid black;width:100px;height:100px}
 .area>div{inset:20px 10px 10px 20px;position:absolute;place-self:center}
 i{display:block;width:20px;height:20px}
 .normal>div{position:static;justify-self:end}
 </style><section class=area><div><i></i></div></section>
 <section class=area><div><i style="width:95px;height:80px"></i></div></section>
 <section class=area><div><i style="width:120px;height:120px"></i></div></section>
 <section class="area normal"><div><i></i></div></section>
 <section class=area style="direction:rtl"><div style="place-self:end start"><i></i></div></section>
 <section class=area style="writing-mode:vertical-rl"><div style="place-self:start end"><i></i></div></section>"#,
        "--script",
        r#"Array.from(document.querySelectorAll("section>div"),e=>[e.offsetLeft,e.offsetTop,e.offsetWidth,e.offsetHeight])"#,
    ]);
    assert_eq!(
        out,
        json!([
            [45, 45, 20, 20],
            [5, 15, 95, 80],
            [0, 0, 120, 120],
            [80, 0, 20, 20],
            [70, 70, 20, 20],
            [70, 70, 20, 20]
        ])
    );
}

#[test]
fn safe_unsafe_and_auto_margin_alignment_differ_when_space_runs_out() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>
        body{margin:0}section{position:relative;width:100px;height:100px}
        div{position:absolute;inset:20px 10px 10px 20px;width:90px;height:90px}
        </style><section>
         <div style="place-self:safe center"></div>
         <div style="place-self:unsafe end"></div>
         <div style="width:30px;height:30px;place-self:end;margin:auto"></div>
        </section>"#,
        "--script",
        r#"Array.from(document.querySelectorAll("section>div"),e=>[e.offsetLeft,e.offsetTop,e.offsetWidth,e.offsetHeight])"#,
    ]);
    assert_eq!(
        out,
        json!([[10, 10, 90, 90], [0, 0, 90, 90], [40, 40, 30, 30]])
    );
}

#[test]
fn same_origin_window_assignments_keep_object_identity_and_invoke_callbacks() {
    let value = json(&[
        "eval",
        "https://example.test/",
        "--html",
        r#"<!doctype html><body><script>
        const frame=document.createElement('iframe'),events=[];
        const state={value:1, child:{count:5},increment(n){this.value+=n;return this.value}};
        state.alias=state.child;
        function consume(data){ events.push(data); }
        frame.srcdoc='<script>onmessage=()=>{try {const same=state.child===state.alias;state.child.count=8;consume([same,state.increment(2),state.child.count]);parent.postMessage("ok","*")}catch(e){parent.postMessage(String(e),"*")}}<\/script>';
        frame.onload=()=>{
          const w=frame.contentWindow;
          w.state=state;w.consume=consume;
          events.push(w.state===state,w.consume===consume);
          state.value=10;
          w.postMessage("run","*");
        };
        onmessage=e=>{events.push(e.data,state.value,state.child.count);self.finished=true};
        document.body.appendChild(frame);
        </script>"#,
        "--wait-function",
        "!!self.finished",
        "--script",
        "events",
    ]);
    assert_eq!(value, json!([true, true, [true, 12, 8], "ok", 12, 8]));
}

#[test]
fn exported_callbacks_cannot_outlive_their_source_window() {
    let value = json(&[
        "eval",
        "https://example.test/",
        "--html",
        r#"<!doctype html><body>
        <iframe srcdoc="&lt;script>parent.report=()=>42;parent.detail={value:23}&lt;/script>"></iframe>
        <iframe sandbox="allow-scripts" srcdoc="&lt;script>parent.untrusted=()=>0&lt;/script>"></iframe>"#,
        "--script",
        r#"
        const result=[report(),detail.value,typeof window.untrusted];
        document.querySelector("iframe").remove();
        for(const read of [()=>report(),()=>detail.value,()=>detail.value=2]){
          try{read();result.push('live')}catch(e){result.push(e.name)}
        }
        result
        "#,
    ]);
    assert_eq!(
        value,
        json!([42, 23, "undefined", "TypeError", "TypeError", "TypeError"])
    );
}

#[test]
fn html_serialization_skips_styling_but_keeps_the_selected_root() {
    let html = "<base href='https://site.test/a/'><style>em{display:none}</style><main><em>raw</em>shown</main>";
    let selected = json(&["html", "--html", html, "--selector", "main", "--json"]);
    assert_eq!(selected["content"], "<main><em>raw</em>shown</main>");
    let bundle = json(&[
        "render",
        "--html",
        html,
        "--selector",
        "main",
        "--outputs",
        "text,html,markdown",
    ]);
    assert_eq!(bundle["html"], selected["content"]);
    assert_eq!(bundle["text"], "shown");
    assert_eq!(bundle["markdown"], "shown\n");
    let missing = invoke(&["html", "--html", html, "--selector", ".missing", "--json"]);
    assert!(!missing.status.success());
    let failure: serde_json::Value = serde_json::from_slice(&missing.stdout).unwrap();
    assert!(failure.to_string().contains("no_such_element"));
}

#[test]
fn multicol_rects_hit_testing_and_overflow_share_fragment_boundaries() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>body{margin:0}
        main{width:110px;height:50px;columns:2;column-gap:10px;column-fill:auto}
        section{height:125px;background:lime}
        </style><main><section></section></main>"#,
        "--script",
        r#"
        const s=document.querySelector("section"), m=s.parentNode;
        const boxes=()=>[...s.getClientRects()].map(r=>[r.x,r.y,r.width,r.height]);
        const r=[boxes(),document.elementFromPoint(78,8)===s,document.elementFromPoint(54,8)===m,
          m.scrollWidth,m.scrollHeight];
        m.style.direction="rtl";r.push(boxes());r
        "#,
    ]);
    assert_eq!(
        out,
        json!([
            [[0, 0, 50, 50], [60, 0, 50, 50], [120, 0, 50, 25]],
            true,
            true,
            170,
            50,
            [[60, 0, 50, 50], [0, 0, 50, 50], [-60, 0, 50, 25]]
        ])
    );
}

#[test]
fn balanced_columns_respect_forced_breaks_and_avoid_splitting_boxes() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>body{margin:0}
        main{width:120px;columns:2;column-gap:0}
        section{height:30px;break-inside:avoid}
        </style><main><section></section><section></section><section></section></main>"#,
        "--script",
        r#"
        const m=document.querySelector("main"),s=m.children;
        const bounds=e=>{const r=e.getBoundingClientRect();return [r.x,r.y,r.width,r.height]};
        const r=[bounds(m),bounds(s[1]),bounds(s[2])];
        s[1].style.breakBefore="column";
        r.push(bounds(s[1]),bounds(s[2]));
        r
        "#,
    ]);
    assert_eq!(
        out,
        json!([
            [0, 0, 120, 60],
            [0, 30, 60, 30],
            [60, 0, 60, 30],
            [60, 0, 60, 30],
            [60, 30, 60, 30]
        ])
    );
}

#[test]
fn column_spanner_resets_the_flow_and_uses_the_full_width() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>
            body{margin:0}main{width:120px;columns:2;column-gap:0}
            section{height:100px}header{column-span:all;height:20px}
            </style><main><section></section><header></header><section></section></main>"#,
        "--script",
        r#"const m=document.querySelector("main");
        const box=e=>[...e.getClientRects()].map(r=>[r.left,r.top,r.width,r.height]);
        [m.offsetHeight,...Array.from(m.children,box),m.lastChild.offsetTop,m.lastChild.offsetWidth,
            document.elementFromPoint(95,58)===m.children[1]]"#,
    ]);
    assert_eq!(
        out,
        json!([
            120,
            [[0, 0, 60, 50], [60, 0, 60, 50]],
            [[0, 50, 120, 20]],
            [[0, 70, 60, 50], [60, 70, 60, 50]],
            70,
            120,
            true
        ])
    );
}

#[test]
fn column_line_constraints_and_overflowing_transforms_are_observable() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>
        body{margin:0}main{columns:2;column-gap:0;width:160px}
        article{line-height:20px;widows:2;orphans:2}
        footer{columns:2;height:50px;column-fill:auto}
        aside{width:25px;height:25px;transform:translate(25px,70px)}
        </style><main><article>a<br>b<br>c</article></main>
        <footer><aside></aside></footer>"#,
        "--script",
        r#"const m=document.querySelector("main"),a=m.firstChild,f=document.querySelector("footer");
        const result=[m.offsetHeight,getComputedStyle(a).widows,getComputedStyle(a).orphans];
        a.style.widows=1;a.style.orphans=1;
        result.push(m.offsetHeight,document.elementFromPoint(26,f.offsetTop+72)===f.firstChild);
        result"#,
    ]);
    assert_eq!(out, json!([60, "2", "2", 40, true]));
}

#[test]
fn growing_strings_preserve_old_snapshots_and_utf16_boundaries() {
    let out = json(&[
        "eval",
        "--html",
        "<body>",
        "--script",
        r#"
        let value="x".repeat(512),saved=[],expected=[];
        for(let i=0;i<8200;i++){
          const chunk=i%3===0?"ab":i%3===1?"\uD83D":"\uDE80";
          value+=chunk;expected.push(chunk);
          if(i===11||i===3000||i===6000) saved.push([value,expected.join("")]);
        }
        const branch=saved[0][0]+saved[1][0].slice(-7);
        const map=new Map([[value,1],[branch,2]]);
        [value==="x".repeat(512)+expected.join(""),
         saved.every(([copy,tail])=>copy==="x".repeat(512)+tail),
         branch==="x".repeat(512)+saved[0][1]+saved[1][1].slice(-7),
         map.get("x".repeat(512)+expected.join("")),
         JSON.parse(JSON.stringify(value))===value,
         (value+value).length===value.length*2]
        "#,
    ]);
    assert_eq!(out, json!([true, true, true, 1, true, true]));
}

#[test]
fn markup_tracks_and_script_tracks_share_a_live_ordered_list() {
    let out = json(&[
        "eval",
        "--html",
        r#"<video><track label="English" id="a" srclang="en"></video>"#,
        "--script",
        r#"
        const v=document.querySelector('video'),t=v.firstChild, list=v.textTracks;
        const manual=v.addTextTrack("metadata","Notes","en");
        const later=document.createElement("track");later.kind="CAPTIONS";
        v.appendChild(later);
        const seen=[list.length,list[0]===t.track,list[1]===later.track,list[2]===manual,
            t.kind,t.track.label,t.track.language,list.getTrackById("a")===t.track,
            later.track.kind,manual.mode,t.track.mode,t.track.cues===null];
        later.kind="invalid";t.label="Updated";
        seen.push(t.track.label,later.track.kind,later.track===list[1]);
        t.remove();seen.push(list.length,list[0]===later.track);seen
        "#,
    ]);
    assert_eq!(
        out,
        json!([
            3,
            true,
            true,
            true,
            "subtitles",
            "English",
            "en",
            true,
            "captions",
            "hidden",
            "disabled",
            true,
            "Updated",
            "metadata",
            true,
            2,
            true
        ])
    );
}

#[test]
fn live_webvtt_cues_sort_on_edit_and_move_between_tracks() {
    let out = json(&[
        "eval",
        "--html",
        "<video></video>",
        "--script",
        r#"
        const v=document.querySelector("video"),first=v.addTextTrack("subtitles"),second=v.addTextTrack("metadata");
        const a=new VTTCue(2,4,"one"), b=new VTTCue(2,7,"<b>two</b>"), c=new VTTCue(1,5,"three");
        b.id="id2";
        const cues=first.cues;
        for(const cue of [a,b,c])first.addCue(cue);
        const result=[cues instanceof TextTrackCueList,cues===first.cues,cues.length,
          cues[0]===c,cues[1]===b,cues.getCueById("id2")===b,b.getCueAsHTML().firstChild.localName];
        b.startTime=0;result.push(cues[0]===b);
        second.addCue(b);result.push(cues.length,b.track===second,second.cues.length);
        try{first.removeCue(b)}catch(e){result.push(e.name)}
        v.currentTime=3;result.push(first.activeCues.length);
        first.mode="disabled";result.push(first.cues===null);result
        "#,
    ]);
    assert_eq!(
        out,
        json!([
            true,
            true,
            3,
            true,
            true,
            true,
            "b",
            true,
            2,
            true,
            1,
            "NotFoundError",
            2,
            true
        ])
    );
}

#[test]
fn declared_typed_styles_are_live_and_numeric_values_iterate() {
    let out = json(&[
        "eval",
        "--html",
        "<style>p { width: 10px; }</style><p></p>",
        "--script",
        r#"
      const sheet=document.styleSheets[0],rule=sheet.cssRules[0],map=rule.styleMap;
      const result=[map instanceof StylePropertyMap,rule.styleMap===map,map.get("width").value];
      map.set("width", CSS.px(26));
      result.push(rule.style.width,document.querySelector("p").offsetWidth);
      rule.style.width="7px";result.push(map.get("width").value);
      const nums=new CSSMathSum(CSS.px(2),CSS.px(3)).values,receiver={};
      nums.forEach(function(value,index,owner){
         result.push(index,value.value,this===receiver,owner===nums);
      },receiver);
      result.push([...nums.keys()],nums[Symbol.iterator]===nums.values);
      map.clear();result.push(map.size,rule.style.width);result
      "#,
    ]);
    assert_eq!(
        out,
        json!([
            true,
            true,
            10,
            "26px",
            26,
            7,
            0,
            2,
            true,
            true,
            1,
            3,
            true,
            true,
            [0, 1],
            true,
            0,
            ""
        ])
    );
}

#[test]
fn indexed_typed_css_lists_keep_live_array_iteration() {
    let value = json(&[
        "eval",
        "--html",
        "<body>",
        "--script",
        r#"
        const data=new CSSUnparsedValue(["one","two"]), names=[];
        data.forEach((item,index,self)=>names.push([item,index,self===data]));
        const transform=new CSSTransformValue([new CSSRotate(CSS.deg(15))]);
        transform.forEach(c=>names.push(c.angle.value));
        data[1]="updated";
        [names,[...data.entries()],Object.keys(transform),0 in transform,1 in transform]
        "#,
    ]);
    assert_eq!(
        value,
        json!([
            [["one", 0, true], ["two", 1, true], 15],
            [[0, "one"], [1, "updated"]],
            ["0"],
            true,
            false
        ])
    );
}

#[test]
fn typed_colors_follow_mutable_channels_and_canvas_snapshot_rules() {
    let out = json(&[
        "eval",
        "--html",
        "<canvas width=4 height=4></canvas>",
        "--script",
        r#"
      const ctx=document.querySelector("canvas").getContext("2d");
      const rgb=new CSSRGB(1,CSS.percent(0),1);
      ctx.fillStyle=rgb;rgb.r=0;
      const result=[rgb instanceof CSSColorValue,ctx.fillStyle];
      ctx.fillStyle=rgb;result.push(ctx.fillStyle);
      const hsl=new CSSHSL(CSS.deg(180),1,0.5);
      ctx.fillStyle=hsl;result.push(ctx.fillStyle);
      ctx.fillStyle={r:0,g:1,b:0,a:.5};
      ctx.fillRect(0,0,1,1);
      result.push(...ctx.getImageData(0,0,1,1).data);
      try {hsl.l=CSS.px(5)} catch (e) {result.push(e.name)}
      result.push(hsl.l.value);result
      "#,
    ]);
    assert_eq!(
        out,
        json!([
            true,
            "#ff00ff",
            "#0000ff",
            "#00ffff",
            0,
            255,
            0,
            128,
            "TypeError",
            50
        ])
    );
}

#[test]
fn intersection_observers_account_for_all_scroll_clips_and_unrendered_nodes() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>
      body{margin:0}main{height:90px;width:200px;overflow:hidden}
      section{height:100px;width:100px;overflow:hidden}i{display:block;width:50px;height:50px;margin-top:100px}
      </style><main><section><i></i></section></main><p hidden></p>"#,
        "--script",
        r#"
        const target=document.querySelector("i"),root=document.querySelector("main");
        const observe=(node,props)=>new Promise(ok=>{
            const io=new IntersectionObserver(entries=>{
                const e=entries[0];io.disconnect();
                ok([e.isIntersecting,e.intersectionRatio,e.intersectionRect.height]);
            },props);io.observe(node);
        });
        Promise.all([
          observe(target,{}),
          observe(target,{scrollMargin:"0px 0px 20px"}),
          observe(target,{root,rootMargin:"0px 0px 25px",scrollMargin:"0px 0px 10px"}),
          observe(document.querySelector("p"),{})
        ])"#,
    ]);
    assert_eq!(
        out,
        json!([
            [false, 0, 0],
            [true, 0.2, 10],
            [true, 0.2, 10],
            [false, 0, 0]
        ])
    );
}

#[test]
fn intersection_margins_use_absolute_lengths_and_root_dimensions() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>
      body{margin:0}main{width:200px;height:50px;border:2px solid;overflow:clip}
      i{display:block;height:30px;width:100px;position:relative;top:45px}
      </style><main><i></i></main>"#,
        "--script",
        r#"
        const target=document.querySelector("i"),root=target.parentElement;
        new Promise(ok=>{
          const io=new IntersectionObserver(([e])=>{
            ok([e.rootBounds.x,e.rootBounds.y,e.rootBounds.width,e.rootBounds.height,
                e.intersectionRect.height,io.scrollMargin]);io.disconnect();
          },{root,rootMargin:"0px 0px 10%",scrollMargin:"1in 12pt 1pc 2.54cm"});
          io.observe(target);
        })"#,
    ]);
    assert_eq!(out, json!([2, 2, 200, 55, 10, "96px 16px 16px 96px"]));
}

#[test]
fn visible_overflow_on_one_axis_allows_intersections_and_hits() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>
      body{margin:0}main{position:relative;width:100px;height:50px;overflow:visible clip}
      i{position:absolute;left:100%;top:20px;width:60px;height:60px;background:red}
      </style><main><i></i></main>"#,
        "--script",
        r#"
        const target=document.querySelector("i");
        new Promise(ok=>{
          const io=new IntersectionObserver(([e])=>{
            ok([e.isIntersecting,e.intersectionRect.width,e.intersectionRect.height,
                document.elementFromPoint(120,30)===target,
                document.elementFromPoint(120,70)===target]);io.disconnect();
          });
          io.observe(target);
        })"#,
    ]);
    assert_eq!(out, json!([true, 60, 30, true, false]));
}

#[test]
fn snap_respects_scroll_intent_stops_and_reflow() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>
      #port{width:140px;height:100px;overflow:auto;scroll-snap-type:block mandatory}
      #port>div{height:100px;scroll-snap-align:start}
      #second{scroll-snap-stop:always}
      </style><main id="port"><div></div><div id="second"></div><div></div><div></div></main>"#,
        "--script",
        r#"
      const result=[port.scrollTop];
      port.scrollBy(0,270);result.push(port.scrollTop);
      port.scrollBy({top:4});result.push(port.scrollTop);
      second.style.height='300px';result.push(port.scrollTop);
      port.scrollTo(0,10);result.push(port.scrollTop);
      port.scrollTop=293;result.push(port.scrollTop);
      port.scrollTo(0,481);result.push(port.scrollTop);
      result"#,
    ]);
    assert_eq!(out, json!([0, 100, 200, 400, 0, 293, 500]));
}

#[test]
fn snap_ports_follow_padding_margin_and_nested_ownership() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>
      main{width:200px;height:120px;overflow:auto;scroll-snap-type:y mandatory;scroll-padding-top:10px}
      article{height:120px;scroll-snap-type:y mandatory}
      section{height:60px;scroll-snap-align:start;scroll-margin:5px}
      aside{height:300px}
      </style><main id="port"><article><section></section></article><section id="target"></section><aside></aside></main>"#,
        "--script",
        r#"
      const result=[port.scrollTop,target.getBoundingClientRect().top-port.getBoundingClientRect().top];
      target.style.scrollSnapAlign='end';
      result.push(port.scrollTop);
      port.style.scrollSnapType='y proximity';port.scrollTo(0,220);result.push(port.scrollTop);
      result"#,
    ]);
    assert_eq!(out, json!([105, 15, 65, 220]));
}

#[test]
fn viewport_snaps_the_root_and_retains_target_on_resize() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>
      html{scroll-snap-type:y mandatory}body{margin:0}
      header{height:160px}section{scroll-snap-align:start;height:2000px}
      </style><header id="topper"></header><section></section>"#,
        "--script",
        r#"
      const a=scrollY;topper.style.height='250px';
      [a,pageYOffset,document.documentElement.scrollTop,document.querySelector('section').getBoundingClientRect().top]"#,
    ]);
    assert_eq!(out, json!([160, 250, 250, 0]));
}

#[test]
fn viewport_extent_includes_absolute_boxes_and_ignores_fixed_boxes() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>
        html{scroll-snap-type:y mandatory}body{margin:0}
        article{position:absolute;left:0;top:650px;width:60px;height:80px;scroll-snap-align:start}
        aside{position:absolute;left:0;top:0;width:80px;height:2800px}
        footer{position:fixed;left:0;top:3400px;width:90px;height:40px}
        </style><article></article><aside></aside><footer></footer>"#,
        "--script",
        r#"[scrollY,document.scrollingElement.scrollHeight,document.querySelector("article").getBoundingClientRect().top]"#,
    ]);
    assert_eq!(out, json!([650, 2800, 0]));
}

#[test]
fn focusing_outside_the_scrollport_obeys_prevent_scroll_and_scroll_end() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>
        main{height:90px;width:150px;overflow:auto}
        button{display:block;height:30px;margin:0;padding:0;scroll-margin:10px}
        aside{height:200px}
        </style><main id="port"><aside></aside><button id="target">focus</button><aside></aside></main>"#,
        "--script",
        r#"
        new Promise(ok=>{
          const a=[];
          port.addEventListener('scroll',()=>a.push(port.scrollTop));
          port.addEventListener('scrollend',()=>ok(a));
          target.focus({preventScroll:true});a.push(port.scrollTop);target.blur();
          port.scrollTop=10;target.focus();a.push(port.scrollTop);
        })"#,
    ]);
    assert_eq!(out, json!([0, 170, 170]));
}

#[test]
fn nowrap_applies_to_leading_atomic_inline_boxes_and_the_last_snap_is_clamped() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>
        #port{width:300px;overflow:auto;border:4px solid;white-space:nowrap;scroll-snap-type:x mandatory}
        i{display:inline-block;width:156px;height:20px;scroll-snap-align:start}
        </style><main id="port"><i></i><i></i></main>"#,
        "--script",
        r#"const a=[port.clientWidth,port.scrollWidth];
        port.scrollLeft=7;a.push(port.scrollLeft);
        port.style.whiteSpace="normal";a.push(port.scrollWidth,port.scrollLeft);
        a"#,
    ]);
    assert_eq!(out, json!([300, 312, 12, 300, 0]));
}

#[test]
fn focus_distinguishes_partial_visibility_and_offscreen_content() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>
        main{width:100px;height:100px;overflow:auto}
        article{position:relative;width:400px;height:400px}
        i{position:absolute;left:80px;top:80px;width:32px;height:32px}
        </style><main id="port"><article><i id="target" tabindex="-1"></i></article></main>"#,
        "--script",
        r#"target.focus();
        const a=[port.scrollLeft,port.scrollTop];
        target.blur();target.style.left='180px';target.style.top='180px';target.focus();
        a.concat(port.scrollLeft,port.scrollTop)"#,
    ]);
    assert_eq!(out, json!([0, 12, 146, 146]));
}

#[test]
fn anchoring_preserves_a_visible_block_through_insertions_and_respects_exclusions() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>
      body{margin:0}main{overflow:auto;height:120px;width:200px}
      header{height:60px}aside{height:100px;overflow-anchor:none}
      section{height:90px}footer{height:500px}
      </style><main id="port"><header></header><aside></aside><section id="anchor"></section><footer></footer></main>"#,
        "--script",
        r#"
        port.scrollTop=90;
        const a=[anchor.getBoundingClientRect().top];
        document.querySelector('aside').style.height='150px';
        a.push(port.scrollTop,anchor.getBoundingClientRect().top);
        port.style.overflowAnchor='none';
        document.querySelector('header').style.height='100px';
        a.push(port.scrollTop,anchor.getBoundingClientRect().top,getComputedStyle(port).overflowAnchor);
        a"#,
    ]);
    assert_eq!(out, json!([70, 140, 70, 140, 110, "none"]));
}

#[test]
fn viewport_anchoring_starts_after_scrolling_and_refreshes_after_explicit_moves() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>
        body{margin:0;height:4000px}div{height:150px}
      </style><div id="one"></div><div></div><div id="three"></div><div></div>"#,
        "--script",
        r#"
        const a=[scrollY];
        one.style.height='180px';a.push(scrollY);
        scrollTo(0,230);
        one.style.height='240px';a.push(scrollY);
        scrollTo(0,580);
        three.style.height='340px';a.push(scrollY);
        document.body.style.height='auto';three.style.height='10px';a.push(scrollY);
        a"#,
    ]);
    assert_eq!(out, json!([0, 0, 290, 770, 0]));
}

#[test]
fn anchoring_does_not_counteract_anchor_style_edits_or_zero_scroll() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>
      main{overflow:auto;height:125px;width:200px}section{height:135px}aside{height:500px}
      </style><main id="port"><section id="before"></section><section id="visible"></section><aside></aside></main>"#,
        "--script",
        r#"
      port.scrollTop=150;
      visible.style.marginTop='20px';before.style.height='160px';
      const a=[port.scrollTop];port.scrollTop=0;
      before.style.height='230px';a.push(port.scrollTop);
      port.scrollTop=300;port.replaceChildren();a.push(port.scrollTop);a"#,
    ]);
    assert_eq!(out, json!([150, 0, 0]));
}

#[test]
fn focus_priority_and_flow_changes_affect_anchor_selection() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>
      #port{overflow:auto;position:relative;width:400px;height:180px}div{height:60px}footer{height:800px}
      </style><main id="port"><div id="header"></div><div></div><div id="grow"></div><div id="focusme" tabindex="-1"></div><footer></footer></main>"#,
        "--script",
        r#"port.scrollTop=80;focusme.focus({preventScroll:true});
      const a=[focusme.getBoundingClientRect().top];grow.style.height='210px';
      a.push(focusme.getBoundingClientRect().top,port.scrollTop);
      header.style.position='absolute';a.push(port.scrollTop);
      a"#,
    ]);
    assert_eq!(out, json!([108, 108, 230, 230]));
}

#[test]
fn anchoring_prefers_a_partially_visible_block_then_the_anonymous_line() {
    for (gap, expected) in [
        ("", json!([140, 50])),
        (
            "aside:first-child{height:100px;margin-bottom:80px}",
            json!([190, 0]),
        ),
    ] {
        let html=r#"<!doctype html><style>body{margin:0;height:3000px}main{line-height:50px}aside{height:180px}GAP</style><main><aside></aside><span id="word">target</span><aside></aside></main>"#.replace("GAP",gap);
        let out = json(&[
            "eval",
            "--html",
            &html,
            "--script",
            r#"scrollTo(0,140);const old=word.getBoundingClientRect().top;word.before('new',document.createElement('br'));[scrollY,word.getBoundingClientRect().top-old]"#,
        ]);
        assert_eq!(out, expected, "{gap}");
    }
}

#[test]
fn inline_exclusion_applies_to_nested_glyph_runs() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>
        body{margin:0;height:3000px}header{height:100px}
        span{overflow-anchor:none}
        </style><header id="above"></header><span><b>ignored</b></span>"#,
        "--script",
        r#"scrollTo(0,70);above.style.height='160px';scrollY"#,
    ]);
    assert_eq!(out, json!(70));
}

#[test]
fn grid_resolved_values_use_actual_tracks_and_remain_live() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>
        main{display:grid;width:310px;column-gap:10px;grid-template-columns:[start] 1fr [mid] 2fr [end];grid-auto-rows:35px}
        section{grid-column:2;grid-row:2}
        </style><main id="grid"><section></section></main><aside></aside>"#,
        "--script",
        r#"
          const style=getComputedStyle(grid);
          const out=[style.gridTemplateColumns,style.gridTemplateRows];
          document.querySelector('aside').style.height='45px';
          out.push(style.getPropertyValue('grid-template-columns'));
          grid.style.width='610px';
          out.push(style.gridTemplateColumns);
          grid.style.gridTemplateColumns='repeat(2, 1fr)';
          out.push(style.gridTemplateColumns,grid.style.gridTemplateColumns);
          grid.style.display='block';out.push(style.gridTemplateColumns);
          out"#,
    ]);
    assert_eq!(
        out,
        json!([
            "[start] 100px [mid] 200px [end]",
            "35px 35px",
            "[start] 100px [mid] 200px [end]",
            "[start] 200px [mid] 400px [end]",
            "300px 300px",
            "repeat(2, 1fr)",
            "repeat(2, 1fr)"
        ])
    );
}

#[test]
fn named_anchors_position_and_size_boxes_within_their_containing_block() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>
      body{margin:0}
      main{position:relative;margin:20px;border:5px solid;width:400px;height:250px}
      button{display:block;anchor-name:--button;position:absolute;left:30px;top:40px;width:120px;height:60px;box-sizing:border-box}
      aside{position:absolute;position-anchor:--button;left:anchor(center);top:anchor(bottom);
            width:anchor-size(width);height:anchor-size(height)}
      footer{position:absolute;right:anchor(--button left);bottom:anchor(--button top);width:10px;height:20px}
      </style><main><button id="target">trigger</button><aside id="tip"></aside><footer id="above"></footer></main>"#,
        "--script",
        r#"const box=e=>{const r=e.getBoundingClientRect();return [r.x,r.y,r.width,r.height]};
        const a=[box(tip),box(above)];target.style.left="60px";target.style.width="140px";a.push(box(tip));a"#,
    ]);
    assert_eq!(
        out,
        json!([[115, 125, 120, 60], [45, 45, 10, 20], [155, 125, 140, 60]])
    );
}

#[test]
fn anchor_selection_honors_scope_order_and_fallbacks() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>
      body{margin:0}article{anchor-scope:--spot;position:relative;height:150px;width:400px}
      i{display:block;anchor-name:--spot;height:40px;width:80px}
      aside{position:absolute;left:anchor(--spot right, 15px);top:anchor(--spot bottom, 30px);
            width:anchor-size(--spot width, 50px);height:25px}
      </style><article><i></i><aside id="first"></aside></article>
      <article><aside id="second"></aside><i id="late" style="width:180px"></i></article>
      <aside id="outside"></aside>"#,
        "--script",
        r#"const box=e=>[e.offsetLeft,e.offsetTop,e.offsetWidth];const a=[box(first),box(second),box(outside)];
        late.remove();a.push(box(second));a"#,
    ]);
    assert_eq!(
        out,
        json!([[80, 40, 80], [180, 40, 180], [15, 30, 50], [15, 30, 50]])
    );
}

#[test]
fn position_area_aligns_outside_an_anchor() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>
      body{margin:0}
      section{position:absolute;left:60px;top:45px;width:80px;height:40px;anchor-name:--box}
      aside{position:absolute;position-anchor:--box;position-area:bottom center;width:30px;height:20px}
      </style><section></section><aside id="tip"></aside>"#,
        "--script",
        r#"const a=[tip.offsetLeft,tip.offsetTop];tip.style.positionArea='top right';a.concat(tip.offsetLeft,tip.offsetTop)"#,
    ]);
    assert_eq!(out, json!([85, 85, 140, 25]));
}

#[test]
fn anchored_boxes_use_fitting_area_or_flip_options() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>
        main{position:relative;width:260px;height:180px}
        i{position:absolute;left:90px;top:140px;width:60px;height:30px;anchor-name:--trigger}
        aside{position:absolute;position-anchor:--trigger;position-area:bottom center;
              position-try-fallbacks:flip-block;width:40px;height:50px}
        </style><main><i></i><aside id="menu"></aside></main>"#,
        "--script",
        r#"const a=[menu.offsetLeft,menu.offsetTop];
        menu.style.positionTryFallbacks="top right";a.concat(menu.offsetLeft,menu.offsetTop)"#,
    ]);
    assert_eq!(out, json!([100, 90, 150, 90]));
}

#[test]
fn initial_child_location_is_blank_and_stable_before_navigation_commits() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html><body>",
        "--script",
        r#"
      const f=document.createElement("iframe");f.srcdoc="<p>child</p>";
      document.body.append(f);const w=f.contentWindow,l=w.location;
      const a=[l.href,l===w.location,String(l)];
      new Promise(resolve=>f.onload=()=>resolve(a.concat(w.location.href,l.href)))"#,
    ]);
    assert_eq!(
        out,
        json!([
            "about:blank",
            true,
            "about:blank",
            "about:srcdoc",
            "about:blank"
        ])
    );
}

#[test]
fn live_range_endpoints_and_mutation_records_survive_large_appends() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html><main id='host'><i></i><i></i></main>",
        "--script",
        r#"
      const r=document.createRange();r.setStart(host,1);r.setEnd(host,2);
      const observer=new MutationObserver(()=>{});observer.observe(host,{childList:true});
      for(let i=0;i<1024;i++)host.appendChild(document.createElement("p"));
      const records=observer.takeRecords();
      const a=[r.startOffset,r.endOffset,records.length,records[0].previousSibling===host.children[1]];
      const fragment=document.createDocumentFragment();fragment.append("x",document.createElement("b"));
      host.insertBefore(fragment,host.children[1]);a.push(r.startOffset,r.endOffset,fragment.childNodes.length);
      host.firstChild.remove();a.push(r.startOffset,r.endOffset);
      const b=observer.takeRecords();a.concat(b.length,b[0].addedNodes.length,b[1].removedNodes.length)
      "#,
    ]);
    assert_eq!(out, json!([1, 2, 1024, true, 1, 4, 0, 0, 3, 2, 2, 1]));
}

#[test]
fn shadow_tree_custom_elements_upgrade_connect_and_disconnect_in_tree_order() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html><main id='host'><x-chip id='light'></x-chip></main>",
        "--script",
        r#"
        const host=document.getElementById("host");
        const shadow=host.attachShadow({mode:"closed"});
        shadow.innerHTML='<x-chip id="shadow"></x-chip>';
        const a=[];
        customElements.define('x-chip',class extends HTMLElement{
            connectedCallback(){a.push('+'+this.id)}
            disconnectedCallback(){a.push('-'+this.id)}
        });
        host.remove();document.body.appendChild(host);
        a"#,
    ]);
    assert_eq!(
        out,
        json!([
            "+shadow", "+light", "-shadow", "-light", "+shadow", "+light"
        ])
    );
}

#[test]
fn gap_rule_shorthands_expand_into_independent_axes_and_edges() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html><section id='grid'></section>",
        "--script",
        r#"const s=grid.style;
        s.rule='4px solid rgb(10, 20, 30)';
        s.ruleInset='2px 3px / 5px overlap-join';
        s.ruleBreak='intersection';s.ruleOverlap='column-over-row';s.ruleVisibilityItems='around';
        const g=getComputedStyle(grid);
        const a=[g.rowRuleColor,g.columnRuleWidth,g.rowRuleStyle,g.columnRuleBreak,
                 g.rowRuleVisibilityItems,g.ruleOverlap,s.rowRuleInsetCapEnd,
                 s.columnRuleInsetJunctionStart,s.rowRuleInsetJunctionEnd];
        s.rowRuleWidth="10px";s.rowRuleWidth="-1px";a.concat(g.columnRuleWidth,g.rowRuleWidth,s.ruleWidth)"#,
    ]);
    assert_eq!(
        out,
        json!([
            "rgb(10, 20, 30)",
            "4px",
            "solid",
            "intersection",
            "around",
            "column-over-row",
            "3px",
            "5px",
            "overlap-join",
            "4px",
            "10px",
            ""
        ])
    );
}

#[test]
fn repeating_gap_declarations_keep_their_patterns_and_ignore_invalid_edits() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html><main id='grid'></main>",
        "--script",
        r#"const s=grid.style;
        s.rule='3px solid red, repeat(auto, 7px double blue, 1px solid green), 5px dotted pink';
        const a=[s.columnRuleColor,s.rowRuleStyle,s.rowRuleWidth];
        s.columnRuleColor='repeat(auto, red), repeat(auto, green)';
        s.rowRuleWidth='repeat(0, 2px)';
        a.push(s.columnRuleColor,s.rowRuleWidth);
        s.ruleInsetStart='8px';s.rowRuleInsetEnd='4px';
        a.concat(s.columnRuleInsetJunctionStart,s.rowRuleInsetCapStart,s.rowRuleInsetJunctionEnd)"#,
    ]);
    assert_eq!(
        out,
        json!([
            "red, repeat(auto, blue, green), pink",
            "solid, repeat(auto, double, solid), dotted",
            "3px, repeat(auto, 7px, 1px), 5px",
            "red, repeat(auto, blue, green), pink",
            "3px, repeat(auto, 7px, 1px), 5px",
            "8px",
            "8px",
            "4px"
        ])
    );
}

#[test]
fn scoped_registries_isolate_names_promises_constructors_and_parser_upgrades() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html><main id='one'></main><section id='two'></section>",
        "--script",
        r#"
      const a=new CustomElementRegistry(), b=new CustomElementRegistry();
      const ra=one.attachShadow({mode:"open",customElementRegistry:a});
      const rb=two.attachShadow({mode:"open",customElementRegistry:b});
      const pending=a.whenDefined("x-view");
      class Global extends HTMLElement{} class Local extends HTMLElement{}
      class Other extends HTMLElement{}
      customElements.define("x-view",Global);
      ra.innerHTML="<x-view></x-view>";
      a.define("x-view",Local); b.define("x-view",Other);
      rb.innerHTML="<x-view></x-view>";
      const created=document.createElement("x-view",{customElementRegistry:a});
      const direct=(()=>{try{new Local();return false}catch(e){return e instanceof TypeError}})();
      pending.then(cls=>[
          document.customElementRegistry===customElements,ra.customElementRegistry===a,
          ra.firstChild instanceof Local,rb.firstChild instanceof Other,
          created instanceof Local,created.customElementRegistry===a,
          document.createElement("x-view") instanceof Global,cls===Local,
          a.getName(Local),a.getName(Other),b.get("x-view")===Other,direct
      ])"#,
    ]);
    assert_eq!(
        out,
        json!([
            true, true, true, true, true, true, true, true, "x-view", null, true, true
        ])
    );
}

#[test]
fn explicit_null_registry_stays_unset_until_initialized() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html><section></section>",
        "--script",
        r#"
      const reg=new CustomElementRegistry();
      const root=document.querySelector("section").attachShadow({mode:"open",customElementRegistry:null});
      root.innerHTML="<div><x-tile></x-tile></div>";
      const tile=root.querySelector('x-tile');
      class Card extends HTMLElement{}
      reg.define('x-tile',Card);
      const a=[root.customElementRegistry,tile.customElementRegistry,tile instanceof Card];
      reg.initialize(root);customElements.initialize(tile);
      const other=document.createElementNS("http://www.w3.org/1999/xhtml","x-tile",{customElementRegistry:reg});
      const cloned=tile.cloneNode(true);
      a.concat(root.customElementRegistry===reg,tile.customElementRegistry===reg,
          tile instanceof Card,other instanceof Card,cloned instanceof Card,
          cloned.customElementRegistry===reg)"#,
    ]);
    assert_eq!(
        out,
        json!([null, null, false, true, true, true, true, true, true])
    );
}

#[test]
fn scoped_and_global_registration_can_share_a_constructor() {
    let out = json(&[
        "eval",
        "--html",
        "<body>",
        "--script",
        r#"
       const reg=new CustomElementRegistry();class Both extends HTMLElement{}
       reg.define('x-inner',Both);customElements.define('x-outer',Both);
       const x=document.createElement('x-inner',{customElementRegistry:reg});
       let duplicate;
       try {reg.define("x-two",Both)}catch(e){duplicate=e.name}
       [x.localName,new Both().localName,x instanceof Both,reg.getName(Both),duplicate]"#,
    ]);
    assert_eq!(
        out,
        json!(["x-inner", "x-outer", true, "x-inner", "NotSupportedError"])
    );
}

#[test]
fn declarative_roots_use_real_slots_and_allow_one_matching_attach() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html>
      <div id="host"><template shadowrootmode="open" shadowrootdelegatesfocus shadowrootclonable shadowrootserializable><slot></slot></template><b>label</b></div>"#,
        "--script",
        r#"
        const h=document.getElementById('host'),s=h.shadowRoot;
        const c=h.cloneNode(true),r=c.shadowRoot;
        const out=[s.mode,s.delegatesFocus,h.children.length,h.firstChild.assignedSlot===s.firstChild,
                   r!==s,r.host===c,r.firstChild.localName,h.innerHTML,h.getHTML({serializableShadowRoots:true})];
        try {h.attachShadow({mode:'closed'})}catch(e){out.push(e.name)}
        out.push(h.attachShadow({mode:'open'})===s,s.childNodes.length);
        try {h.attachShadow({mode:'open'})}catch(e){out.push(e.name)}
        out"#,
    ]);
    assert_eq!(
        out,
        json!([
            "open",
            true,
            1,
            true,
            true,
            true,
            "slot",
            "<b>label</b>",
            "<template shadowrootmode=\"open\" shadowrootdelegatesfocus=\"\" shadowrootserializable=\"\" shadowrootclonable=\"\"><slot></slot></template><b>label</b>",
            "NotSupportedError",
            true,
            0,
            "NotSupportedError"
        ])
    );
}

#[test]
fn explicit_markup_parsing_enables_declarative_roots_and_deferred_registries() {
    let out = json(&[
        "eval",
        "--html",
        "<body>",
        "--script",
        r#"
        const div=document.createElement('div');
        const html='<main><template shadowrootmode="open" shadowrootcustomelementregistry><x-msg></x-msg></template></main>';
        div.innerHTML=html;
        const a=[div.firstChild.shadowRoot,div.firstChild.firstChild.localName];
        div.setHTMLUnsafe(html);
        const s=div.firstChild.shadowRoot,x=s.firstChild;
        a.push(s.customElementRegistry,x.customElementRegistry);
        const reg=new CustomElementRegistry();class Msg extends HTMLElement{}
        reg.define('x-msg',Msg);reg.initialize(s);
        a.push(x instanceof Msg,x.customElementRegistry===reg);
        const doc=Document.parseHTMLUnsafe(html);
        a.push(doc.querySelector('main').shadowRoot.firstChild.localName);
        a.push(new DOMParser().parseFromString(html,'text/html').querySelector('main').shadowRoot);
        a"#,
    ]);
    assert_eq!(
        out,
        json!([null, "template", null, null, true, true, "x-msg", null])
    );
}

#[test]
fn disabled_shadow_features_are_enforced_in_scoped_definitions() {
    let out = json(&[
        "eval",
        "--html",
        "<body>",
        "--script",
        r#"
      const registry=new CustomElementRegistry();
      registry.define('x-plain',class extends HTMLElement{static disabledFeatures=['shadow']});
      const x=document.createElement('x-plain',{customElementRegistry:registry});
      try{x.attachShadow({mode:'open'});'unexpected'}catch(e){e.name}"#,
    ]);
    assert_eq!(out, json!("NotSupportedError"));
}

#[test]
fn manual_slot_assignment_moves_and_deduplicates_light_children() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html>
      <div id="host"><template shadowrootmode="open" shadowrootslotassignment="manual" shadowrootserializable><slot></slot><slot></slot></template><i>A</i><i>B</i></div>"#,
        "--script",
        r#"
        const h=document.getElementById('host'),s=h.shadowRoot,[first,second]=s.querySelectorAll('slot'),[a,b]=h.children;
        const result=[s.slotAssignment,first.assignedNodes().length];
        first.assign(b,a,b);result.push(first.assignedNodes().map(n=>n.textContent).join(''));
        second.assign(a);result.push(first.assignedNodes().length,a.assignedSlot===second);
        a.remove();result.push(second.assignedNodes().length);
        result.concat(h.getHTML({serializableShadowRoots:true}).includes('shadowrootslotassignment="manual"'))"#,
    ]);
    assert_eq!(out, json!(["manual", 0, "BA", 1, true, 0, true]));
}

#[test]
fn shadow_content_serialization_requires_opt_in_and_parsed_scripts_stay_inert() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html><section id='e'></section>",
        "--script",
        r#"
        const root=e.attachShadow({mode:"closed"});root.innerHTML='<p>private</p>';
        const h=document.createElement("main");window.probe=0;
        h.setHTMLUnsafe('<script>probe=17<\/script><p>b</p>');document.body.append(h);
        let refused=false;try{h.setHTMLUnsafe('bad',{sanitizer:{}})}catch(err){refused=err instanceof TypeError}
        [probe,e.innerHTML,e.getHTML(),e.getHTML({serializableShadowRoots:true}),
           e.getHTML({shadowRoots:[root]}),e.shadowRoot,refused]"#,
    ]);
    assert_eq!(
        out,
        json!([
            0,
            "",
            "",
            "",
            "<template shadowrootmode=\"closed\"><p>private</p></template>",
            null,
            true
        ])
    );
}

#[test]
fn aspect_ratios_use_the_correct_box_constraints_and_intrinsic_dimensions() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html>
<style>body{margin:0}main{width:400px}div{background:green;aspect-ratio:2/1;box-sizing:border-box}</style>
<main>
<div style="width:100px;padding-left:50px">
</div>
<div style="width:100px;padding-left:50px;aspect-ratio:auto 1/1">
</div>
<div style="width:100px">
<section style="height:100px">
</section>
</div>
<div style="width:100px;min-height:0">
<section style="height:100px">
</section>
</div>
<div style="width:100px;overflow:hidden">
<section style="height:100px">
</section>
</div>
<div style="height:100px;aspect-ratio:1/2">
<section style="width:100px">
</section>
</div>
<div style="width:100px;aspect-ratio:0/1">
</div>
<div style="width:100px;aspect-ratio:1/0">
</div>
<div style="width:100px;aspect-ratio:1/1;max-height:40px">
</div>
<canvas width="200" height="100" style="width:100px;height:auto">
</canvas>
<canvas width="200" height="100" style="width:100px;height:auto;aspect-ratio:1">
</canvas>
<canvas width="200" height="100" style="width:100px;height:auto;aspect-ratio:auto 1">
</canvas>
</main>"#,
        "--script",
        r#"Array.from(document.querySelector('main').children,e=>[e.offsetWidth,e.offsetHeight])"#,
    ]);
    assert_eq!(
        out,
        json!([
            [100, 50],
            [100, 50],
            [100, 100],
            [100, 50],
            [100, 50],
            [100, 100],
            [100, 0],
            [100, 0],
            [100, 40],
            [100, 50],
            [100, 100],
            [100, 50]
        ])
    );
}

#[test]
fn contained_and_intrinsically_sized_canvases_use_the_author_ratio() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>
       canvas{aspect-ratio:1;height:auto}
       div{width:100px;aspect-ratio:2}
       </style><canvas width=50 height=25 style="width:auto"></canvas>
       <canvas width=50 height=25 style="width:min-content"></canvas>
       <canvas width=50 height=25 style="width:100px;contain:size"></canvas>
       <div><section style="height:25px;margin-bottom:100px"></section></div>"#,
        "--script",
        r#"Array.from(document.querySelectorAll("canvas,div"),e=>[e.offsetWidth,e.offsetHeight])"#,
    ]);
    assert_eq!(out, json!([[50, 50], [50, 50], [100, 100], [100, 50]]));
}

#[test]
fn lazy_editor_preserves_method_identity_and_ignores_replaced_globals() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html><div contenteditable>alpha</div>",
        "--script",
        r#"const method=document.execCommand;
        const saved=Object.getOwnPropertyDescriptor(Document.prototype,'designMode');
        window.WeakSet=class{constructor(){throw new Error('page WeakSet used')}};
        window.String=()=>{throw new Error('page String used')};
        const before=document.designMode;document.designMode="ON";
        const other=document.implementation.createHTMLDocument("");
        [before,document.designMode,other.designMode,document.queryCommandSupported('BoLd'),
         document.queryCommandSupported('__proto__'),document.queryCommandSupported('constructor'),
         document.execCommand===method,method.name,method.length,
         Object.getOwnPropertyDescriptor(Document.prototype,'designMode').get===saved.get]"#,
    ]);
    assert_eq!(
        out,
        json!([
            "off",
            "on",
            "off",
            true,
            false,
            false,
            true,
            "execCommand",
            1,
            true
        ])
    );
}

#[test]
fn evaluating_commands_uses_page_local_intrinsics_and_awaits_thenables() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><script>
        window.eval=()=>'page evaluator';
        JSON.stringify=()=>'page serializer';
        Promise.resolve=()=>'page resolve';
        window.String=()=>'page string';
        </script>"#,
        "--script",
        r#"
        const name='a "quoted" string\nwith a second line';
        ({then(done){done([eval('4'),JSON.stringify(8),name,345n,undefined])}})
        "#,
    ]);
    assert_eq!(
        out,
        json!([
            "page evaluator",
            "page serializer",
            "a \"quoted\" string\nwith a second line",
            "345",
            null
        ])
    );
}

#[test]
fn projected_rects_origins_and_hit_testing_use_the_same_reference_box() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>
      body{margin:0}main{perspective:400px;perspective-origin:0 0;width:300px;height:280px}
      div{width:120px;height:80px;transform:translateZ(200px);background:blue}
      i{display:block;transform-box:content-box;transform:translate(50%) scale(0.5);
        padding:20px;border:5px solid;width:100px;height:100px}
      </style><main><div></div><i></i></main>"#,
        "--script",
        r#"
        const a=Array.from(document.querySelectorAll('main,div,i'),e=>{
          const s=getComputedStyle(e),r=e.getBoundingClientRect();
          return [r.x,r.y,r.width,r.height,s.transform,s.transformOrigin,s.perspectiveOrigin]
        });
        a.push(document.elementFromPoint(222,64).localName);
        a"#,
    ]);
    assert_eq!(
        out,
        json!([
            [0, 0, 300, 280, "none", "150px 140px", "0px 0px"],
            [
                0,
                0,
                240,
                160,
                "matrix3d(1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 200, 1)",
                "60px 40px",
                "60px 40px"
            ],
            [
                87.5,
                117.5,
                75,
                75,
                "matrix(0.5, 0, 0, 0.5, 75, 0)",
                "75px 75px",
                "75px 75px"
            ],
            "div"
        ])
    );
}

#[test]
fn perspective_w_and_backfaces_limit_hit_testing() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>
      body{margin:0}main{width:140px;height:100px}
      div{width:120px;height:60px;transform-origin:0 0;transform:perspective(100px) rotateY(60deg)}
      </style><main><div id="pane"></div></main>"#,
        "--script",
        r#"
        const r=pane.getBoundingClientRect();const hit=(x,y)=>document.elementFromPoint(x,y)===pane;
        const a=[Math.round(r.width),Math.round(r.height),hit(20,10),hit(20,55)];
        pane.style.transform='rotateY(180deg)';pane.style.transformOrigin='center';
        pane.style.backfaceVisibility='hidden';a.push(hit(30,30));
        pane.style.backfaceVisibility='visible';a.push(hit(30,30));
        pane.style.transform='perspective(100px) translateZ(130px)';a.push(hit(30,30));a"#,
    ]);
    assert_eq!(out, json!([29, 60, true, false, false, true, false]));
}

#[test]
fn backfaces_use_the_accumulated_orientation_in_an_unflattened_group() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>body{margin:0}main,i{display:block;width:80px;height:60px;transform:rotateY(180deg)}
       main{transform-style:preserve-3d}i{backface-visibility:hidden}</style><main id="p"><i id="child"></i></main>"#,
        "--script",
        r#"const hit=()=>document.elementFromPoint(20,25)===child;
      const a=[hit()];p.style.transformStyle="flat";a.push(hit());p.style.transformStyle="preserve-3d";
      p.style.backfaceVisibility="hidden";child.style.backfaceVisibility="visible";a.push(hit());a"#,
    ]);
    assert_eq!(out, json!([true, false, true]));
}

#[test]
fn dialog_cancel_close_and_focus_follow_the_modal_stack() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><button id="start">Open</button><dialog id="box"><form method="dialog"><input id="edit" autofocus><button id="save" value="saved">ok</button></form></dialog>"#,
        "--script",
        r#"const a=[box.closedBy,box.returnValue], active=()=>document.activeElement.id;
        start.focus();box.showModal();a.push(active(),box.open,box.matches(':modal'),box.matches(':open'),box.closedBy);
        start.focus();a.push(active());box.oncancel=e=>e.preventDefault();box.requestClose('bad');a.push(box.open,box.returnValue);
        try{box.show()}catch(e){a.push(e.name)}
        save.click();a.push(box.open,box.returnValue,active(),box.matches(':modal'));
        box.show();a.push(box.matches(':modal'));box.close();a.push(box.returnValue);a"#,
    ]);
    assert_eq!(
        out,
        json!([
            "none",
            "",
            "edit",
            true,
            true,
            true,
            "closerequest",
            "edit",
            true,
            "",
            "InvalidStateError",
            false,
            "saved",
            "start",
            false,
            false,
            "saved"
        ])
    );
}

#[test]
fn popover_invokers_coalesce_events_and_render_in_the_top_layer() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>aside{position:fixed;inset:0;z-index:999}#pop{width:80px;height:80px}</style>
        <aside></aside><button id="go" popovertarget="pop">toggle</button><section id="pop" popover></section>"#,
        "--script",
        r#"const a=[pop.popover,go.popoverTargetElement===pop,go.popoverTargetAction];
        const log=e=>a.push([e.type,e instanceof ToggleEvent,e.isTrusted,e.oldState,e.newState,e.cancelable,e.source===go]);
        pop.onbeforetoggle=log;pop.ontoggle=log;
        go.click();a.push(pop.matches(':popover-open'),document.elementFromPoint(innerWidth/2,innerHeight/2)===pop);
        go.click();a.push(pop.matches(':popover-open'));
        new Promise(resolve=>setTimeout(()=>resolve(a),25))"#,
    ]);
    assert_eq!(
        out,
        json!([
            "auto",
            true,
            "toggle",
            ["beforetoggle", true, true, "closed", "open", true, true],
            true,
            true,
            ["beforetoggle", true, true, "open", "closed", false, true],
            false,
            ["toggle", true, true, "closed", "closed", false, true]
        ])
    );
}

#[test]
fn popover_modes_disconnection_and_cancelled_open() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><main popover id="one"><section popover id="two"></section></main>
        <div popover="manual" id="sticky"></div><div popover id="another"></div><button id="b"></button>"#,
        "--script",
        r#"const one=document.getElementById('one');const on=e=>e.matches(':popover-open'),state=()=>[one,two,sticky,another].map(on);
        b.popoverTargetElement=one;b.click();two.showPopover();sticky.showPopover();const a=[state()];
        another.showPopover();a.push(state());another.popover='manual';a.push(state());
        another.addEventListener("beforetoggle",e=>e.preventDefault(),{once:true});a.push(another.togglePopover(true));
        one.showPopover();one.remove();a.push(on(one));try{one.showPopover()}catch(e){a.push(e.name)}
        another.popover=null;try{another.hidePopover()}catch(e){a.push(e.name)}a"#,
    ]);
    assert_eq!(
        out,
        json!([
            [true, true, true, false],
            [false, false, true, true],
            [false, false, true, false],
            false,
            false,
            "InvalidStateError",
            "NotSupportedError"
        ])
    );
}

#[test]
fn dialog_commands_sources_and_constructor_state() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><button id="launch" commandfor="d" command="SHOW-MODAL"></button>
        <dialog id="d"><button id="finish" command="close" commandfor="d" value="accepted"></button></dialog>"#,
        "--script",
        r#"const a=[launch.command,launch.commandForElement===d], record=e=>a.push([e instanceof CommandEvent,e.command,e.source.id,e.cancelable]);
        d.addEventListener('command',record);launch.click();a.push(d.open);finish.click();a.push(d.open,d.returnValue);
        const t=new ToggleEvent('toggle',{oldState:'x',newState:'y',source:d});
        a.push(t instanceof Event,t.oldState,t.newState,t.source===d,t.isTrusted);a"#,
    ]);
    assert_eq!(
        out,
        json!([
            "show-modal",
            true,
            [true, "show-modal", "launch", true],
            true,
            [true, "close", "finish", true],
            false,
            "accepted",
            true,
            "x",
            "y",
            true,
            false
        ])
    );
}

#[test]
fn backdrops_have_inherited_variables_and_a_separate_viewport_box() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>dialog{--shade:rgb(14, 31, 63);overlay:auto !important}
dialog::backdrop{background:var(--shade);inset:0;position:fixed}
dialog:modal{overlay:none!important;padding:0;border:none}article{width:90px;height:68px}</style>
<dialog id="popup"><article></article></dialog>"#,
        "--script",
        r#"const state=()=>getComputedStyle(popup).overlay;
        const a=[state()]; popup.showModal(); const b=getComputedStyle(popup,'::backdrop');
        a.push(state(),b.overlay,b.backgroundColor,b.position,popup.offsetWidth,popup.offsetHeight,
        popup.getBoundingClientRect().x===(innerWidth-90)/2,popup.getBoundingClientRect().y===(innerHeight-68)/2);
        popup.style.setProperty('--shade','blue');a.push(getComputedStyle(popup,'::backdrop').backgroundColor);
        popup.close();a.push(state());a"#,
    ]);
    assert_eq!(
        out,
        json!([
            "none",
            "auto",
            "none",
            "rgb(14, 31, 63)",
            "fixed",
            90,
            68,
            true,
            true,
            "rgb(0, 0, 255)",
            "none"
        ])
    );
}

#[test]
fn perspective_applies_to_flat_children_not_all_positioned_descendants() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>
        body{margin:0}main,section,div{width:120px;height:90px}main{position:relative;perspective:200px}
        div{transform:translateZ(-200px);position:absolute;left:0;top:0}
        </style><main id="outer"><section id="middle"><div id="panel"></div></section></main>"#,
        "--script",
        r#"const measure=()=>{const r=panel.getBoundingClientRect();return [r.x,r.y,r.width,r.height].map(v=>Math.round(v*10000)/10000)};
        const a=[measure()];middle.style.display="inline";a.push(measure());outer.appendChild(panel);a.push(measure());a"#,
    ]);
    assert_eq!(
        out,
        json!([[0, 0, 120, 90], [0, 0, 120, 90], [30, 22.5, 60, 45]])
    );
}

#[test]
fn pseudo_style_queries_resolve_author_rules_in_place() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>input::placeholder{color:rgb(1, 2, 3)}li::marker{color:green}input::file-selector-button{padding-left:11px}</style>
        <input id="txt" placeholder="Enter"><li id="item">Hello</li><input type="file" id="upload">"#,
        "--script",
        r#"[getComputedStyle(txt,'::placeholder').color,getComputedStyle(item,'::marker').color,getComputedStyle(upload,'::file-selector-button').paddingLeft]"#,
    ]);
    assert_eq!(out, json!(["rgb(1, 2, 3)", "rgb(0, 128, 0)", "11px"]));
}

#[test]
fn template_clones_join_the_document_registry_upon_insertion() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><template id="t"><x-item></x-item></template><main></main>"#,
        "--script",
        r#"const log=[]; customElements.define('x-item',class extends HTMLElement{constructor(){super();log.push('constructed');this.attachShadow({mode:'open'})}connectedCallback(){log.push('connected')}});
        const frag=t.content.cloneNode(true),el=frag.firstElementChild;
        const a=[log.slice(),el.customElementRegistry===null,el.ownerDocument===document];
        document.querySelector('main').attachShadow({mode:'open'}).append(frag);
        a.push(log.slice(),el.customElementRegistry===customElements,!!el.shadowRoot);a"#,
    ]);
    assert_eq!(
        out,
        json!([[], true, false, ["constructed", "connected"], true, true])
    );
}

#[test]
fn internals_are_unique_and_custom_states_invalidate_styles() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>x-light{display:block;color:blue}x-light:state(on){color:red}x-light:state(on) + b{color:green}</style><x-light id="lamp"></x-light><b id="flag">ok</b>"#,
        "--script",
        r#"customElements.define("x-light",class extends HTMLElement{
        constructor(){super();this.info=this.attachInternals();this.attachShadow({mode:"closed"})}
        });const i=lamp.info,s=i.states;
        const a=[i instanceof ElementInternals,s instanceof CustomStateSet,s===i.states,!!i.shadowRoot,lamp.shadowRoot===null];
        const check=()=>[lamp.matches(':state(on)'),getComputedStyle(lamp).color,getComputedStyle(flag).color];
        a.push(check());s.add("on");s.add("on");a.push(s.size,check());s.delete('on');a.push(check());
        i.ariaLabel="Task";a.push(i.ariaLabel,lamp.hasAttribute("aria-label"));
        for(const fn of [()=>lamp.attachInternals(),()=>document.body.attachInternals(),()=>i.setFormValue("x")]){try{fn()}catch(e){a.push(e.name)}}a"#,
    ]);
    assert_eq!(
        out,
        json!([
            true,
            true,
            true,
            true,
            true,
            [false, "rgb(0, 0, 255)", "rgb(0, 0, 0)"],
            1,
            [true, "rgb(255, 0, 0)", "rgb(0, 128, 0)"],
            [false, "rgb(0, 0, 255)", "rgb(0, 0, 0)"],
            "Task",
            false,
            "NotSupportedError",
            "NotSupportedError",
            "NotSupportedError"
        ])
    );
}

#[test]
fn form_associated_custom_element_participates_in_submission_and_validation() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><form id="f"><label for="amount">Qty</label><x-amount name="qty" id="amount"></x-amount></form>"#,
        "--script",
        r#"const log=[];customElements.define("x-amount",class extends HTMLElement{
        static get formAssociated(){return true}
        constructor(){super();this.info=this.attachInternals()}
        formDisabledCallback(value){log.push(value)}
        formResetCallback(){log.push("reset");this.info.setFormValue("1")}
        });
        const i=amount.info,data=()=>Array.from(new FormData(f));
        const a=[i.form===f,i.labels.length,f.elements.length,i.willValidate,i.validity.valid];i.setFormValue("5");a.push(data());
        const m=new FormData();m.append('x','7');m.append('x','9');i.setFormValue(m);m.delete('x');a.push(data());
        i.setValidity({rangeOverflow:true},"too high");a.push(i.validationMessage,i.validity.rangeOverflow,f.checkValidity());
        amount.setAttribute("disabled","");a.push(i.willValidate,data(),f.checkValidity()); amount.removeAttribute("disabled");
        i.setValidity({});f.reset();a.push(data(),log.slice(),i.validity.valid);
        i.setFormValue(null);a.push(data());a"#,
    ]);
    assert_eq!(
        out,
        json!([
            true,
            1,
            1,
            true,
            true,
            [["qty", "5"]],
            [["x", "7"], ["x", "9"]],
            "too high",
            true,
            false,
            false,
            [],
            true,
            [["qty", "1"]],
            [true, false, "reset"],
            true,
            []
        ])
    );
}

#[test]
fn contiguous_and_streaming_html_have_identical_trees_errors_and_script_stops() {
    use catpaw_dom::{Dom, HtmlParseOptions, HtmlStream, to_html};
    use std::{cell::RefCell, rc::Rc};
    fn parse(chunks: &[&str]) -> (String, Vec<String>, Vec<(u64, String)>) {
        let dom = Rc::new(RefCell::new(Dom::new()));
        let parser = HtmlStream::new(dom.clone(), &HtmlParseOptions::default());
        let mut stops = Vec::new();
        for chunk in chunks {
            parser.push(chunk);
            while let Some(script) = parser.pump() {
                stops.push((parser.current_line(), dom.borrow().text_content(script)));
            }
        }
        parser.finish();
        let d = dom.borrow();
        (
            to_html(&d, d.document(), true),
            parser
                .take_errors()
                .into_iter()
                .map(|s| s.into_owned())
                .collect(),
            stops,
        )
    }
    for input in [
        "<!doctype html><title>A &amp; B</title><p>Hi <b class='small'>there</b></p>",
        "<p id='a' id='b'>X</p><input type=text><P A='&apos;' title=\"q>r\">&lt;</P>",
        "<svg viewBox='0 0 12 12'><path d='a'/><foreignObject><div>Hi</div></foreignObject></svg>",
        "<x-foo a='a' b=\"\" c='c' d='e' e='f' f='g' g='i' h='i' i='j'>x</x-foo>",
        "<table><tr><td><p>0</p><td>1</table><textarea><b>Text</b></textarea>",
        "<main data-label='色😀'>a\r\n<!--<div>--><script>if(1<2) x='</p>'</script>\n<script type='module'>go()</script></main>",
        "<p hidden></p><div\tclass='foo'>a\nb</div><template><section></section></template><unfinished",
    ] {
        let chars: Vec<_> = input
            .char_indices()
            .map(|(i, c)| &input[i..i + c.len_utf8()])
            .collect();
        let slow = parse(&chars);
        assert_eq!(parse(&[input]), slow, "whole input {input}");
        for (index, _) in input.char_indices() {
            assert_eq!(
                parse(&[&input[..index], &input[index..]]),
                slow,
                "input {input} at {index}"
            );
        }
    }
}

#[test]
fn file_reader_progress_abort_and_restart_are_independent() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html>"#,
        "--script",
        r#"new Promise(resolve=>{
        const events=[],r=new FileReader();r.abort();events.push(r.readyState);
        for(const key of ["loadstart","progress","abort","load","loadend"])r.addEventListener(key,e=>events.push([key,r.readyState,r.result instanceof ArrayBuffer]));
        r.addEventListener("loadstart",()=>r.abort(),{once:true});
        r.onabort=()=>r.readAsArrayBuffer(new Blob([new Uint8Array([65,255])]));
        r.onloadend=()=>resolve([...events,r.result===r.result,...new Uint8Array(r.result)]);
        r.readAsText(new Blob(["discard"]));})"#,
    ]);
    assert_eq!(
        out,
        json!([
            0,
            ["loadstart", 1, false],
            ["abort", 2, false],
            ["loadstart", 1, false],
            ["progress", 1, false],
            ["load", 2, true],
            ["loadend", 2, true],
            true,
            65,
            255
        ])
    );
}

#[test]
fn blob_slices_and_file_reader_respect_encoding_and_dictionary_order() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html>"#,
        "--script",
        r#"(async()=>{
        const keys=[]; const b=new Blob(["abcdefg"],{get type(){keys.push("type");return "TEXT/PLAIN"},get endings(){keys.push("endings");return "transparent"}});
        const r=new FileReader(), by=new Blob([new Uint8Array([128])],{type:'text/plain;charset=windows-1252'});
        const read=encoding=>new Promise(ok=>{r.onload=()=>ok(r.result);r.readAsText(by,encoding)});
        const bom=new Blob([new Uint8Array([239,187,191,65])]);
        return [keys,b.type,await b.slice(-6,-2).text(),await b.slice(2.5,5.5).text(),await b.slice(-Infinity,Infinity).text(),await bom.text(),await read(),await read("bad"),await read("utf-8")];
        })()"#,
    ]);
    assert_eq!(
        out,
        json!([
            ["endings", "type"],
            "text/plain",
            "bcde",
            "cdef",
            "abcdefg",
            "A",
            "€",
            "€",
            "�"
        ])
    );
}

#[test]
fn empty_blob_and_binary_reads_observe_loading_until_load() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html>"#,
        "--script",
        r#"new Promise(resolve=>{const r=new FileReader(),a=[];
        r.onloadstart=()=>a.push(["start",r.readyState,r.result]);r.onprogress=e=>a.push(["progress",r.readyState,r.result]);
        r.onload=()=>a.push(["load",r.readyState,r.result]);r.onloadend=()=>resolve([...a,typeof FileReaderSync]);
        r.readAsBinaryString(new Blob());})"#,
    ]);
    assert_eq!(
        out,
        json!([["start", 1, null], ["load", 2, ""], "undefined"])
    );
}

#[test]
fn blob_text_stream_decodes_bom_and_ignores_empty_chunks() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html>"#,
        "--script",
        r#"(async()=>{const b=new Blob([new Uint8Array([239,187,191,226]),new Uint8Array([130,172])," book"]);const r=b.textStream().getReader();let s="";for(;;){const part=await r.read();if(part.done)break;s+=part.value}return [s,(await new Blob().textStream().getReader().read()).done]})()"#,
    ]);
    assert_eq!(out, json!(["€ book", true]));
}

#[test]
fn blob_fetch_and_xhr_capture_the_resource_before_revocation() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html>"#,
        "--script",
        r#"(async()=>{
        const url=URL.createObjectURL(new Blob(['retained'],{type:'text/plain'}));
        const r=new Request(url+'#section'),x=new XMLHttpRequest();
        x.open("GET",url+'#text');
        const response=new Promise(ok=>{x.onload=()=>ok(x.responseText);x.onerror=()=>ok("error")});
        URL.revokeObjectURL(url);x.send();
        const a=[await (await fetch(r.clone())).text(), await response];
        try{await fetch(url)}catch(e){a.push(e.name)}
        const url2=URL.createObjectURL(new Blob(["no post"]));
        x.open("POST",url2);
        a.push(await new Promise(ok=>{x.onerror=()=>ok(x.status);x.onload=()=>ok(x.status);x.send()}));
        return a;
        })()"#,
    ]);
    assert_eq!(out, json!(["retained", "retained", "TypeError", 0]));
}

#[test]
fn canvas_dirty_rectangles_clip_and_reverse_without_displacing_pixels() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><canvas width=6 height=3 id="tile"></canvas>"#,
        "--script",
        r#"const x=tile.getContext("2d");const data=x.createImageData(4,2);
        for(let i=0;i<8;i++){data.data[i*4]=i+1;data.data[i*4+3]=255}
        x.putImageData(data,1,1,3,2,-2,-1);x.putImageData(data,1,0,-2,0,3,1);
        const a=Array.from(x.getImageData(0,0,6,3).data).filter((_,i)=>i%4===0);
        a.push(...x.getImageData(7,0,1,1).data);a"#,
    ]);
    assert_eq!(
        out,
        json!([
            0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 6, 7, 0, 0, 0, 0, 0, 0
        ])
    );
}

#[test]
fn pixel_apis_enforce_ranges_and_path_edges_are_inclusive() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><canvas width=10 height=10 id="tile"></canvas>"#,
        "--script",
        r#"const ctx=tile.getContext('2d'),a=[];
        for(const f of [()=>ctx.createImageData(Infinity,2),()=>ctx.getImageData(1,NaN,3,2),()=>ctx.putImageData(ctx.createImageData(2,2),0,0,0,0,2,2**32),()=>new ImageData(new Uint8ClampedArray(4),0),()=>new ImageData(new Uint8Array(4),1)]){
        try{f();a.push(false)}catch(e){a.push(e.name)}}
        ctx.rect(2,1,6,7);ctx.roundRect(0,0,1,1,[-Infinity]);a.push(ctx.isPointInPath(8,1),ctx.isPointInPath(8,8),ctx.isPointInPath(8.01,5));
        ctx.lineCap="round";ctx.lineWidth=8;ctx.strokeRect(5,5,0,0);a.push(ctx.getImageData(5,5,1,1).data[3]);a"#,
    ]);
    assert_eq!(
        out,
        json!([
            "TypeError",
            "TypeError",
            "TypeError",
            "IndexSizeError",
            "TypeError",
            true,
            true,
            false,
            0
        ])
    );
}

#[test]
fn canvas_typography_state_is_saved_and_invalid_values_are_ignored() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><canvas id="paper" style="font-size:40px"></canvas>"#,
        "--script",
        r#"const c=paper.getContext("2d"); const state=()=>[c.fontKerning,c.fontStretch,c.fontVariantCaps,c.textRendering];
        let a=[state()];c.font="50% serif";a.push(c.font);c.save();
        c.fontKerning="none";c.fontStretch="expanded";c.textRendering="optimizeSpeed";c.fontVariantCaps="small-caps";
        c.fontKerning="AUTO";c.fontStretch="wide";a.push(state());c.restore();a.push(state());
        c.font="10px {bogus}";a.push(c.font);a"#,
    ]);
    assert_eq!(
        out,
        json!([
            ["auto", "normal", "normal", "auto"],
            "20px serif",
            ["none", "expanded", "small-caps", "optimizeSpeed"],
            ["auto", "normal", "normal", "auto"],
            "20px serif"
        ])
    );
}

#[test]
fn window_open_selects_named_virtual_contexts_and_closes_only_popups() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><iframe name="Panel"></iframe>"#,
        "--script",
        r#"const f=document.querySelector("iframe"),a=[window.open("","_self")===window,window.open("","_PARENT")===window,window.open("","_top")===window];
        const child=f.contentWindow; a.push(child===open("","Panel"),child.name);
        f.name="Renamed"; a.push(open("","Renamed")===child);
        let w=open("","Viewer"),z=open("","viewer");
        a.push(w!==z,w===open("","Viewer"),w.opener===window,w.name,w.closed,w.length,window.length);
        w.name="Changed";a.push(open("","Changed")===w);
        w.close();a.push(w.closed,open("","Changed")!==w,open("","Hidden","noopener")===null);
        z.close();a"#,
    ]);
    assert_eq!(
        out,
        json!([
            true, true, true, true, "Panel", false, true, true, true, "Viewer", false, 0, 1, true,
            true, true, true
        ])
    );
}

#[test]
fn iframe_inherits_a_name_without_sharing_window_globals() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><body><script>const seen=[];onmessage=e=>seen.push(e.data)</script><iframe name="Panel" srcdoc="&lt;script>parent.postMessage([window.name,open('','_parent')===parent,open('','_top')===top,open('','_SELF')===self],'*')&lt;/script>"></iframe>"#,
        "--script",
        r#"seen"#,
    ]);
    assert_eq!(out, json!([["Panel", true, true, true]]));
}

#[test]
fn popup_resource_policy_prevents_new_windows_but_allows_self() {
    assert_eq!(
        json(&[
            "eval",
            "--block",
            "popup",
            "--html",
            "<p>local</p>",
            "--script",
            "[open('','_blank')===null,open('','_self')===window]"
        ]),
        json!([true, true])
    );
}

#[test]
fn frame_location_retains_its_identity_and_follows_fragment_navigation() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><iframe id="f"></iframe>"#,
        "--script",
        r#"const w=f.contentWindow,l=w.location;let a=[l===w.location,l===f.contentDocument.location,l.href,l!==location];
       l.hash='route';a.push(l.href,l.hash,location.hash);a"#,
    ]);
    assert_eq!(
        out,
        json!([
            true,
            true,
            "about:blank",
            true,
            "about:blank#route",
            "#route",
            ""
        ])
    );
}

#[test]
fn cross_origin_frame_location_does_not_disclose_url_and_rejects_assign() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><iframe sandbox srcdoc="no"></iframe>"#,
        "--script",
        r#"const w=document.querySelector('iframe').contentWindow;
       const a=[];for(const f of [()=>w.location.href,()=>w.location.pathname,()=>w.location.assign("/hidden")]){try{a.push(f())}catch(e){a.push(e.name)}}a"#,
    ]);
    assert_eq!(
        out,
        json!(["SecurityError", "SecurityError", "SecurityError"])
    );
}

#[test]
fn popup_initial_document_and_opener_are_related() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html>"#,
        "--script",
        r#"const popup=open("","fresh");const d=popup.document;
        const a=[d.defaultView===popup,d===popup.document,d.location===popup.location,d.URL,popup.opener===window,popup.parent===popup,popup.top===popup];popup.close();a"#,
    ]);
    assert_eq!(
        out,
        json!([true, true, true, "about:blank", true, true, true])
    );
}

#[test]
fn cross_origin_frame_does_not_expose_location_properties_or_descriptors() {
    let data = json(&[
        "eval",
        "https://host.test/",
        "--html",
        r#"<iframe sandbox srcdoc="hidden"></iframe>"#,
        "--script",
        r#"
      const loc=frames[0].location;
      [()=>loc.assign,()=>loc.reload,()=>loc.anything,()=>Object.getOwnPropertyDescriptor(loc,'hash'),
      ()=>{loc.custom='no'},()=>Object.defineProperty(loc,'example',{value:42})].map(fn=>{
        try{fn();return 'read'}catch(e){return e.name}
      })"#,
    ]);
    assert_eq!(data, json!(vec!["SecurityError"; 6]));
}

#[test]
fn wasm_modules_execute_numeric_exports_and_clone_into_a_fresh_instance() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html>"#,
        "--script",
        r#"(async()=>{
        const bytes=new Uint8Array([0,97,115,109,1,0,0,0,1,6,1,96,1,127,1,127,3,2,1,0,7,7,1,3,105,110,99,0,0,10,9,1,7,0,32,0,65,4,106,11]);
        const {module,instance}=await WebAssembly.instantiate(bytes);
        const other=structuredClone({module,again:module});
        const copy=await WebAssembly.instantiate(other.module);
        const a=[WebAssembly.validate(bytes),WebAssembly.Module.imports(module),WebAssembly.Module.exports(module),
           instance.exports.inc(38),copy.exports.inc(-12),instance.exports.inc.length,
           other.module!==module,other.module===other.again,other.module instanceof WebAssembly.Module,
           Object.getPrototypeOf(instance.exports)===null,Object.isFrozen(instance.exports)];
        bytes[0]=1;a.push(WebAssembly.validate(bytes));
        try{await WebAssembly.compile(bytes)}catch(e){a.push(e instanceof WebAssembly.CompileError)}
        return a})()"#,
    ]);
    assert_eq!(
        out,
        json!([true,[],[{"name":"inc","kind":"function"}],42,-8,1,true,true,true,true,true,false,true])
    );
}

#[test]
fn wasm_modules_are_received_only_in_a_matching_realm() {
    let out = json(&[
        "eval",
        "https://host.test/",
        "--html",
        r#"<!doctype html><body>"#,
        "--script",
        r#"(async()=>{
        const m=await WebAssembly.compile(new Uint8Array([0,97,115,109,1,0,0,0]));
        async function probe(sandbox) {
          const f=document.createElement('iframe');if(sandbox)f.setAttribute('sandbox','allow-scripts');
          f.srcdoc='<script>onmessage=e=>parent.postMessage(e.data.module instanceof WebAssembly.Module,"*");onmessageerror=()=>parent.postMessage("rejected","*")<\/script>';
          return new Promise(resolve=>{window.onmessage=e=>resolve(e.data);
            f.onload=()=>f.contentWindow.postMessage({module:m},"*");document.body.appendChild(f)})
        }
        return [await probe(false),await probe(true)];
      })()"#,
    ]);
    assert_eq!(out, json!([true, "rejected"]));
}

#[test]
fn effective_domains_are_limited_to_the_current_registrable_domain() {
    let out = json(&[
        "eval",
        "https://service.accounts.example.com/",
        "--html",
        "<p>site</p>",
        "--script",
        r#"
      const a=[window.originAgentCluster,document.domain];
      for(const value of ["example.net","com","ccounts.example.com","accounts.example.com","service.accounts.example.com","example.com"]){
        try{document.domain=value;a.push(document.domain)}catch(e){a.push(e.name)}
      }
      a.push(location.hostname,location.origin);a"#,
    ]);
    assert_eq!(
        out,
        json!([
            false,
            "service.accounts.example.com",
            "SecurityError",
            "SecurityError",
            "SecurityError",
            "accounts.example.com",
            "SecurityError",
            "example.com",
            "service.accounts.example.com",
            "https://service.accounts.example.com"
        ])
    );
}

#[test]
fn frame_element_is_visible_only_to_the_matching_principal() {
    let out = json(&[
        "eval",
        "https://example.com/",
        "--html",
        r#"<body><script>
        const seen=[];onmessage=e=>seen.push(e.data)
        </script>
        <iframe id="visible" srcdoc="&lt;script>parent.postMessage(frameElement?.id??null,'*')&lt;/script>"></iframe>
        <iframe sandbox="allow-scripts" id="hidden" srcdoc="&lt;script>parent.postMessage(frameElement?.id??null,'*')&lt;/script>"></iframe>"#,
        "--script",
        "[frameElement,seen]",
    ]);
    assert_eq!(out, json!([null, ["visible", null]]));
}

#[test]
fn css_scope_uses_the_closest_root_and_ignores_limit_subtrees() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style id="sheet">@scope (section) to (.stop) { :scope { --root: yes } i { z-index: 2; } } @scope (.inner) { i { z-index: 4; } }</style><section><i></i><p class="stop"><i></i></p><div class="inner"><i></i></div></section><i></i>"#,
        "--script",
        r#"const r=sheet.sheet.cssRules[0];
       [r instanceof CSSScopeRule,r.start,r.end,r.cssRules.length,...Array.from(document.querySelectorAll("i"),n=>getComputedStyle(n).zIndex)]"#,
    ]);
    assert_eq!(
        out,
        json!([true, "section", ".stop", 2, "2", "auto", "4", "auto"])
    );
}

#[test]
fn implicit_css_scope_moves_with_the_owning_style_element() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><main><section><style id="sheet">@scope { i{z-index:5} }</style><i></i></section><aside><i></i></aside></main>"#,
        "--script",
        r#"const values=()=>Array.from(document.querySelectorAll("i"),n=>getComputedStyle(n).zIndex);
        const a=[values()];document.querySelector("aside").appendChild(sheet);a.push(values());a"#,
    ]);
    assert_eq!(out, json!([["5", "auto"], ["auto", "5"]]));
}

#[test]
fn container_style_query_reacts_to_a_custom_property_change() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>@container style(--mode: night) { #title { z-index: 9 } }</style><main id="m"><b id="title"></b></main>"#,
        "--script",
        r#"const value=()=>getComputedStyle(title).zIndex;const a=[value()];m.style.setProperty("--mode","night");a.push(value());m.style.removeProperty("--mode");a.push(value());a"#,
    ]);
    assert_eq!(out, json!(["auto", "9", "auto"]));
}

#[test]
fn bounded_custom_reactions_leave_ordinary_connections_working() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><body><script>
    let count=0,after=0;
    customElements.define("x-nest",class extends HTMLElement{
      connectedCallback(){if(++count<1000)this.appendChild(document.createElement("x-nest"))}
    });
    document.body.appendChild(document.createElement('x-nest'));
    customElements.define("x-after",class extends HTMLElement{connectedCallback(){after++}});
    document.body.appendChild(document.createElement('x-after'));</script>"#,
        "--script",
        "[count>=10,count<1000,after]",
    ]);
    assert_eq!(out, json!([true, true, 1]));
}

#[test]
fn data_documents_are_opaque_and_sandboxes_disable_scripts_and_inline_handlers() {
    let out = json(&[
        "eval",
        "https://host.test/",
        "--html",
        r#"<!doctype html><body>
      <script>const seen=[];onmessage=e=>seen.push([e.data,e.origin])</script>
      <iframe sandbox srcdoc="&lt;script>parent.postMessage('script','*')&lt;/script>&lt;body onload=&quot;parent.postMessage('event','*')&quot;>"></iframe>
      <iframe sandbox="allow-scripts" srcdoc="&lt;script>parent.postMessage('allowed','*')&lt;/script>"></iframe>
      <iframe src="data:text/html,%3Cscript%3Eparent.postMessage(self.originAgentCluster,'*')%3C%2Fscript%3E"></iframe>"#,
        "--script",
        "[seen,Array.from(document.querySelectorAll('iframe'),f=>f.contentDocument===null)]",
    ]);
    assert_eq!(
        out,
        json!([[["allowed", "null"], [true, "null"]], [true, true, true]])
    );
}

#[test]
fn deep_slot_chains_preserve_outer_priority_for_visible_content() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><div id="host"><span id="target">text</span></div>"#,
        "--script",
        r#"let current=host;
        for(let depth=0;depth<14;depth++){
          const root=current.attachShadow({mode:"open"});
          root.innerHTML='<style>::slotted(span){color:'+(depth===0?'green':'red')+'}</style><div><slot></slot></div>';
          current=root.querySelector("div");
        }
        const color=getComputedStyle(target).color;[color,target.getBoundingClientRect().width>0]"#,
    ]);
    assert_eq!(out, json!(["rgb(0, 128, 0)", true]));
}

#[test]
fn lazy_frames_hold_only_the_latest_request_and_keep_their_window() {
    let out = json(&[
        "eval",
        "https://host.test/",
        "--html",
        r#"<!doctype html><body>
      <script>let events=[];onload=()=>events.push('top')</script>
      <iframe id="f" hidden loading="LAZY" srcdoc="<p>initial</p>"></iframe>"#,
        "--script",
        r#"
      const win=f.contentWindow,values=[f.loading,win.location.href,...events];
      new Promise(resolve=>{f.onload=()=>{values.push(win===f.contentWindow,f.contentDocument.body.textContent);
        if(values.length===5){f.srcdoc="<p>third</p>"} else resolve(values)};
        f.srcdoc="<p>discard</p>";f.srcdoc="<p>second</p>";f.loading="eager";
      })"#,
    ]);
    assert_eq!(
        out,
        json!(["lazy", "about:blank", "top", true, "second", true, "third"])
    );
}

#[test]
fn zero_width_stroke_uses_joins_and_ignores_caps() {
    let out = json(&[
        "eval",
        "--html",
        "<canvas width=40 height=20></canvas>",
        "--script",
        r#"
        const c=document.querySelector("canvas").getContext("2d");c.lineWidth=12;
        c.lineCap="round"; c.strokeRect(20,10,15,0);const a=[c.getImageData(16,10,1,1).data[3]];
        c.lineCap="butt";c.lineJoin="round";c.strokeRect(20,10,15,0);
        a.push(c.getImageData(16,10,1,1).data[3]);a"#,
    ]);
    assert_eq!(out, json!([0, 255]));
}

#[test]
fn reloading_initial_blank_does_not_replace_a_lazy_destination() {
    let out = json(&[
        "eval",
        "https://local.test/",
        "--html",
        r#"<!doctype html><body><iframe id="f" loading="lazy" hidden srcdoc="loaded"></iframe>"#,
        "--script",
        r#"new Promise(resolve=>{
          const a=[];const win=f.contentWindow;f.onload=()=>{
            a.push(win===f.contentWindow,f.contentDocument.body.textContent);
            if(a.length===2)f.removeAttribute("srcdoc");else resolve(a)
          };
          win.location.reload();f.hidden=false;
        })"#,
    ]);
    assert_eq!(out, json!([true, "loaded", true, ""]));
}

#[test]
fn joint_history_routes_back_and_forward_to_the_child_that_changed() {
    let out = json(&[
        "eval",
        "https://demo.test/",
        "--html",
        r#"<!doctype html><body>
      <script>const events=[];onmessage=e=>events.push(e.data)</script>
      <iframe id="f" srcdoc="&lt;script>history.pushState({x:3},'');onpopstate=e=>parent.postMessage(e.state?.x??null,'*')&lt;/script>"></iframe>"#,
        "--script",
        r#"new Promise(ok=>{
        const a=[history.length,history.state];let step=0;
        window.onmessage=e=>{
          a.push(e.data);
          if(++step===1)history.forward();else {f.remove();a.push(history.length);ok(a)}
        };
        history.back();
      })"#,
    ]);
    assert_eq!(out, json!([2, null, null, 3, 1]));
}

#[test]
fn joint_history_replays_two_real_child_documents() {
    let out = json(&[
        "eval",
        "https://demo.test/",
        "--html",
        r#"<!doctype html><body><iframe id="f" src="data:text/html,first"></iframe>"#,
        "--script",
        r#"new Promise(ok=>{
        const a=[history.length],w=f.contentWindow;
        f.onload=()=>{a.push(history.length,w===f.contentWindow);
          if(a.length==3)history.back();else if(a.length==5)history.forward();else ok(a)};
        f.src="data:text/html,second";
      })"#,
    ]);
    assert_eq!(out, json!([1, 2, true, 2, true, 2, true]));
}

#[test]
fn named_form_prefers_current_context_and_popstate_retains_transition() {
    let out = json(&[
        "eval",
        "https://demo.test/",
        "--html",
        r#"<!doctype html><body>
        <script>let result;onmessage=e=>result=e.data</script>
        <iframe name="current" srcdoc="&lt;iframe name='current'>&lt;/iframe>&lt;form target='current' action='data:text/html,%3Cscript%3Eparent.postMessage(42,%22*%22)%3C/script%3E'>&lt;/form>&lt;script>document.forms[0].submit()&lt;/script>"></iframe>"#,
        "--script",
        r#"[result, new PopStateEvent("popstate").hasUAVisualTransition,
          new PopStateEvent("popstate",{hasUAVisualTransition:true}).hasUAVisualTransition]"#,
    ]);
    assert_eq!(out, json!([42, false, true]));
}

#[test]
fn blob_ranges_are_byte_based_and_reject_invalid_or_multiple_intervals() {
    let out = json(&[
        "eval",
        "--html",
        "<p>range",
        "--script",
        r#"(async()=>{
      const url=URL.createObjectURL(new Blob(["éabcd"],{type:"text/plain"}));
      const get=range=>fetch(url,{headers:{Range:range}});
      const r=await get("bytes \t= 2 - 4");
      const a=[r.status,r.statusText,r.headers.get("Content-Range"),r.headers.get("Content-Length"),await r.text()];
      for(const value of ["bytes=-2","bytes=3-99999999999999999999999999","bytes=6-","bytes=0-1,3-4","bytes=+1-2","bytes=-0","bytes=0\f-1"]){
        try{a.push(await (await get(value)).text())}catch(e){a.push(e.name)}
      }
      const x=new XMLHttpRequest();
      x.open("GET",url,false);x.setRequestHeader("Range","bytes=4-");x.send();
      return a.concat([x.status,x.responseText,x.getResponseHeader("Content-Range")])
    })()"#,
    ]);
    assert_eq!(
        out,
        json!([
            206,
            "Partial Content",
            "bytes 2-4/6",
            "3",
            "abc",
            "cd",
            "bcd",
            "TypeError",
            "TypeError",
            "TypeError",
            "TypeError",
            "TypeError",
            206,
            "cd",
            "bytes 4-5/6"
        ])
    );
}

#[test]
fn xhr_caches_only_the_current_response_and_json_uses_utf8() {
    let out = json(&[
        "eval",
        "--html",
        "<p>xhr",
        "--script",
        r#"(async()=>{
        const x=new XMLHttpRequest(),a=[],url=URL.createObjectURL(new Blob(['{"key":"é"}'],{type:"application/json;charset=utf-16le"}));
        for(const t of ["json","arraybuffer","blob","json"]){
          x.open("GET",url);x.responseType=t;a.push(x.response===null);
          await new Promise(r=>{x.onload=r;x.send()});
          const v=x.response;a.push(v===x.response,v.key||v.byteLength||v.size);
          if(t==="json")v.key="changed";
        }
        for(const op of ["append","set"])try{new FormData()[op]("x","text","name")}catch(e){a.push(e.name)}
        return a
    })()"#,
    ]);
    assert_eq!(
        out,
        json!([
            true,
            true,
            "é",
            true,
            true,
            12,
            true,
            true,
            12,
            true,
            true,
            "é",
            "TypeError",
            "TypeError"
        ])
    );
}

#[test]
fn xhr_reopened_during_abort_can_finish_its_own_load() {
    let out = json(&[
        "eval",
        "--html",
        "<p>xhr",
        "--script",
        r#"new Promise(resolve=>{
        const x=new XMLHttpRequest(),a=[];
        x.open("GET","data:,first");x.onabort=()=>{
          a.push(x.readyState);x.open("GET","data:,next");x.send()
        };
        x.onload=()=>resolve(a.concat([x.readyState,x.response]));
        x.send();x.abort();a.push(x.readyState)
    })"#,
    ]);
    assert_eq!(out, json!([4, 1, 4, "next"]));
}

#[test]
fn string_repeat_preserves_code_units_and_rejects_overflow() {
    let out = json(&[
        "eval",
        "--html",
        "<p>repeat",
        "--script",
        r#"(()=>{
      const a=["ø".repeat(3),"ü雪".repeat(2),"\ud800".repeat(4).charCodeAt(2),"x ".repeat(65537).length];
      try{"ab".repeat(2**31)}catch(e){a.push(e.name)}
      return a
    })()"#,
    ]);
    assert_eq!(out, json!(["øøø", "ü雪ü雪", 55296, 131074, "RangeError"]));
}

#[test]
fn transition_tracks_an_active_root_and_preserves_promise_order() {
    let out = json(&[
        "eval",
        "--wait-until",
        "networkidle",
        "--html",
        "<!doctype html><style>:active-view-transition-type(next) p {color:green}</style><body><p>x",
        "--script",
        r#"(async()=>{
        const root=document.documentElement, log=[];
        const t=document.startViewTransition({types:["next","next"],update:()=>log.push("callback")});
        const before=[t instanceof ViewTransition,t.transitionRoot===root,
            t===document.activeViewTransition,t.types instanceof ViewTransitionTypeSet,Array.from(t.types),
            root.matches(":active-view-transition"),getComputedStyle(document.querySelector("p")).color];
        t.updateCallbackDone.then(()=>log.push("updated"));
        t.ready.then(()=>log.push("ready"));
        await t.finished;
        return before.concat([log,document.activeViewTransition,root.matches(":active-view-transition")]);
    })()"#,
    ]);
    assert_eq!(
        out,
        json!([
            true,
            true,
            true,
            true,
            ["next"],
            true,
            "rgb(0, 128, 0)",
            ["callback", "updated", "ready"],
            null,
            false
        ])
    );
}

#[test]
fn skipped_or_invalid_transitions_still_run_their_update_once() {
    let out = json(&[
        "eval",
        "--wait-until",
        "networkidle",
        "--html",
        r#"<!doctype html><body><div id="s"></div><span id="no">text</span>"#,
        "--script",
        r#"(async()=>{
        let n=0;
        const first=s.startViewTransition(()=>{n++});
        const second=s.startViewTransition(()=>{n++});
        const invalid=no.startViewTransition(()=>{n++});
        const failures=await Promise.all([first.ready,invalid.ready].map(p=>p.catch(e=>e.name)));
        await Promise.all([first.finished,second.finished,invalid.finished]);
        const failed=document.startViewTransition(()=>{throw 17});
        const rejected=await Promise.all([failed.ready,failed.updateCallbackDone,failed.finished].map(p=>p.catch(e=>e)));
        return [n,failures,rejected,s.activeViewTransition,document.activeViewTransition];
    })()"#,
    ]);
    assert_eq!(
        out,
        json!([
            3,
            ["AbortError", "InvalidStateError"],
            [17, 17, 17],
            null,
            null
        ])
    );
}

#[test]
fn canvas_exports_match_the_bitmap_size_and_requested_codec() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html><canvas id=c></canvas>",
        "--script",
        r#"(async()=>{
        const blob=(mime,q)=>new Promise(resolve=>c.toBlob(resolve,mime,q));
        const a=[c.toDataURL("image/jpeg",0.8).startsWith("data:image/jpeg;base64,/9j/"),(await blob("IMAGE/JPEG",0.8)).type];
        a.push((await blob("image/x-unknown")).type);
        c.width=0;
        a.push(c.toDataURL(),await blob("image/png"));
        c.width=3;c.height=0;
        a.push(c.toDataURL("image/jpeg"),await blob());
        return a
    })()"#,
    ]);
    assert_eq!(
        out,
        json!([
            true,
            "image/jpeg",
            "image/png",
            "data:,",
            null,
            "data:,",
            null
        ])
    );
}

#[test]
fn dynamic_import_keeps_the_requested_blob_and_cached_error_identity() {
    let out = json(&[
        "eval",
        "https://demo.test/",
        "--html",
        "<!doctype html><body>",
        "--script",
        r#"(async()=>{
      const url=URL.createObjectURL(new Blob(["export const n=17"],{type:"text/javascript"}));
      const pending=import(url);URL.revokeObjectURL(url);
      const first=await pending;
      const bad="data:text/javascript,export%20const%20%3D%201";
      const a=await import(bad).catch(e=>e),b=await import(bad).catch(e=>e);
      const order=[];
      import(bad,{with:{type:"invalid"}}).catch(()=>order.push("rejected"));
      queueMicrotask(()=>order.push("checkpoint"));
      await Promise.resolve();
      return [first.n,(await import(url))===first,a instanceof SyntaxError,a===b,order];
    })()"#,
    ]);
    assert_eq!(
        out,
        json!([17, true, true, true, ["rejected", "checkpoint"]])
    );
}

#[test]
fn external_module_reuses_its_record_and_reports_syntax_errors_to_window() {
    let out = json(&[
        "eval",
        "https://demo.test/",
        "--html",
        r#"<!doctype html>
    <script>window.events=[];window.count=0;window.errors=[];onerror=(m,s,l,c,e)=>errors.push(e)</script>
    <script type="module" src="data:text/javascript,window.count%2B%2B" onload="events.push('ok')"></script>
    <script type="module" src="data:text/javascript,window.count%2B%2B" onload="events.push('ok')"></script>
    <script type="module" src="data:text/javascript,let%20%3D%20%3D" onload="events.push('parsed')" onerror="events.push('network')"></script>
    <script type="module" src="data:text/javascript,let%20%3D%20%3D" onload="events.push('parsed')" onerror="events.push('network')"></script>"#,
        "--script",
        r#"[count,events,errors.length,errors[0] instanceof SyntaxError,errors[0]===errors[1]]"#,
    ]);
    assert_eq!(
        out,
        json!([1, ["ok", "ok", "parsed", "parsed"], 2, true, true])
    );
}

#[test]
fn document_open_keeps_incremental_input_in_the_selected_document() {
    let out = json(&[
        "eval",
        "https://host.test/",
        "--html",
        r#"<!doctype html><body><iframe id=f></iframe>"#,
        "--script",
        r#"(()=>{
      const d=f.contentDocument;
      const el=d.body;
      let calls=0; el.addEventListener("test",()=>calls++); d.addEventListener("test",()=>calls++);
      const a=[d.open()===d,d.childNodes.length,d.readyState,d.compatMode];
      d.write("<!doc");a.push(d.childNodes.length);
      d.write("type html><p id=p>A&amp;");
      const p=d.getElementById("p");a.push(d.doctype.name,p.textContent,p.ownerDocument===d);
      d.write("B</p>");d.close();
      el.dispatchEvent(new Event("test"));d.dispatchEvent(new Event("test"));
      a.push(d.getElementById("p")===p,p.textContent,d.readyState,calls,document.body.children.length);
      const detached=document.implementation.createHTMLDocument("");
      detached.open();detached.write("<b>x");detached.close();a.push(detached.body.textContent);
      return a
    })()"#,
    ]);
    assert_eq!(
        out,
        json!([
            true,
            0,
            "loading",
            "CSS1Compat",
            0,
            "html",
            "A&",
            true,
            true,
            "A&B",
            "complete",
            0,
            1,
            "x"
        ])
    );
}

#[test]
fn sandboxed_child_cannot_traverse_or_consume_ancestor_entries() {
    let out = json(&[
        "eval",
        "https://host.test/",
        "--html",
        r#"<!doctype html><body>
        <iframe sandbox="allow-scripts" srcdoc="&lt;script>onmessage=()=>{history.back();setTimeout(()=>parent.postMessage('done','*'),0)}&lt;/script>"></iframe>"#,
        "--script",
        r#"new Promise(resolve=>{
            history.pushState(1,'');history.pushState(2,'');
            let seen=[];
            onpopstate=e=>{seen.push(e.state);if(seen.length===2)resolve(seen)};
            onmessage=()=>{seen.push(history.state);history.back()};
            frames[0].postMessage("go","*");
        })"#,
    ]);
    assert_eq!(out, json!([2, 1]));
}

#[test]
fn broadcast_across_worker_realms_uses_clones_and_closed_receivers_are_skipped() {
    let out = json(&[
        "eval",
        "https://same.test/app",
        "--html",
        "<!doctype html>",
        "--script",
        r#"new Promise(resolve=>{
      const messages=[],channel=new BroadcastChannel("roundtrip");
      const url=URL.createObjectURL(new Blob([[
        'const c=new BroadcastChannel("roundtrip");',
        'c.onmessage=e=>{e.data.a[0]++;c.postMessage([e.origin,e.data.a]);};',
        'postMessage("ready");'
      ].join("")],{type:"text/javascript"}));
      const worker=new Worker(url);URL.revokeObjectURL(url);
      const data={a:[1,2]};
      worker.onmessage=e=>{
        const closed=new BroadcastChannel("roundtrip");closed.onmessage=()=>messages.push("unexpected");
        channel.postMessage(data);closed.close();data.a[1]=9;
      };
      channel.onmessage=e=>{messages.push(e.data,e.origin,data.a);worker.terminate();resolve(messages)};
   })"#,
    ]);
    assert_eq!(
        out,
        json!([["https://same.test", [2, 2]], "https://same.test", [1, 9]])
    );
}

#[test]
fn worker_posts_during_its_final_task_before_close() {
    let out = json(&[
        "eval",
        "--html",
        "<p>worker",
        "--script",
        r#"new Promise(resolve=>{
   const u=URL.createObjectURL(new Blob(['onmessage=()=>{close();postMessage(12);setTimeout(()=>postMessage(34),0)}'],{type:"text/javascript"}));
   const w=new Worker(u);URL.revokeObjectURL(u);
   const result=[]; w.onmessage=e=>{result.push(e.data);setTimeout(()=>resolve(result),10)};
   w.postMessage("start");
 })"#,
    ]);
    assert_eq!(out, json!([12]));
}

#[test]
fn broadcast_clones_for_each_same_origin_document() {
    let out = json(&[
        "eval",
        "https://same.test/page",
        "--html",
        r#"<!doctype html><script>
     const ch=new BroadcastChannel('demo');const values=[];ch.onmessage=e=>values.push(e.data)
     </script><iframe srcdoc="&lt;script>new BroadcastChannel('demo').postMessage(1)&lt;/script>"></iframe>
     <iframe sandbox="allow-scripts" srcdoc="&lt;script>new BroadcastChannel('demo').postMessage(2)&lt;/script>"></iframe>"#,
        "--script",
        "values",
    ]);
    assert_eq!(out, json!([1]));
}

#[test]
fn synchronous_parent_callback_reenters_the_active_child_realm() {
    let out = json(&[
        "eval",
        "https://demo.test/",
        "--html",
        r#"<!doctype html><body>
      <script>
        function combine(arg,fn){return fn(arg.n)+1}
        const api={increment(arg){arg.n++;return arg}};
        window.tools=api;
      </script>
      <iframe id=f srcdoc="&lt;script>
          const obj={n:10};
          window.roundtrip=parent.tools.increment(obj)===obj;
          window.answer=parent.combine(obj, value=>value+2);
      &lt;/script>"></iframe>"#,
        "--script",
        "[f.contentWindow.roundtrip,f.contentWindow.answer]",
    ]);
    assert_eq!(out, json!([true, 14]));
}

#[test]
fn same_origin_dom_handles_retain_identity_and_expire_on_detachment() {
    let out = json(&[
        "eval",
        "https://demo.test/",
        "--html",
        r#"<!doctype html><body>
    <iframe id=f srcdoc="&lt;div id=x>&lt;b>hello&lt;/b>&lt;i>world&lt;/i>&lt;/div>
       &lt;script>window.node=x; window.lookup=()=>x;window.read=()=>x.textContent&lt;/script>"></iframe>"#,
        "--script",
        r#"(()=>{
       const w=f.contentWindow, el=w.node;
       const result=[w.lookup()===el,el.localName,[...el.childNodes].map(n=>n.localName)];
       el.firstChild.textContent='new';result.push(w.read());
       f.remove();
       try{result.push(el.textContent)}catch(e){result.push(e.name)}
       return result
    })()"#,
    ]);
    assert_eq!(
        out,
        json!([true, "div", ["b", "i"], "newworld", "TypeError"])
    );
}

#[test]
fn json_preserves_utf16_negative_zero_and_reviver_source() {
    let out = json(&[
        "eval",
        "--html",
        "<p>data</p>",
        "--script",
        r###"(()=>{
  const log=[];
  const d=JSON.parse('{"a":-0,"b":1e400,"c":"\\ud800","\\udfff":1.2300,"__proto__":8,"dup":1,"dup":2}',function(k,v,c){
     if(k)log.push([k.charCodeAt(0),c.source]);
     return v;
  });
  const bad=['01','+2','-.1','0.','1e','[1,]','{"x":2,}',"['str']",'true;','\u00a0false','"\\x41"','"\\uXX12"','"a\nb"','undefined','1 2'];
  const invalid=bad.map(input=>{try{JSON.parse(input);return false}catch(e){return e instanceof SyntaxError}});
  const raw=JSON.parse('"'+String.fromCharCode(0xd801)+'"');
  return [Object.is(d.a,-0),d.b===Infinity,d.c.charCodeAt(0),raw.charCodeAt(0),d.__proto__,Object.getPrototypeOf(d)===Object.prototype,d.dup,log,invalid.every(Boolean)]
})()"###,
    ]);
    assert_eq!(
        out,
        json!([
            true,
            true,
            55296,
            55297,
            8,
            true,
            2,
            [
                [97, "-0"],
                [98, "1e400"],
                [99, "\"\\ud800\""],
                [57343, "1.2300"],
                [95, "8"],
                [100, "2"]
            ],
            true
        ])
    );
}

#[test]
fn json_syntax_is_data_only_and_replaced_values_lose_source() {
    let out = json(&[
        "eval",
        "--html",
        "<p>data</p>",
        "--script",
        r###"(()=>{
    let called=false,seen=[];
    try{JSON.parse('{"x":(called=true)}')}catch(e){seen.push(e.name)}
    const input='[1,2,3,{"a":"\\uD83D\\uDE00","b":0}]';
    const a=JSON.parse(input,function(k,v,c){
       if(k==="0")this[1]=4;
       if(k==="1")seen.push("source" in c);
       if(k==="2")return;
       return v;
    });
    return [called,seen,a[1],2 in a,a[3].a.length,a[3].a.codePointAt(0)]
 })()"###,
    ]);
    assert_eq!(
        out,
        json!([false, ["SyntaxError", false], 4, false, 2, 128512])
    );
}

#[test]
fn local_sheet_activation_preserves_links_but_detaches_old_sheets() {
    let out = json(&[
        "eval",
        "https://example.test/",
        "--html",
        r#"<!doctype html>
      <head><script>const events=[]</script>
      <style onload="events.push('style')">body{color:black}</style>
      <link id=l disabled title="alt" rel="alternate stylesheet" href="data:text/css,body%7Bcolor%3Agreen%7D" onload="events.push('link')">
      <script>events.push(document.styleSheets.length);l.disabled=false;events.push(document.styleSheets.length);</script>
      </head><body>"#,
        "--script",
        r#"(()=>{
        const sheet=l.sheet, link=l;
        const a=[events,sheet.ownerNode===link,getComputedStyle(document.body).color];
        link.disabled=true;
        a.push(sheet.ownerNode===null,link.sheet===null,getComputedStyle(document.body).color);
        link.disabled=false;
        a.push(sheet!==link.sheet,getComputedStyle(document.body).color);
        link.remove();const clone=link.cloneNode();
        document.head.appendChild(clone);
        a.push(getComputedStyle(document.body).color,document.styleSheets.length);
        document.head.appendChild(link);
        a.push(getComputedStyle(document.body).color);
        return a;
      })()"#,
    ]);
    assert_eq!(
        out,
        json!([
            [1, 2, "style", "link"],
            true,
            "rgb(0, 128, 0)",
            true,
            true,
            "rgb(0, 0, 0)",
            true,
            "rgb(0, 128, 0)",
            "rgb(0, 0, 0)",
            2,
            "rgb(0, 128, 0)"
        ])
    );
}

#[test]
fn keyframe_lists_preserve_rule_identity_while_editing() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style id="s">
 @keyframes move {from{left:10px} 15%, 60%{top:2px} to{left:30px}}
 </style><body>"#,
        "--script",
        r#"(()=>{
   const group=s.sheet.cssRules[0];
   const first=group[0],middle=group[1],last=group[2],list=group.cssRules;
   const a=[group instanceof CSSKeyframesRule,first instanceof CSSKeyframeRule,
     group.name,first.style.left,middle.keyText,group.length,last===group.findRule("100%")];
   middle.keyText="25%, to"; middle.style.top="8px";
   try{middle.keyText="bad"}catch(e){a.push(e.name)}
   group.appendRule("75% { left:18px }");
   const appended=group.findRule("75%");
   group.appendRule("from{} to{}");
   group.deleteRule("0%");
   a.push(first.parentRule===null,first.parentStyleSheet===null,
     group.length,group[0]===middle,list===group.cssRules,middle.keyText,middle.style.top,appended.style.left,appended.parentRule===group);
   return a;
 })()"#,
    ]);
    assert_eq!(
        out,
        json!([
            true,
            true,
            "move",
            "10px",
            "15%, 60%",
            3,
            true,
            "SyntaxError",
            true,
            true,
            3,
            true,
            true,
            "25%, 100%",
            "8px",
            "18px",
            true
        ])
    );
}

#[test]
fn registered_properties_update_live_css_and_validate_descriptors() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>@property --shade {syntax:'<color>';inherits:false;initial-value:red}body{--gap: 40px;--shade: blue}p{width:var(--gap)}</style><body><p>X"#,
        "--script",
        r#"(()=>{
 const r=document.styleSheets[0].cssRules[0],s=getComputedStyle(document.querySelector("p"));
 const a=[r instanceof CSSPropertyRule,r.name,r.syntax,r.inherits,r.initialValue,s.getPropertyValue("--shade"),s.width];
 const opts={name:"--gap",inherits:false,syntax:"<length>",initialValue:"13px"};
 CSS.registerProperty(opts);
 a.push(s.width,s.getPropertyValue("--gap"));
 for(const prop of [opts,{name:"not-custom",inherits:true},{name:"--a",inherits:false,syntax:"<length>",initialValue:"2em"},{name:"--b"}]){
   try{CSS.registerProperty(prop);a.push(null)}catch(e){a.push(e.name)}
 }
 return a
})()"#,
    ]);
    assert_eq!(
        out,
        json!([
            true,
            "--shade",
            "<color>",
            false,
            "red",
            "rgb(255, 0, 0)",
            "40px",
            "13px",
            "13px",
            "InvalidModificationError",
            "SyntaxError",
            "SyntaxError",
            "TypeError"
        ])
    );
}

#[test]
fn web_animation_effect_and_iteration_composition_change_sampled_values() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html><body><div id=t></div>",
        "--script",
        r#"(()=>{
   const result=[];
   for(const [name,values,opts] of [["--one",[4,8],{composite:"add"}],
      ["--two",8,{composite:"add"}],["--three",[0,10],{iterationComposite:"accumulate"}]]){
     CSS.registerProperty({name,syntax:"<number>",inherits:false,initialValue:2});
     const effect=t.animate({[name]:values},{duration:1000,iterations:3,...opts});
     effect.pause();effect.currentTime=2500;
     result.push(getComputedStyle(t).getPropertyValue(name),effect.effect.composite,effect.effect.iterationComposite);
   }
   return result
 })()"#,
    ]);
    assert_eq!(
        out,
        json!([
            "8",
            "add",
            "replace",
            "6",
            "add",
            "replace",
            "25",
            "replace",
            "accumulate"
        ])
    );
}

#[test]
fn scroll_state_queries_observe_physical_edges_and_persist_each_direction() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>
    #box{container-type:scroll-state;overflow:scroll;width:90px;height:60px}
    #t{height:350px;width:330px;--can:no;--up:no;--right:no}
    @container scroll-state(scrollable: bottom) {#t{--can:yes}}
    @container scroll-state(scrolled: block-start) {#t{--up:yes}}
    @container scroll-state((scrolled: right) and (scrollable: top)){#t{--right:yes}}
    </style><div id=box><div id=t></div></div>"#,
        "--script",
        r#"(()=>{
      const css=getComputedStyle(t),read=()=>['can','up','right'].map(k=>css.getPropertyValue('--'+k));
      const a=[read()];box.scrollTo(10,10);a.push(read());
      box.scrollBy(50,130);a.push(read());box.scrollBy(0,-40);a.push(read());
      box.scrollTop=2000;a.push(read());return a;
    })()"#,
    ]);
    assert_eq!(
        out,
        json!([
            ["yes", "no", "no"],
            ["yes", "no", "no"],
            ["yes", "no", "yes"],
            ["yes", "yes", "yes"],
            ["no", "yes", "yes"]
        ])
    );
}

#[test]
fn css_animation_events_use_the_sampled_timeline_and_bubble() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>
        @keyframes flash { from{opacity:0} to{opacity:1} }
        #subject { animation:flash 30ms linear 2 }
      </style><body><script>
        const log=[];
        for(const type of ['animationstart','animationiteration','animationend'])
          document.addEventListener(type,e=>log.push([e.type,e.animationName,e.target.id,Math.round(e.elapsedTime*1000),e.pseudoElement,e instanceof AnimationEvent,e.bubbles,e.isTrusted]));
      </script><div id=subject></div>"#,
        "--script",
        "log",
    ]);
    assert_eq!(
        out,
        json!([
            [
                "animationstart",
                "flash",
                "subject",
                0,
                "",
                true,
                true,
                true
            ],
            [
                "animationiteration",
                "flash",
                "subject",
                30,
                "",
                true,
                true,
                true
            ],
            ["animationend", "flash", "subject", 60, "", true, true, true]
        ])
    );
}

#[test]
fn transition_event_constructors_and_delayed_transitions() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>#t{opacity:1;transition:opacity 30ms linear 10ms}</style>
    <div id="t"></div><script>
      const a=[];t.ontransitionrun=t.ontransitionstart=t.ontransitionend=e=>a.push([e.type,e.propertyName,Math.round(e.elapsedTime*1000),e instanceof TransitionEvent]);
      getComputedStyle(t).opacity;t.style.opacity="0";getComputedStyle(t).opacity;
    </script>"#,
        "--script",
        r#"(()=>{
      const x=new AnimationEvent("animationstart",{animationName:"x",elapsedTime:0.5,pseudoElement:"::before"});
      const y=new TransitionEvent("transitionrun",{propertyName:"opacity"});
      return [a,x.animationName,x.elapsedTime,x.pseudoElement,y.propertyName,y.isTrusted];
    })()"#,
    ]);
    assert_eq!(
        out,
        json!([
            [
                ["transitionrun", "opacity", 0, true],
                ["transitionstart", "opacity", 0, true],
                ["transitionend", "opacity", 30, true]
            ],
            "x",
            0.5,
            "::before",
            "opacity",
            false
        ])
    );
}

#[test]
fn document_color_scheme_controls_system_colors_and_keeps_preference() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><meta name="color-scheme" content="dark,light"><meta id=m name="color-scheme" content="dark"><div style="color-scheme:only light;color:CanvasText"></div>"#,
        "--script",
        r#"(()=>{
        const style=e=>getComputedStyle(e), root=document.documentElement, light=document.querySelector('div');
        const sample=()=>[style(root).color===style(light).color,style(root).colorScheme,matchMedia('(prefers-color-scheme: dark)').matches];
        const log=[sample()]; m.content='light';log.push(sample());m.content='dark';log.push(sample());m.remove();log.push(sample());return log;
        })()"#,
    ]);
    assert_eq!(
        out,
        json!([
            [false, "normal", false],
            [true, "normal", false],
            [false, "normal", false],
            [true, "normal", false]
        ])
    );
}

#[test]
fn typed_declarations_round_trip_opaque_lists_and_preserve_math() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html><div id=t></div><div id=b></div>",
        "--script",
        r#"(()=>{
        const a=t.attributeStyleMap,other=b.attributeStyleMap;
        t.style.textShadow="1px 2px red, 4px 5px blue";
        other.set('text-shadow',a.get('text-shadow'));
        a.set('transition-timing-function',new CSSKeywordValue('step-start'));
        a.set('column-count',new CSSMathSum(CSS.number(2),CSS.number(3)));
        let err='';try{a.set('grid-row-start', CSS.number(3))}catch(e){err=e.name}
        return [a.getAll('text-shadow').length,b.style.textShadow===t.style.textShadow,
        a.get('transition-timing-function').value,a.get('column-count').values.length,
        t.computedStyleMap().get('column-count').value,err];
        })()"#,
    ]);
    assert_eq!(out, json!([1, true, "step-start", 2, 5, "TypeError"]));
}

#[test]
fn parser_patches_named_instruction_ranges_and_keeps_unmatched_templates() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><body>
        <div id=t>a<?start name="slot">old<?start name="nested">hide<?end><?end>z</div>
        <template for="slot"><b>new</b><?marker name="tail"?></template>
        <template for="tail"><i>more</i></template>
        <template for="absent"><u>pending</u></template>
        <div id=c><!--?marker name="safe"?--></div><template for="safe">ignored</template>"#,
        "--script",
        r#"[t.innerHTML,document.querySelectorAll('template').length,c.firstChild.nodeType,c.textContent]"#,
    ]);
    assert_eq!(out, json!(["a<b>new</b><i>more</i>z", 2, 8, ""]));
}

#[test]
fn template_updates_respect_fragment_scope_and_validate_pseudo_attributes() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><div id=t><?marker name="one"></div><div id=d></div>"#,
        "--script",
        r#"d.innerHTML='<span><?marker name="one"></span><template for="one">new</template><span><?marker name="two" name="three"></span><template for="two">ignored</template>';
        [d.firstChild.innerHTML,d.lastChild.tagName,d.children[1].firstChild.nodeType,t.firstChild.nodeType,t.firstChild.target]"#,
    ]);
    assert_eq!(out, json!(["new", "TEMPLATE", 7, 7, "marker"]));
}

#[test]
fn disallowed_html_instruction_targets_stay_comments_at_eof() {
    let out = json(&[
        "eval",
        "--html",
        "<?xml version",
        "--script",
        "[document.firstChild.nodeType,document.firstChild.data]",
    ]);
    assert_eq!(out, json!([8, "?xml version"]));
}

#[test]
fn intersection_visibility_accounts_for_occlusion_and_effects() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>div{position:absolute;left:0;top:0;width:80px;height:80px;background:red}</style>
        <div id=observed></div><div id=overlay></div>
        <script>
          const log=[];
          const io=new IntersectionObserver(([e])=>{
            log.push([e.isVisible,e.isIntersecting]);
            if(log.length===1)overlay.style.opacity='0';
            if(log.length===2)observed.style.filter='blur(2px)';
            if(log.length===3)io.disconnect();
          },{trackVisibility:true,delay:100});
          io.observe(observed);
        </script>"#,
        "--wait-function",
        "log.length === 3",
        "--script",
        "[io.delay,io.trackVisibility,log]",
    ]);
    assert_eq!(
        out,
        json!([100, true, [[false, true], [true, true], [false, true]]])
    );
}

#[test]
fn storage_reports_live_local_usage_and_keeps_session_quota_separate() {
    let out = json(&[
        "eval",
        "https://demo.test/",
        "--html",
        r#"<!doctype html>
    <script>
    const log=[];
    (async()=>{
        const manager=navigator.storage;
        localStorage.setItem("ab","123");
        sessionStorage.setItem("x","unrelated");
        const first=await manager.estimate();
        localStorage.clear();
        const last=await manager.estimate();
        const permission=await navigator.permissions.query({name:"persistent-storage"});
        log.push(manager===navigator.storage,manager instanceof StorageManager,first.usage,last.usage,
            last.quota,await manager.persisted(),await manager.persist(),permission.state,permission instanceof PermissionStatus);
        const url=URL.createObjectURL(new Blob(['navigator.storage.estimate().then(s=>postMessage([s.usage,"persist" in navigator.storage]))']));
        const worker=new Worker(url);
        worker.onmessage=e=>log.push(e.data);
    })();
    </script>"#,
        "--wait-function",
        "log.length===10",
        "--script",
        "log",
    ]);
    assert_eq!(
        out,
        json!([
            true,
            true,
            10,
            0,
            5242880,
            false,
            false,
            "denied",
            true,
            [0, false]
        ])
    );
}

#[test]
fn quota_failure_is_a_dom_exception_with_optional_amounts() {
    let out = json(&[
        "eval",
        "https://demo.test/",
        "--html",
        "<p>test",
        "--script",
        r#"(()=>{
        let sample=new QuotaExceededError("limit",{quota:15,requested:30});
        try{localStorage.setItem("x","X".repeat(2700000));}catch(e){
            return [e.name,e.code,e instanceof DOMException,e instanceof QuotaExceededError,
                e.quota,e.requested,sample.quota,sample.requested,localStorage.length];
        }
    })()"#,
    ]);
    assert_eq!(
        out,
        json!(["QuotaExceededError", 22, true, true, null, null, 15, 30, 0])
    );
}

#[test]
fn differently_sized_last_lines_share_a_grid_or_flex_baseline() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>
      main{display:grid;grid-auto-flow:column;grid-template-rows:120px;align-items:last baseline;
           width:200px;height:120px;position:relative;line-height:0}
      span{display:inline-block;width:1em;height:1em}
      section:first-child{margin-bottom:20px;padding-bottom:20px;font-size:20px}
      section:last-child{font-size:30px}
    </style><main id=m><section><span></span><br><span></span></section><section><span></span><br><span></span></section></main>"#,
        "--script",
        r#"(()=>{const rows=()=>Array.from(m.children,c=>c.offsetTop);
          const grid=rows();m.style.display='flex';return [grid,rows()]})()"#,
    ]);
    assert_eq!(out, json!([[40, 20], [40, 20]]));
}

#[test]
fn synthetic_and_embedded_documents_keep_their_own_fallback_urls() {
    let out = json(&[
        "eval",
        "https://example.test/source",
        "--html",
        r#"<!doctype html><base href="/assets/"><iframe id=f src="about:blank?q#f"></iframe><iframe id=g srcdoc="&lt;img src='p.png'>"></iframe>"#,
        "--script",
        r#"(()=>{
          const d=f.contentDocument, child=g.contentDocument, parsed=document.implementation.createHTMLDocument();
          const base=parsed.createElement('base'); base.href="https://other.test/z/";parsed.head.append(base);
          document.querySelector('base').remove();
          const output=[d.URL,d.baseURI,child.baseURI,child.querySelector('img').src,(new Document()).baseURI,parsed.baseURI];
          g.remove();output.push(child.baseURI);return output;
        })()"#,
    ]);
    assert_eq!(
        out,
        json!([
            "about:blank?q#f",
            "https://example.test/assets/",
            "https://example.test/assets/",
            "https://example.test/assets/p.png",
            "about:blank",
            "https://other.test/z/",
            "https://example.test/assets/"
        ])
    );
}

#[test]
fn initial_foreground_tracks_system_color_and_live_scheme() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><meta id=s name="color-scheme" content="dark"><div id=a style="color:initial"></div><div id=b style="color:CanvasText"></div>"#,
        "--script",
        r#"(()=>{const color=e=>getComputedStyle(e).color;
        const dark=color(a), matches=dark===color(b); s.content="light";
        return [matches,color(a)===color(b),color(a)!==dark,
          CSS.supports("font-synthesis","weight style"),CSS.supports("offset-distance","10%"),
          CSS.supports("text-indent","12px hanging"),CSS.supports("print-color-adjust","exact")];
        })()"#,
    ]);
    assert_eq!(out, json!([true, true, true, true, true, true, true]));
}

#[test]
fn ancestor_origin_snapshots_are_masked_and_inactive_lists_are_empty() {
    let out = json(&[
        "eval",
        "https://sample.test/",
        "--html",
        r#"<!doctype html><iframe id=f srcdoc="yes"></iframe><iframe id=g referrerpolicy=no-referrer srcdoc="yes"></iframe>"#,
        "--script",
        r#"(()=>{
          const l=f.contentWindow.location;
          const before=l.ancestorOrigins, suppressed=g.contentWindow.location.ancestorOrigins;
          const out=[before instanceof DOMStringList,before===l.ancestorOrigins,before.length,
            before.contains(location.origin),before.item(99),Array.from(before),Array.from(suppressed)];
          f.remove();g.removeAttribute("referrerpolicy");
          return [...out,l.ancestorOrigins.length,before!==l.ancestorOrigins,
            l.ancestorOrigins===l.ancestorOrigins,Array.from(g.contentWindow.location.ancestorOrigins)];
        })()"#,
    ]);
    assert_eq!(
        out,
        json!([
            true,
            true,
            1,
            true,
            null,
            ["https://sample.test"],
            ["null"],
            0,
            true,
            true,
            ["null"]
        ])
    );
}

#[test]
fn dom_parser_uses_its_own_document_when_called_across_realms() {
    let out = json(&[
        "eval",
        "https://sample.test/start",
        "--html",
        r#"<!doctype html><base href="/elsewhere/"><iframe id=f srcdoc="yes"></iframe>"#,
        "--script",
        r#"(()=>{
          const FrameParser=f.contentWindow.DOMParser;
          const a=new FrameParser(), b=new DOMParser();
          const doc=DOMParser.prototype.parseFromString.call(a,"<p>hello</p>","text/html");
          const xml=FrameParser.prototype.parseFromString.call(b,"<node/>","text/xml");
          return [doc.URL,doc.baseURI,xml.URL,xml.baseURI,doc.body.textContent];
        })()"#,
    ]);
    assert_eq!(
        out,
        json!([
            "about:srcdoc",
            "about:srcdoc",
            "https://sample.test/start",
            "https://sample.test/start",
            "hello"
        ])
    );
}

#[test]
fn nested_block_splits_inline_lines_and_rejoins_on_restyle() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>main{width:240px;line-height:28px} #inner{display:block;height:40px} #span{border:2px solid red}</style><main><span id=span><b>left</b><i><em id=inner>middle</em></i><b>right</b></span></main>"#,
        "--script",
        r#"(()=>{
          const outer=document.getElementById('span'),mid=document.getElementById('inner');
          const [first,last]=document.querySelectorAll('b');
          const b=e=>e.getBoundingClientRect();
          const data=[b(mid).width,b(first).top<b(mid).top,b(last).top>b(mid).bottom-1,outer.getClientRects().length];
          mid.style.display='inline';
          return [...data,b(first).top===b(last).top,outer.getClientRects().length];
        })()"#,
    ]);
    assert_eq!(out, json!([240, true, true, 2, true, 1]));
}

#[test]
fn atomic_boxes_follow_rtl_visual_order_without_text() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><div style="direction:rtl;width:300px;position:relative"><img id=a width=90 height=24><img id=b width=60 height=24></div>"#,
        "--script",
        "[a.offsetLeft,b.offsetLeft]",
    ]);
    assert_eq!(out, json!([210, 150]));
}

#[test]
fn trailing_collapsible_space_inside_inline_border_does_not_widen_it() {
    let r = json(&[
        "eval",
        "--html",
        r#"<style>span{border:2px solid blue}</style><div><span id=a>word </span> </div><div><span id=b>word</span></div>"#,
        "--script",
        "a.offsetWidth===b.offsetWidth",
    ]);
    assert_eq!(r, json!(true));
}

#[test]
fn body_establishes_principal_flow_without_changing_computed_root_style() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>html{writing-mode:horizontal-tb}body{writing-mode:vertical-rl;margin:0}#box{width:30px;height:70px}</style><div id=box></div>"#,
        "--viewport",
        "300x200",
        "--script",
        r#"(()=>{
          let root=document.documentElement;
          const positions=()=>[getComputedStyle(root).writingMode,box.getBoundingClientRect().left];
          let a=positions();document.body.style.writingMode='vertical-lr';let b=positions();
          document.body.style.writingMode='sideways-lr';return [a,b,getComputedStyle(box).writingMode,box.getBoundingClientRect().top];
       })()"#,
    ]);
    assert_eq!(
        out,
        json!([
            ["horizontal-tb", 270],
            ["horizontal-tb", 0],
            "sideways-lr",
            130
        ])
    );
}

#[test]
fn sideways_lr_starts_at_the_lower_edge_and_preserves_atom_sizes() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>body{margin:0}div{writing-mode:sideways-lr;height:100px;width:80px;position:relative}</style><div><img id=a width=30 height=20><img id=b width=30 height=15></div>"#,
        "--script",
        "[a.offsetTop,b.offsetTop,a.offsetWidth,a.offsetHeight]",
    ]);
    assert_eq!(out, json!([80, 65, 30, 20]));
}

#[test]
fn bitmap_dimensions_supply_canvas_ratio_without_fixed_css_lengths() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><canvas width=10 height=10 style="height:100px"></canvas><canvas width=100 height=50 style="width:200px"></canvas><canvas style="max-height:20px"></canvas><canvas style="min-height:200px"></canvas><canvas width=10 height=10 style="max-height:40px;min-width:90px"></canvas>"#,
        "--script",
        r#"(()=>{
      const c=document.querySelector('canvas'), measures=Array.from(document.querySelectorAll('canvas'),e=>[e.offsetWidth,e.offsetHeight]);
      c.width=15;
      return [measures,c.offsetWidth,c.width,getComputedStyle(c).aspectRatio];
    })()"#,
    ]);
    assert_eq!(
        out,
        json!([
            [[100, 100], [200, 100], [40, 20], [400, 200], [90, 40]],
            150,
            15,
            "auto 15 / 10"
        ])
    );
}

#[test]
fn nested_documents_paint_their_own_viewports_with_alpha() {
    let bytes = run(&[
        "screenshot",
        "--viewport",
        "180x100",
        "--html",
        r#"<!doctype html><style>body{margin:0;background:blue}
      iframe,object,embed{display:block;position:absolute;top:10px;border:0;width:40px;height:60px;}
      iframe{left:10px}object{left:65px}embed{left:120px}</style>
      <iframe srcdoc="<style>body{margin:0}div{height:50vh;background:red}</style><div></div>"></iframe>
      <object data="data:text/html,%3Cstyle%3Ehtml%7Bbackground:lime%7D%3C/style%3E" type="text/html"></object>
      <embed src="data:text/html,%3Cstyle%3Ehtml%7Bbackground:yellow%7D%3C/style%3E">"#,
    ]);
    let image = image::load_from_memory(&bytes).unwrap().to_rgb8();
    assert_eq!(image.get_pixel(24, 20).0, [255, 0, 0]);
    assert_eq!(image.get_pixel(24, 55).0, [0, 0, 255]);
    assert_eq!(image.get_pixel(70, 25).0, [0, 255, 0]);
    assert_eq!(image.get_pixel(139, 50).0, [255, 255, 0]);
    assert_eq!(image.get_pixel(165, 30).0, [0, 0, 255]);
}

#[test]
fn object_documents_stay_opaque_and_observe_frame_policy() {
    let doc =
        r#"<!doctype html><object id=o type=text/html data="data:text/html,%3Cp%3Etest"></object>"#;
    let out = json(&[
        "eval",
        "https://sample.test/",
        "--html",
        doc,
        "--script",
        "[o.contentDocument,!!o.contentWindow]",
    ]);
    assert_eq!(out, json!([null, true]));
}

#[test]
fn initial_empty_document_keeps_synchronous_mutations_and_ignores_media_fallback() {
    let value = json(&[
        "eval",
        "https://sample.test/",
        "--html",
        r#"<!doctype html><body>
        <video><object type=text/html data="data:text/html,ignored"></object></video>
        <div style="display:none"><object type=text/html data="data:text/html,hidden"></object></div>
        <script>
          const f=document.createElement("iframe");
          f.src="about:blank?query#frag";
          document.body.appendChild(f);
          const d=f.contentDocument;
          d.body.textContent="<b>literal</b>";
        </script>"#,
        "--script",
        r#"[d===f.contentDocument,d.body.innerHTML,d.URL,...Array.from(document.querySelectorAll("object"),o=>!!o.contentWindow)]"#,
    ]);
    assert_eq!(
        value,
        json!([
            true,
            "&lt;b&gt;literal&lt;/b&gt;",
            "about:blank?query#frag",
            false,
            false
        ])
    );
}

#[test]
fn motion_paths_use_distance_anchor_and_rotation_for_geometry_and_hit_testing() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>body{margin:0}main{position:relative;left:10px;top:25px;width:200px;height:100px}div{position:absolute;left:0;top:0;background:green;width:20px;height:10px}</style><main><div id=t></div></main>"#,
        "--script",
        r#"(()=>{const out=[];for (const [p,d] of [['ray(90deg closest-side)','50%'],['circle(40px at center)','25%'],['path("M 0 0 L100 0 L100 50")','125px'],['polygon(0 0, 100px 0, 100px 50px, 0 50px)','-25px']]){t.style.offsetPath=p;t.style.offsetDistance=d;let r=t.getBoundingClientRect();out.push([Math.round(r.x),Math.round(r.y),Math.round(r.width),Math.round(r.height),document.elementFromPoint(r.x+4,r.y+4)===t]);}return out})()"#,
    ]);
    assert_eq!(
        out,
        json!([
            [125, 70, 20, 10, true],
            [100, 110, 20, 10, true],
            [105, 40, 10, 20, true],
            [5, 40, 10, 20, true]
        ])
    );
}

#[test]
fn offset_path_string_starts_at_positioned_box_and_wraps_closed_paths() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><div id=t style="position:absolute;left:67px;top:45px;transform-origin:0 0;width:20px;height:30px;offset-path:path('M0 0 h200 v150 z');offset-distance:120%"></div>"#,
        "--script",
        "[Math.round(t.getBoundingClientRect().x),Math.round(t.getBoundingClientRect().y)]",
    ]);
    assert_eq!(out, json!([187, 45]));
}

#[test]
fn column_flow_includes_overflow_but_positions_direct_absolute_children_in_full_box() {
    let source = r#"<!doctype html><style>
    body{margin:0}main{width:100px;height:100px;columns:2;column-gap:0;column-fill:auto;position:relative}
    section{position:relative}#child{position:absolute;top:100px;width:50px;height:200px;background:green}
    #bottom{position:absolute;bottom:0;right:0;width:50px;height:40px;background:red}
    </style><main><section><div id=child></div></section><div id=bottom></div></main>"#;
    let out = json(&[
        "eval",
        "--html",
        source,
        "--script",
        r#"[...child.getClientRects(),...bottom.getClientRects()].map(r=>[r.x,r.y,r.width,r.height])"#,
    ]);
    assert_eq!(
        out,
        json!([[50, 0, 50, 100], [100, 0, 50, 100], [50, 60, 50, 40]])
    );
    let bytes = run(&["screenshot", "--html", source, "--viewport", "170x120"]);
    let image = image::load_from_memory(&bytes).unwrap().to_rgb8();
    assert_eq!(image.get_pixel(60, 30).0, [0, 128, 0]);
    assert_eq!(image.get_pixel(60, 75).0, [255, 0, 0]);
    assert_eq!(image.get_pixel(120, 80).0, [0, 128, 0]);
}

#[test]
fn early_break_expands_intervening_fragments_and_moves_later_children() {
    let source = r#"<!doctype html><style>body{margin:0}main{width:100px;height:100px;columns:2;column-gap:0;column-fill:auto;background:red}section{display:flex;flex-wrap:wrap}section>div{width:50px;background:green;line-height:0}#second>div{contain:size}</style><main><section><div style="height:20px"></div><div id=second><div style="height:20px"></div><div style="height:100px"></div></div></section></main>"#;
    let out = json(&[
        "eval",
        "--html",
        source,
        "--script",
        r#"[...second.getClientRects()].map(r=>[r.x,r.y,r.width,r.height])"#,
    ]);
    assert_eq!(out, json!([[0, 20, 50, 80], [50, 0, 50, 100]]));
    let bytes = run(&["screenshot", "--html", source, "--viewport", "120x120"]);
    let image = image::load_from_memory(&bytes).unwrap().to_rgb8();
    for y in 0..100 {
        for x in 0..100 {
            assert_eq!(image.get_pixel(x, y).0, [0, 128, 0]);
        }
    }
}

#[test]
fn wrapping_columns_reserve_row_height_and_balance_the_final_row() {
    let source = r#"<!doctype html><body style="margin:0"><main id=a style="width:100px;gap:10px 0;columns:2 / 50px"><div id=b style="height:128px"></div></main></body>"#;
    let out = json(&[
        "eval",
        "--html",
        source,
        "--script",
        r#"[a.style.columns,getComputedStyle(a).columns,getComputedStyle(a).columnWrap,a.offsetHeight,...[...b.getClientRects()].map(r=>[r.x,r.y,r.width,r.height])]"#,
    ]);
    assert_eq!(
        out,
        json!([
            "2 / 50px",
            "2 / 50px",
            "auto",
            110,
            [0, 0, 50, 50],
            [50, 0, 50, 50],
            [0, 60, 50, 14],
            [50, 60, 50, 14]
        ])
    );
    let out = json(&[
        "eval",
        "--html",
        source,
        "--script",
        r#"a.style.columnWrap='nowrap'; const x=b.getClientRects()[2].x;a.style.columns='2 10px / auto';[x,a.style.columnWrap,a.style.columns,CSS.supports('column-height','-2px'),CSS.supports('columns','3 / 5px')]"#,
    ]);
    assert_eq!(out, json!([100, "auto", "10px 2", false, true]));
}

#[test]
fn replaced_column_spanners_keep_intrinsic_width() {
    let source = r#"<!doctype html><style>body{margin:0}main{columns:2;width:50px;column-gap:0}canvas{display:block;column-span:all;background:green}</style><main><canvas id=wide width=100 height=100></canvas></main>"#;
    let out = json(&[
        "eval",
        "--html",
        source,
        "--script",
        "[wide.offsetWidth,wide.offsetHeight]",
    ]);
    assert_eq!(out, json!([100, 100]));
}

#[test]
fn anywhere_breaks_between_typographic_units() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>div{font:20px/20px monospace;width:2.2ch}</style><div id=a style="line-break:anywhere">X-XXYY</div><div id=b>XXXXXX</div>"#,
        "--script",
        r#"[a.offsetHeight,b.offsetHeight]"#,
    ]);
    assert_eq!(out, json!([60, 20]));
}

#[test]
fn preserved_tabs_align_at_successive_length_stops() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>body{margin:0}pre{margin:0;tab-size:50px;font:16px/20px monospace}</style><pre id=a>X&#9;<span id=b>Y</span>&#9;<span id=c>Z</span></pre>"#,
        "--script",
        r#"[b.offsetLeft,c.offsetLeft]"#,
    ]);
    assert_eq!(out, json!([50, 100]));
}

#[test]
fn svg_transform_attributes_use_fill_bounds_and_preserve_the_dom() {
    let source = r##"<!doctype html><style>body{margin:0}rect{transform-box:fill-box}#css{fill:green;transform:translateX(50%)}</style><svg width="160" height="100"><rect id="spin" x="20" y="20" width="60" height="20" transform-origin="center" transform="rotate(90)" fill="blue"/><rect id="css" x="80" y="20" width="40" height="40" fill="red" transform="translate(-80 0)"/></svg>"##;
    let bytes = run(&["screenshot", "--html", source, "--viewport", "160x110"]);
    let image = image::load_from_memory(&bytes).unwrap().to_rgb8();
    assert_eq!(image.get_pixel(50, 5).0, [0, 0, 255]);
    assert_eq!(image.get_pixel(25, 25).0, [255, 255, 255]);
    assert_eq!(image.get_pixel(132, 40).0, [0, 128, 0]);
    assert_eq!(image.get_pixel(87, 40).0, [255, 255, 255]);
    let out = json(&[
        "eval",
        "--html",
        source,
        "--script",
        r#"[spin.getAttribute('transform-origin'),css.getAttribute('transform'),getComputedStyle(css).fill,css.hasAttribute('style')]"#,
    ]);
    assert_eq!(
        out,
        json!(["center", "translate(-80 0)", "rgb(0, 128, 0)", false])
    );
}

#[test]
fn static_alignment_uses_the_original_formatting_context_and_respects_explicit_insets() {
    for (source, expected) in [
        (
            r#"<!doctype html><body style="margin:40px"><div style="border:4px solid;padding:3px;width:100px;height:100px;display:grid;align-items:center;justify-items:end;"><div id=t style="height:40px;width:50px;position:absolute;"></div></div>"#,
            json!([97, 77]),
        ),
        (
            r#"<!doctype html><body style="margin:40px"><div style="border:4px solid;padding:3px;width:100px;height:100px;display:flex;justify-content:center;align-items:end"><div id=t style="height:40px;width:50px;position:absolute;"></div></div>"#,
            json!([72, 107]),
        ),
        (
            r#"<!doctype html><body style="margin:40px"><div style="border:4px solid;padding:3px;width:100px;height:100px;display:flex;align-items:end;flex-direction:column-reverse"><div id=t style="height:40px;width:50px;position:absolute;"></div></div>"#,
            json!([97, 107]),
        ),
        (
            r#"<!doctype html><body style="margin:40px"><div style="border:4px solid;padding:3px;width:100px;height:100px;display:grid;direction:rtl;align-items:end;justify-items:end"><div id=t style="height:40px;width:50px;position:absolute;"></div></div>"#,
            json!([47, 107]),
        ),
        (
            r#"<!doctype html><body style="margin:40px"><div style="border:4px solid;padding:3px;width:100px;height:100px;display:block;"><div id=t style="height:40px;width:50px;position:absolute;align-self:center;justify-self:end"></div></div>"#,
            json!([97, 27]),
        ),
        (
            r#"<!doctype html><body style="margin:40px"><div style="border:4px solid;padding:3px;width:100px;height:100px;display:grid;align-items:center;justify-items:center;"><div id=t style="height:40px;width:50px;position:absolute;left:15px"></div></div>"#,
            json!([15, 77]),
        ),
        (
            r#"<!doctype html><body style="margin:40px"><div style="border:4px solid;padding:3px;width:100px;height:100px;display:grid;place-items:center"><div id=t style="height:40px;width:50px;position:absolute;width:150px;height:200px"></div></div>"#,
            json!([22, -3]),
        ),
    ] {
        let out = json(&[
            "eval",
            "--html",
            source,
            "--script",
            r#"[t.getBoundingClientRect().x,t.getBoundingClientRect().y]"#,
        ]);
        assert_eq!(out, expected, "{source}");
    }
}

#[test]
fn image_sets_and_gradient_geometry_are_painted_at_the_selected_resolution() {
    let source = r#"<!doctype html><style>body{margin:0}div{width:100px;height:40px}
 #a{background-image:image-set(linear-gradient(red) 2x,linear-gradient(green) 96dpi,linear-gradient(blue) 1x)}
 #b{background:repeating-linear-gradient(to right,red 0px 5px, blue 5px 10px)}
 #c{background:radial-gradient(ellipse 40px 10px at center,green 0% 99%,red 100%)}
 #d{background:conic-gradient(from 90deg,green 0% 50%,red 50%)}
 #e{background:linear-gradient(to right,black -100%,white 200%)}
 </style><div id=a></div><div id=b></div><div id=c></div><div id=d></div><div id=e></div>"#;
    let bytes = run(&["screenshot", "--html", source, "--viewport", "110x210"]);
    let image = image::load_from_memory(&bytes).unwrap().to_rgb8();
    let pixel = |x, y| image.get_pixel(x, y).0;
    assert_eq!(pixel(40, 15), [0, 128, 0]);
    assert_eq!(pixel(13, 60), [255, 0, 0]);
    assert_eq!(pixel(27, 60), [0, 0, 255]);
    assert_eq!(pixel(80, 100), [0, 128, 0]);
    assert_eq!(pixel(50, 115), [255, 0, 0]);
    assert_eq!(pixel(40, 130), [255, 0, 0]);
    assert_eq!(pixel(40, 150), [0, 128, 0]);
    assert!((84..=87).contains(&pixel(0, 180)[0]));
}

#[test]
fn ranges_and_highlight_hits_share_partial_text_and_live_boundaries() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><body style="margin:0;font:16px/20px monospace"><div id=t>ABCDEF</div>"#,
        "--script",
        r#"let r=document.createRange(),n=t.firstChild;
 r.setStart(n,1); r.setEnd(n,3);
 const bounds=()=>{let a=r.getBoundingClientRect();return [Math.round(a.x),Math.round(a.width)]};
 const old=bounds(),h=new Highlight(r,r),s=new StaticRange({startContainer:n,startOffset:0,endContainer:n,endOffset:2});
 const other=new Highlight(s); h.priority=4;
 const registry=CSS.highlights;
 registry.set('main',h).set('under',other);
 const before=registry.highlightsFromPoint(14,10);
 const outside=registry.highlightsFromPoint(53,10);
 n.insertData(0,'A');
 const after=bounds(); r.collapse(true);
 const hits=registry.highlightsFromPoint(14,10);
 [old,h.size,before.length,before[0].highlight===h,before[0].ranges[0]===r,outside.length,after,bounds(),hits.length,Array.from(registry.keys())]"#,
    ]);
    assert_eq!(
        out,
        json!([
            [10, 19],
            1,
            2,
            true,
            true,
            0,
            [19, 19],
            [19, 0],
            1,
            ["main", "under"]
        ])
    );
}

#[test]
fn range_geometry_splits_collapsed_space_and_includes_contained_elements() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><body style="margin:0;font:16px/20px monospace"><div id=t>A   BCD</div><div id=u>AB<span>CD</span>EF</div>"#,
        "--script",
        r#"let r=document.createRange();r.setStart(t.firstChild,2);r.setEnd(t.firstChild,3);const space=r.getBoundingClientRect();r.selectNodeContents(u);[Math.round(space.x),space.width,[...r.getClientRects()].map(a=>[Math.round(a.x),Math.round(a.width)])]"#,
    ]);
    assert_eq!(out, json!([19, 0, [[0, 19], [19, 19], [19, 19], [39, 19]]]));
}

#[test]
fn named_highlight_paint_is_limited_to_selected_glyphs_and_respects_priority() {
    let source = r#"<!doctype html><style>body{margin:0;font:20px/24px monospace;color:white}
 ::selection{background-color:blue;color:blue}
 ::highlight(back){background-color:red;color:red}
 div::highlight(front){background-color:green;color:green}
 </style><div id=t>ABCDEF</div><script>
 function interval(a,b){let r=new Range();r.setStart(t.firstChild,a);r.setEnd(t.firstChild,b);return r}
 const front=new Highlight(interval(2,4));front.priority=1;
 CSS.highlights.set("front",front);
 CSS.highlights.set("back",new Highlight(interval(1,5)));
 getSelection().addRange(interval(5,6));</script>"#;
    let out = json(&[
        "eval",
        "--html",
        source,
        "--script",
        r#"['::highlight(front)','::highlight(back)','::selection'].map(p=>getComputedStyle(t,p).backgroundColor)"#,
    ]);
    assert_eq!(
        out,
        json!(["rgb(0, 128, 0)", "rgb(255, 0, 0)", "rgb(0, 0, 255)"])
    );
    let bytes = run(&["screenshot", "--html", source, "--viewport", "120x50"]);
    let image = image::load_from_memory(&bytes).unwrap().to_rgb8();
    let colors: Vec<_> = [6, 18, 30, 42, 54, 66]
        .iter()
        .map(|x| image.get_pixel(*x, 12).0)
        .collect();
    assert_eq!(
        colors,
        [
            [255, 255, 255],
            [255, 0, 0],
            [0, 128, 0],
            [0, 128, 0],
            [255, 0, 0],
            [0, 0, 255]
        ]
    );
}

#[test]
fn scrollable_overflow_includes_css_transforms_and_honors_nested_clips() {
    for (source, expected) in [
        (
            r#"<!doctype html><body style="margin:0"><main id=t style="width:100px;height:100px;overflow:auto;scrollbar-width:none"><div style="width:200px;height:200px;transform:rotate(45deg)"><div style="width:200px;height:200px;transform:none"></div></div></main>"#,
            json!([241, 241]),
        ),
        (
            r#"<!doctype html><body style="margin:0"><main id=t style="width:100px;height:100px;overflow:auto;scrollbar-width:none"><div style="width:200px;height:200px;transform:scale(0.5)"><div style="width:200px;height:200px;transform:scale(3)"></div></div></main>"#,
            json!([250, 250]),
        ),
        (
            r#"<!doctype html><body style="margin:0"><main id=t style="width:100px;height:100px;overflow:auto;scrollbar-width:none"><div style="width:200px;height:200px;transform:translateX(50px);overflow:hidden"><div style="width:200px;height:200px;transform:translate(400px,400px)"></div></div></main>"#,
            json!([250, 200]),
        ),
    ] {
        let out = json(&[
            "eval",
            "--html",
            source,
            "--script",
            "[t.scrollWidth,t.scrollHeight]",
        ]);
        assert_eq!(out, expected, "{source}");
    }
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><main id=t style="width:100px;height:100px;overflow:auto;scrollbar-width:none"><div id=c style="width:50px;height:50px"></div></main>"#,
        "--script",
        r#"let a=t.scrollWidth;c.style.transform='translate(200px,300px)';let b=t.scrollWidth;t.scrollTop=250;let d=t.scrollHeight;c.style.transform='translate(200px,-300px)';[a,b,d,t.scrollWidth,t.scrollHeight]"#,
    ]);
    assert_eq!(out, json!([100, 250, 350, 100, 100]));
}

#[test]
fn scroll_origin_follows_writing_mode_and_flex_direction() {
    for (source, expected) in [
        (
            r#"<!doctype html><style>body{margin:0}main{width:100px;height:80px;overflow:auto;scrollbar-width:none;direction:rtl}div{flex-shrink:0;width:200px;height:160px}</style><main id=t><div id=c></div></main>"#,
            json!([200, 160, -100, 0, 0, 0]),
        ),
        (
            r#"<!doctype html><style>body{margin:0}main{width:100px;height:80px;overflow:auto;scrollbar-width:none;writing-mode:vertical-rl}div{flex-shrink:0;width:200px;height:160px}</style><main id=t><div id=c></div></main>"#,
            json!([200, 160, -100, 0, 0, 0]),
        ),
        (
            r#"<!doctype html><style>body{margin:0}main{width:100px;height:80px;overflow:auto;scrollbar-width:none;writing-mode:vertical-lr;direction:rtl}div{flex-shrink:0;width:200px;height:160px}</style><main id=t><div id=c></div></main>"#,
            json!([200, 160, 0, -80, 0, 0]),
        ),
        (
            r#"<!doctype html><style>body{margin:0}main{width:100px;height:80px;overflow:auto;scrollbar-width:none;direction:rtl;writing-mode:vertical-rl}div{flex-shrink:0;width:200px;height:160px}</style><main id=t><div id=c></div></main>"#,
            json!([200, 160, -100, -80, 0, 0]),
        ),
        (
            r#"<!doctype html><style>body{margin:0}main{width:100px;height:80px;overflow:auto;scrollbar-width:none;display:flex;flex-direction:row-reverse}div{flex-shrink:0;width:200px;height:160px}</style><main id=t><div id=c></div></main>"#,
            json!([200, 160, -100, 0, 0, 0]),
        ),
    ] {
        let out = json(&[
            "eval",
            "--html",
            source,
            "--script",
            r#"t.scrollTo(-200,-200);[t.scrollWidth,t.scrollHeight,t.scrollLeft,t.scrollTop,c.getBoundingClientRect().x,c.getBoundingClientRect().y]"#,
        ]);
        assert_eq!(out, expected, "{source}");
    }
}

#[test]
fn smooth_scroll_uses_frames_and_reports_interruption_per_scrollport() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>main{height:100px;overflow:auto;scroll-behavior:smooth}section{height:600px}</style>
 <main id=a><section></section></main><main id=b><section></section></main>
 <script>
 let results=[];
 (async()=>{
   const p=a.scrollTo({top:500}),q=b.scrollBy({top:280,behavior:'smooth'});
   results.push(a.scrollTop,b.scrollTop);
   const instant=a.scrollTo({top:90,behavior:'instant'});
   results.push(a.scrollTop,(await p).interrupted,(await instant).interrupted);
   results.push((await q).interrupted,b.scrollTop,a.scrollTop);
 })();
 </script>"#,
        "--wait-function",
        "results.length===8",
        "--script",
        "results",
    ]);
    assert_eq!(out, json!([0, 0, 90, true, false, false, 280, 90]));
}

#[test]
fn scroll_into_view_waits_for_the_last_animated_container() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>body{margin:0}main,section{height:100px;overflow:auto}div{height:300px}</style><main id=a><div></div><section id=b><div></div><p style="margin:0;height:100px" id=c></p></section></main>
 <script>let results=[];const p=c.scrollIntoView({behavior:'smooth'});results.push(a.scrollTop,b.scrollTop);p.then(r=>results.push(r.interrupted,a.scrollTop,b.scrollTop));</script>"#,
        "--wait-function",
        "results.length===5",
        "--script",
        "results",
    ]);
    assert_eq!(out, json!([0, 0, false, 300, 300]));
}

#[test]
fn child_window_constructors_and_layout_use_the_child_document() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><iframe id=f style="width:200px;height:100px;border:0"></iframe>"#,
        "--script",
        r#"let w=f.contentWindow,d=f.contentDocument;
 d.body.innerHTML='<style>body{margin:0}div{width:75vw;height:50vh;color:green}</style><div></div>';
 let node=d.querySelector('div'),c=new w.Comment('x'),txt=new w.Text('y'),s=w.getComputedStyle(node);
 let before=[s.width,s.height,s.color,node.getBoundingClientRect().width];
 f.style.width='320px';f.style.height='180px';
 [c.ownerDocument===d,txt.ownerDocument===d,txt.data,c.nodeType,w.Text===w.Text,before,s.width,s.height,node.getBoundingClientRect().height]"#,
    ]);
    assert_eq!(
        out,
        json!([
            true,
            true,
            "y",
            8,
            true,
            ["150px", "50px", "rgb(0, 128, 0)", 150],
            "240px",
            "90px",
            90
        ])
    );
}

#[test]
fn resolved_insets_use_containing_boxes_and_preserve_static_values() {
    for (source, expected) in [
        (
            r#"<!doctype html><body style="margin:0"><main style="position:relative;height:120px;width:200px;border:5px solid;padding:10px"><div style="anchor-name:--a;width:60px;height:25px"></div><div id=t style="width:40px;height:20px;margin:4px;"></div></main>"#,
            "auto",
        ),
        (
            r#"<!doctype html><body style="margin:0"><main style="position:relative;height:120px;width:200px;border:5px solid;padding:10px"><div style="anchor-name:--a;width:60px;height:25px"></div><div id=t style="width:40px;height:20px;margin:4px;position:absolute"></div></main>"#,
            "35px 162px 77px 10px",
        ),
        (
            r#"<!doctype html><body style="margin:0"><main style="position:relative;height:120px;width:200px;border:5px solid;padding:10px"><div style="anchor-name:--a;width:60px;height:25px"></div><div id=t style="width:40px;height:20px;margin:4px;position:absolute;top:20%;left:10px;right:40px"></div></main>"#,
            "28px 40px 84px 10px",
        ),
        (
            r#"<!doctype html><body style="margin:0"><main style="position:relative;height:120px;width:200px;border:5px solid;padding:10px"><div style="anchor-name:--a;width:60px;height:25px"></div><div id=t style="width:40px;height:20px;margin:4px;position:relative"></div></main>"#,
            "0px",
        ),
        (
            r#"<!doctype html><body style="margin:0"><main style="position:relative;height:120px;width:200px;border:5px solid;padding:10px"><div style="anchor-name:--a;width:60px;height:25px"></div><div id=t style="width:40px;height:20px;margin:4px;position:relative;top:20%;left:10px;right:40px"></div></main>"#,
            "24px 40px -24px 10px",
        ),
        (
            r#"<!doctype html><body style="margin:0"><main style="position:relative;height:120px;width:200px;border:5px solid;padding:10px"><div style="anchor-name:--a;width:60px;height:25px"></div><div id=t style="width:40px;height:20px;margin:4px;position:relative;bottom:10px;right:25%"></div></main>"#,
            "-10px 50px 10px -50px",
        ),
        (
            r#"<!doctype html><body style="margin:0"><main style="position:relative;height:120px;width:200px;border:5px solid;padding:10px"><div style="anchor-name:--a;width:60px;height:25px"></div><div id=t style="width:40px;height:20px;margin:4px;position:absolute;inset:0;margin:auto"></div></main>"#,
            "0px",
        ),
        (
            r#"<!doctype html><body style="margin:0"><main style="position:relative;height:120px;width:200px;border:5px solid;padding:10px"><div style="anchor-name:--a;width:60px;height:25px"></div><div id=t style="width:40px;height:20px;margin:4px;position:absolute;position-anchor:--a;top:anchor(bottom);left:anchor(right)"></div></main>"#,
            "35px 102px 77px 70px",
        ),
    ] {
        let out = json(&[
            "eval",
            "--html",
            source,
            "--script",
            "getComputedStyle(t).inset",
        ]);
        assert_eq!(out, json!(expected), "{source}");
    }
}
#[test]
fn resolved_logical_insets_stay_relative_to_the_unscrolled_containing_block() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><main id=port style="height:100px;width:200px;position:relative;overflow:auto"><div style="height:400px"></div><div id=t style="position:absolute;top:25%;left:10%;width:40px;height:10px;direction:rtl"></div></main>"#,
        "--script",
        "let s=getComputedStyle(t);let before=[s.insetInlineStart,s.top];port.scrollTop=40;[before,s.insetInline,s.insetBlock,s.top]",
    ]);
    assert_eq!(
        out,
        json!([["140px", "25px"], "140px 20px", "25px 65px", "25px"])
    );
}

#[test]
fn named_anchor_fallback_remeasures_and_preserves_inline_style() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>body{margin:0}main{width:180px;height:110px;position:relative}header{position:absolute;anchor-name:--ref;left:110px;top:20px;width:40px;height:30px}section{position:absolute;position-anchor:--ref;left:anchor(right);top:anchor(top);width:55px;height:25px;position-try-fallbacks:--stillwide,--before}@position-try --stillwide{width:45px}@position-try --before{inset:auto;right:anchor(left);top:anchor(bottom);width:75px}</style><main id=box><header></header><section id=t></section></main>"#,
        "--script",
        r#"let read=()=>[t.offsetLeft,t.offsetTop,t.offsetWidth];let v=read();box.style.width='240px';t.style.positionTryFallbacks='none';[v,read(),t.style.width]"#,
    ]);
    assert_eq!(out, json!([[35, 50, 75], [150, 20, 55], ""]));
}

#[test]
fn position_area_resolves_offsets_inside_tracks() {
    for (source, expected) in [
        (
            r#"<!doctype html><body style="margin:0"><main style="height:300px;width:400px;position:relative"><header style="anchor-name:--a;width:40px;height:30px;position:absolute;top:120px;left:100px"></header><section id=t style="position:absolute;position-anchor:--a;position-area:bottom;width:80px;height:50px;"></section></main>"#,
            json!([80, 150, "0px"]),
        ),
        (
            r#"<!doctype html><body style="margin:0"><main style="height:300px;width:400px;position:relative"><header style="anchor-name:--a;width:40px;height:30px;position:absolute;top:120px;left:100px"></header><section id=t style="position:absolute;position-anchor:--a;position-area:bottom;width:80px;height:50px;top:0;left:0"></section></main>"#,
            json!([0, 150, "0px"]),
        ),
        (
            r#"<!doctype html><body style="margin:0"><main style="height:300px;width:400px;position:relative"><header style="anchor-name:--a;width:40px;height:30px;position:absolute;top:120px;left:100px"></header><section id=t style="position:absolute;position-anchor:--a;position-area:bottom;width:80px;height:50px;inset:0"></section></main>"#,
            json!([80, 150, "0px"]),
        ),
        (
            r#"<!doctype html><body style="margin:0"><main style="height:300px;width:400px;position:relative"><header style="anchor-name:--a;width:40px;height:30px;position:absolute;top:120px;left:100px"></header><section id=t style="position:absolute;position-anchor:--a;position-area:bottom left;width:80px;height:50px;"></section></main>"#,
            json!([20, 150, "0px"]),
        ),
        (
            r#"<!doctype html><body style="margin:0"><main style="height:300px;width:400px;position:relative"><header style="anchor-name:--a;width:40px;height:30px;position:absolute;top:120px;left:100px"></header><section id=t style="position:absolute;position-anchor:--a;position-area:bottom left;width:80px;height:50px;top:0;left:0"></section></main>"#,
            json!([0, 150, "0px"]),
        ),
        (
            r#"<!doctype html><body style="margin:0"><main style="height:300px;width:400px;position:relative"><header style="anchor-name:--a;width:40px;height:30px;position:absolute;top:120px;left:100px"></header><section id=t style="position:absolute;position-anchor:--a;position-area:bottom center;width:80px;height:50px;"></section></main>"#,
            json!([80, 150, "0px"]),
        ),
        (
            r#"<!doctype html><body style="margin:0"><main style="height:300px;width:400px;position:relative"><header style="anchor-name:--a;width:40px;height:30px;position:absolute;top:120px;left:100px"></header><section id=t style="position:absolute;position-anchor:--a;position-area:bottom center;width:80px;height:50px;top:0;left:0"></section></main>"#,
            json!([100, 150, "0px"]),
        ),
        (
            r#"<!doctype html><body style="margin:0"><main style="height:300px;width:400px;position:relative"><header style="anchor-name:--a;width:40px;height:30px;position:absolute;top:120px;left:100px"></header><section id=t style="position:absolute;position-anchor:--a;position-area:top span-right;width:80px;height:50px;"></section></main>"#,
            json!([100, 70, "0px"]),
        ),
        (
            r#"<!doctype html><body style="margin:0"><main style="height:300px;width:400px;position:relative"><header style="anchor-name:--a;width:40px;height:30px;position:absolute;top:120px;left:100px"></header><section id=t style="position:absolute;position-anchor:--a;position-area:top span-right;width:80px;height:50px;top:0;left:0"></section></main>"#,
            json!([100, 0, "0px"]),
        ),
    ] {
        let out = json(&[
            "eval",
            "--html",
            source,
            "--script",
            r#"[t.offsetLeft,t.offsetTop,getComputedStyle(t).inset]"#,
        ]);
        assert_eq!(out, expected, "{source}");
    }
}
#[test]
fn overflowing_anchor_visibility_suppresses_ink_and_hit_testing_but_keeps_layout() {
    let source = r#"<!doctype html><style>body{margin:0}main{position:relative;width:150px;height:100px}header{anchor-name:--a;width:100px;height:80px}section{position:absolute;position-anchor:--a;position-area:bottom;position-visibility:no-overflow;width:100px;height:60px;background:red}</style><main><header></header><section id=t></section></main>"#;
    let out = json(&[
        "eval",
        "--html",
        source,
        "--script",
        "let y=t.offsetTop,hidden=document.elementFromPoint(45,90)===t;t.style.positionVisibility='always';let hit=document.elementFromPoint(45,90)===t,shifted=t.offsetTop;t.style.alignSelf='unsafe start';[y,hidden,hit,shifted,t.offsetTop]",
    ]);
    assert_eq!(out, json!([40, false, true, 40, 80]));
    let bytes = run(&["screenshot", "--html", source, "--viewport", "180x150"]);
    assert_eq!(
        image::load_from_memory(&bytes)
            .unwrap()
            .to_rgb8()
            .get_pixel(45, 90)
            .0,
        [255, 255, 255]
    );
}

#[test]
fn form_controls_follow_vertical_axes_and_author_appearance() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>textarea,select,input,progress{writing-mode:vertical-rl;display:block}</style><textarea>abc</textarea><input type=range><progress value=".3"></progress><select><option>hello</option></select><input type=checkbox style="appearance:none">"#,
        "--script",
        r#"[...document.body.children].map(e=>[e.offsetHeight>e.offsetWidth,e.offsetWidth===0,getComputedStyle(e).appearance])"#,
    ]);
    assert_eq!(
        out,
        json!([
            [true, false, "auto"],
            [true, false, "auto"],
            [true, false, "auto"],
            [true, false, "auto"],
            [false, true, "none"]
        ])
    );
}

#[test]
fn gauges_share_paint_for_static_and_live_pages() {
    let markup = r#"<!doctype html><style>body{margin:0}progress{display:block;width:100px;height:20px}#v,#r{writing-mode:vertical-rl;height:100px;width:20px}#r{direction:rtl}#hidden{appearance:none}</style><progress value=".3"></progress><progress id=v value=".3"></progress><progress id=r value=".3"></progress><progress id=hidden value=".3"></progress>"#;
    for html in [
        markup.to_owned(),
        format!("{markup}<script>v.value=.3</script>"),
    ] {
        let bytes = run(&["screenshot", "--html", &html, "--viewport", "120x250"]);
        let im = image::load_from_memory(&bytes).unwrap().to_rgb8();
        let pixel = |x, y| im.get_pixel(x, y).0;
        let accent = pixel(10, 10);
        assert!(accent[2] > accent[0] && accent[1] > accent[0]);
        assert_eq!(pixel(10, 30), accent);
        assert_ne!(pixel(10, 100), accent);
        assert_ne!(pixel(10, 130), accent);
        assert_eq!(pixel(10, 210), accent);
        assert_eq!(pixel(10, 230), [255, 255, 255]);
    }
}

#[test]
fn authored_progress_background_suppresses_the_native_gauge() {
    let source = r#"<!doctype html><body style="margin:0"><progress value=".5" style="display:block;width:100px;height:20px;background:lime"></progress>"#;
    let bytes = run(&["screenshot", "--html", source, "--viewport", "120x40"]);
    let image = image::load_from_memory(&bytes).unwrap().to_rgb8();
    assert_eq!(image.get_pixel(30, 10).0, [0, 255, 0]);
}

#[test]
fn position_area_anchor_offsets_are_measured_from_the_selected_track() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><main style="position:relative;width:300px;height:200px"><header style="anchor-name:--a;margin-left:80px;width:40px;height:70px"></header><section id=t style="position:absolute;position-anchor:--a;position-area:bottom right;left:anchor(right);top:anchor(bottom);width:30px;height:25px"></section></main>"#,
        "--script",
        "[t.offsetLeft,t.offsetTop,getComputedStyle(t).inset]",
    ]);
    assert_eq!(out, json!([120, 70, "0px"]));
}

#[test]
fn anchored_position_stays_stable_when_the_original_side_becomes_available() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>
 main{position:relative;width:300px;height:400px}
 header{position:relative;top:100px;left:100px;width:100px;height:100px;anchor-name:--a}
 section{position:absolute;position-anchor:--a;position-area:top center;position-try-fallbacks:flip-block;width:100px;height:200px}
 </style><main id=box><header id=a></header><section id=t></section></main>
 <script>
 const results=[];
 requestAnimationFrame(()=>{
  results.push(t.offsetTop);
  requestAnimationFrame(()=>{
    box.style.height="600px";a.style.top="210px";
    results.push(t.offsetTop);
    t.style.positionTryFallbacks="none";results.push(t.offsetTop);
  });
 });
 </script>"#,
        "--wait-function",
        "results.length===3",
        "--script",
        "results",
    ]);
    assert_eq!(out, json!([200, 310, 10]));
}

#[test]
fn detached_subtree_roots_survive_clone_move_detach_and_shadow_boundaries() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><main></main><aside></aside>"#,
        "--script",
        r#"let root=document.createElement('article'),end=root;
 for(let i=0;i<2500;i++){const el=document.createElement('div');end.appendChild(el);end=el}
 let leaf=document.createTextNode('last');end.append(leaf);
 const clone=root.cloneNode(true);
 let log=[leaf.getRootNode()===root,clone.textContent,clone.firstChild.getRootNode()===clone];
 const host=document.querySelector('main'),shadow=host.attachShadow({mode:'open',clonable:true});
 shadow.append(root);
 log.push(leaf.getRootNode()===shadow,leaf.getRootNode({composed:true})===document,leaf.isConnected);
 try{root.append(host)}catch(e){log.push(e.name)}
 const copy=host.cloneNode(true);
 log.push(copy.shadowRoot.firstChild.getRootNode()===copy.shadowRoot,copy.shadowRoot.textContent);
 document.querySelector('aside').append(root);log.push(leaf.getRootNode()===document);
 root.remove();log.push(leaf.getRootNode()===root,leaf.isConnected);log"#,
    ]);
    assert_eq!(
        out,
        json!([
            true,
            "last",
            true,
            true,
            true,
            true,
            "HierarchyRequestError",
            true,
            "last",
            true,
            true,
            false
        ])
    );
}
#[test]
fn template_contents_retain_a_separate_root_through_cloning() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html><template id=t><b>first</b><template><i>inner</i></template><b>last</b></template>",
        "--script",
        "let a=t.cloneNode(true),c=a.content,n=c.children[1].content;[c.children.length,c.firstChild.textContent,c.lastChild.textContent,n.textContent,c.firstChild.getRootNode()===c,n.firstChild.getRootNode()===n]",
    ]);
    assert_eq!(out, json!([3, "first", "last", "inner", true, true]));
}

#[test]
fn caret_at_viewport_point_uses_rendered_offsets_and_shadow_boundaries() {
    for (html, script, expected) in [
        (
            r#"<!doctype html><body style="margin:0"><div id=t style="font:16px/20px monospace">ABCDEF</div>"#,
            r#"let a=document.caretPositionFromPoint(19,10),r=document.caretRangeFromPoint(19,10);[a instanceof CaretPosition,a.offsetNode===t.firstChild,a.offset,Math.round(a.getClientRect().x),r.collapsed,r.startOffset,document.caretPositionFromPoint(-1,0)===null]"#,
            json!([true, true, 2, 19, true, 2, true]),
        ),
        (
            r#"<!doctype html><body style="margin:0"><textarea id=t style="height:140px;width:180px;font:20px/20px monospace">HELLO</textarea>"#,
            r#"let a=document.caretPositionFromPoint(90,105);[a.offsetNode===t,a.offset,a.getClientRect()?.width]"#,
            json!([true, 5, 0]),
        ),
        (
            r#"<!doctype html><body style="margin:0"><div id=t></div>"#,
            r#"let s=t.attachShadow({mode:'open'});s.innerHTML='<p style="font:16px/20px monospace;margin:0">ABCDEF</p>';let a=document.caretPositionFromPoint(19,10),b=document.caretPositionFromPoint(19,10,{shadowRoots:[s]});[a.offsetNode===document.body,a.offset,b.offsetNode===s.firstChild.firstChild,b.offset]"#,
            json!([true, 0, true, 2]),
        ),
    ] {
        let out = json(&["eval", "--html", html, "--script", script]);
        assert_eq!(out, expected, "{html}");
    }
}

#[test]
fn svg_caret_uses_viewbox_and_per_glyph_coordinates() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><body style="margin:0"><svg style="display:block" width="300" height="300" viewBox="0 0 100 100"><text id=t x="10 10" y="25 55" style="font:12px monospace">AB</text></svg>"#,
        "--script",
        r#"[21,51].map(y=>{let p=document.caretPositionFromPoint(33,y*3);return [p.offsetNode===t.firstChild,p.offset]})"#,
    ]);
    assert_eq!(out, json!([[true, 0], [true, 1]]));
}

#[test]
fn selection_replacement_notifies_only_for_new_endpoints() {
    let html = r#"<!doctype html><div id=t>A<span style="user-select:none">B</span>C</div><script>
 let results=[],changes=0,s=getSelection();
 document.addEventListener('selectionchange',()=>changes++);
 s.selectAllChildren(t);
 let first=s.getRangeAt(0);
 setTimeout(()=>{s.selectAllChildren(t);setTimeout(()=>results=[changes,s.toString(),first===s.getRangeAt(0),s.getRangeAt(0).toString()],20)},20)
 </script>"#;
    let out = json(&[
        "eval",
        "--html",
        html,
        "--wait-function",
        "results.length===4",
        "--script",
        "results",
    ]);
    assert_eq!(out, json!([1, "AC", false, "ABC"]));
}
#[test]
fn selection_move_tracks_visual_rtl_boundaries_and_rejects_doctypes() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><div id=t dir=ltr>Hello אבגדהו World</div><div id=e contenteditable>test</div>"#,
        "--script",
        r#"let s=getSelection(),moves=[];for(let [offset,dir] of [[4,"right"],[11,"left"],[7,"right"],[14,"left"]]){s.collapse(t.firstChild,offset);for(let i=0;i<3;i++)s.modify("move",dir,"character");moves.push(s.focusOffset)}s.collapse(e,0);moves.push(document.activeElement===e);for(let fn of ["collapse","extend"]){try{s[fn](document.doctype,0)}catch(err){moves.push(err.name)}}moves"#,
    ]);
    assert_eq!(
        out,
        json!([
            11,
            4,
            14,
            7,
            true,
            "InvalidNodeTypeError",
            "InvalidNodeTypeError"
        ])
    );
}
#[test]
fn shadow_field_change_targets_the_document() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><main id=host></main><script>
 const seen=[],root=host.attachShadow({mode:'open'});root.innerHTML='<input value=abcdef>';
 document.addEventListener('selectionchange',ev=>seen.push([ev.target===document,ev.bubbles]));
 root.firstChild.setSelectionRange(1,3);
 </script>"#,
        "--wait-function",
        "seen.length>0",
        "--script",
        "seen",
    ]);
    assert_eq!(out, json!([[true, false]]));
}

#[test]
fn hit_stack_follows_paint_order_and_respects_tree_boundaries() {
    for (html, script, expected) in [
        (
            r#"<!doctype html><style>body{margin:0;min-height:400px}div{position:absolute;left:10px;top:10px;width:100px;height:100px}#skip{pointer-events:none;z-index:4}#front{z-index:3;transform:translateX(10px)}</style><div id=back></div><div id=front></div><div id=skip></div>"#,
            r#"let hit=x=>document.elementsFromPoint(x,20).map(n=>n.id||n.tagName);[hit(40),hit(15),hit(-1)]"#,
            json!([
                ["front", "back", "BODY", "HTML"],
                ["back", "BODY", "HTML"],
                []
            ]),
        ),
        (
            r#"<!doctype html><style>body{margin:0}</style><div id=host></div>"#,
            r#"let root=host.attachShadow({mode:"closed"});root.innerHTML='<article style="height:50px"></article>';[document.elementFromPoint(10,15)===host,document.elementsFromPoint(10,15).map(n=>n.id||n.tagName),root.elementFromPoint(10,15)===root.firstChild,root.elementsFromPoint(10,15).includes(root.firstChild)]"#,
            json!([true, ["host", "BODY", "HTML"], true, true]),
        ),
        (
            r#"<!doctype html><body style="margin:0"><svg width="100" height="100"><rect id=b width="90" height="90"/><circle id=f cx="50" cy="50" r="20"/></svg>"#,
            r#"document.elementsFromPoint(50,50).map(n=>n.id||n.tagName)"#,
            json!(["f", "b", "svg", "BODY", "HTML"]),
        ),
    ] {
        let out = json(&["eval", "--html", html, "--script", script]);
        assert_eq!(out, expected, "{html}");
    }
}

#[test]
fn svg_graphics_share_transforms_for_bounds_and_pointer_hits() {
    let source = r#"<!doctype html><style>body{margin:0}#g{pointer-events:bounding-box}#off{pointer-events:none}#c{transform:translateX(10px)}</style><svg width="240" height="120" viewBox="0 0 100 60"><g id=g transform="translate(10 0)"><rect id=c x="5" y="5" width="30" height="20" fill="blue"/><rect id=off x="15" y="5" width="10" height="10" fill="red"/></g></svg>"#;
    let out = json(&[
        "eval",
        "--html",
        source,
        "--script",
        r#"let r=q=>[q.x,q.y,q.width,q.height].map(Math.round);[r(c.getBBox()),r(g.getBBox()),r(c.getBoundingClientRect()),document.elementsFromPoint(76,18).map(e=>e.id||e.localName)]"#,
    ]);
    assert_eq!(
        out,
        json!([
            [5, 5, 30, 20],
            [15, 5, 30, 20],
            [70, 10, 60, 40],
            ["c", "g", "svg", "body", "html"]
        ])
    );
    let bytes = run(&["screenshot", "--html", source, "--viewport", "250x140"]);
    let im = image::load_from_memory(&bytes).unwrap().to_rgb8();
    assert_eq!(im.get_pixel(110, 38).0, [0, 0, 255]);
    assert_eq!(im.get_pixel(40, 38).0, [255, 255, 255]);
}

#[test]
fn stroke_hit_testing_and_image_maps_do_not_claim_the_entire_shape() {
    let source = r#"<!doctype html><style>body{margin:0}img,svg{display:block}#curve{width:100px;height:100px;border-radius:50%}</style>
 <svg width="100" height="100"><path id=p d="M10 10H90V90H10Z" fill="none" stroke="blue" stroke-width="6"/></svg>
 <img id=im width=120 height=60 usemap='#parts'><map name=parts><area id=a shape=rect coords="0,0,20,20"><area id=b shape=circle coords="50,20,10"><area id=c shape=poly coords="70,0 100,0 100,40 70,40"></map>
 <div id=curve></div>"#;
    let out = json(&[
        "eval",
        "--html",
        source,
        "--script",
        r#"[[10,20],[50,50],[10,110],[50,120],[80,120],[110,145],[1,161],[50,210]].map(([x,y])=>{const e=document.elementFromPoint(x,y);return e.id||e.localName})"#,
    ]);
    assert_eq!(
        out,
        json!(["p", "svg", "a", "b", "c", "im", "body", "curve"])
    );
}

#[test]
fn svg_text_ranges_follow_clusters_and_transforms() {
    let source = r#"<!doctype html><style>body{margin:0}</style><svg width="300" height="120"><text id=t transform="translate(8 0) scale(2)" x="10" y="40">A😀BC</text></svg>"#;
    let out = json(&[
        "eval",
        "--html",
        source,
        "--script",
        r#"let r=document.createRange(),n=t.firstChild,b=t.getBoundingClientRect();
        const box=(a,z)=>{r.setStart(n,a);r.setEnd(n,z);return r.getBoundingClientRect()};
        let full=box(0,n.length), middle=box(1,3), single=box(1,2), caret=box(3,3);
        [Math.round(full.x),full.width>0,Math.abs(full.width-b.width)<.1,middle.width>0,middle.width<full.width,single.width==middle.width,Math.abs(caret.x-middle.right)<.1,caret.width]"#,
    ]);
    assert_eq!(out, json!([28, true, true, true, true, true, true, 0]));
}

#[test]
fn orthogonal_block_fits_inline_contents_and_respects_min_and_max() {
    let source = r#"<!doctype html><style>body{margin:0}section{height:200px;width:200px}div{writing-mode:vertical-lr; border:2px solid}b{display:inline-block;height:42px;width:20px}#d{writing-mode:horizontal-tb}#d b{width:35px;height:22px}</style><section><div id=a><b></b></div><div id=b style="min-height:65px"><b></b></div><div id=c style="max-height:33px"><b></b></div></section><section style="writing-mode:vertical-rl"><div id=d><b></b></div></section><section style="height: auto"><div id=e><b></b></div></section>"#;
    let out = json(&[
        "eval",
        "--html",
        source,
        "--script",
        "[a.offsetHeight,b.offsetHeight,c.offsetHeight,d.offsetWidth,e.offsetHeight]",
    ]);
    assert_eq!(out, json!([46, 69, 37, 39, 46]));
}

#[test]
fn directional_override_reorders_glyphs_without_inserting_dom_characters() {
    let source = r#"<!doctype html><style>main{font:24px monospace}</style><main><bdo id=b dir=rtl>abcd</bdo> <span id=s style="direction:rtl;unicode-bidi:embed">abcd</span></main>"#;
    let out = json(&[
        "eval",
        "--html",
        source,
        "--script",
        r#"
        const x=(e,i)=>{let r=document.createRange();r.setStart(e.firstChild,i);r.setEnd(e.firstChild,i+1);return r.getBoundingClientRect().x};
        [b.textContent,b.firstChild.length,x(b,0)>x(b,3),x(s,0)<x(s,3),x(b,0)<x(s,0)]
    "#,
    ]);
    assert_eq!(out, json!(["abcd", 4, true, true, true]));
}

#[test]
fn orthogonal_percentages_have_a_basis_even_below_an_auto_block() {
    let source = r#"<!doctype html><style>body{margin:0}div{writing-mode:vertical-rl;height:50%}section{height:auto}#b{max-height:120px}#c{height:120px;overflow:auto}#d{height:120px}</style><section><div id=a>Hi</div></section><section id=b><div id=e>Hi</div></section><section id=c><section><div id=f>Hi</div></section></section><section id=d><section><div id=g>Hi</div></section></section>"#;
    let out = json(&[
        "eval",
        "--html",
        source,
        "--script",
        "[a.offsetHeight===innerHeight/2,e.offsetHeight,f.offsetHeight===innerHeight/2,g.offsetHeight===innerHeight/2]",
    ]);
    assert_eq!(out, json!([true, 60, true, true]));
}

#[test]
fn rtl_paragraph_does_not_hang_a_space_inside_an_embedded_run() {
    let source = r#"<!doctype html><style>div{width:260px;font:24px serif}span{direction:ltr;unicode-bidi:bidi-override}</style><div id=a dir=rtl>&gt; <span>abcd &gt; &#x5d0;&#x5d1;&#x5d2;&#x5d3;</span> &gt;</div><div id=b dir=rtl>&#x202d;&lt; abcd &gt; &#x5d0;&#x5d1;&#x5d2;&#x5d3; &lt;&#x202c;</div>"#;
    let out = json(&[
        "eval",
        "--html",
        source,
        "--script",
        r#"
        const right=e=>{let r=document.createRange();r.selectNodeContents(e);return Math.round(r.getBoundingClientRect().right)};
        [right(a),right(b),Math.round(b.getBoundingClientRect().right)]"#,
    ]);
    assert_eq!(out, json!([268, 268, 268]));
}

#[test]
fn empty_directional_spans_and_plaintext_paragraphs() {
    let source = r#"<!doctype html><style>div{font:18px/24px monospace;width:250px;unicode-bidi:plaintext}</style>
    <div id=a><span dir=rtl></span></div><div id=b><bdo dir=ltr> </bdo></div>
    <div id=c><span>abc<br>&#x5d0;</span></div><div id=d>&#x5d0;<br>abc</div>"#;
    let out = json(&[
        "eval",
        "--html",
        source,
        "--script",
        r#"
     const left=n=>{let r=document.createRange();r.selectNodeContents(n);return r.getBoundingClientRect().left};
     [a.offsetHeight,b.offsetHeight,left(c.firstChild.firstChild)<20,left(c.firstChild.lastChild)>200,left(d.firstChild)>200,left(d.lastChild)<20]"#,
    ]);
    assert_eq!(out, json!([0, 0, true, true, true, true]));
}

#[test]
fn orthogonal_padding_uses_the_outer_inline_basis() {
    let source = r#"<!doctype html><style>section{width:240px;height:150px}main{writing-mode:vertical-rl;padding:10%}aside{float:left}aside div{writing-mode:vertical-lr;display:flex;padding:25%}</style><section><main id=m></main></section><aside><div id=d></div></aside>"#;
    let out = json(&[
        "eval",
        "--html",
        source,
        "--script",
        "[m.offsetWidth,m.offsetHeight,d.offsetWidth,d.offsetHeight]",
    ]);
    assert_eq!(out, json!([48, 48, 0, 0]));
}

#[test]
fn fetch_text_stream_uses_the_live_body_and_respects_locks() {
    let out = json(&[
        "eval",
        "--html",
        "<title>Body</title>",
        "--script",
        r#"(async()=>{
        const read=async s=>{let text="";for await(let part of s)text+=part;return text};
        const r=new Response(new ReadableStream({start(c){c.enqueue(new Uint8Array([0xef,0xbb]));c.enqueue(new Uint8Array([0xbf,65,0xc3]));c.enqueue(new Uint8Array([0xa9]));c.close()}}));
        const s=r.textStream(), used=r.bodyUsed;
        const q=new Request("https://example.test/",{method:"POST",body:"ok"});
        let reader=q.body.getReader(), locked=false, consumed=false;
        try{q.textStream()}catch(e){locked=e instanceof TypeError}
        reader.releaseLock();
        const value=await read(q.textStream());
        try{q.textStream()}catch(e){consumed=e instanceof TypeError}
        const n=new Response(null);
        return [used,await read(s),locked,value,consumed,await read(n.textStream()),await read(n.textStream()),n.bodyUsed];
    })()"#,
    ]);
    assert_eq!(out, json!([true, "Aé", true, "ok", true, "", "", false]));
}

#[test]
fn headers_validate_bytes_before_reading_more_properties_and_json_preserves_surrogates() {
    let out = json(&[
        "eval",
        "--html",
        "<title>ByteString</title>",
        "--script",
        r#"(async()=>{
        let reads=0, errors=0;
        for(const input of [{get ["\u1234"](){reads++;return "v"}},{a:"\u1234",get next(){reads++;return "v"}}]){
            try{new Headers(input)}catch(e){if(e instanceof TypeError)errors++}
        }
        return [reads,errors,new URLSearchParams({"\u1234":"ok"}).get("\u1234"),await Response.json("\udc00").text()];
    })()"#,
    ]);
    assert_eq!(out, json!([0, 2, "ok", "\"\\udc00\""]));
}

#[test]
fn emphasis_marks_and_ruby_share_annotation_bands_without_changing_base_width() {
    let source = r#"<!doctype html><style>body{margin:0;font:24px/80px monospace}#a{text-emphasis:"X" red}rt{color:blue}#low{ruby-position:under}</style><div><span id=a>A B</span></div><div><ruby id=low>A<rp>(</rp><rt id=r>X</rt><rp>)</rp></ruby><span id=b>A</span></div>"#;
    let out = json(&[
        "eval",
        "--html",
        source,
        "--script",
        r#"let rect=n=>n.getBoundingClientRect();[getComputedStyle(a).textEmphasisColor,getComputedStyle(r).fontSize,Math.abs(rect(low).width-rect(b).width)<.1,rect(r).width>0,rect(r).y>rect(b).y]"#,
    ]);
    assert_eq!(out, json!(["rgb(255, 0, 0)", "12px", true, true, true]));
    let bytes = run(&["screenshot", "--html", source, "--viewport", "100x160"]);
    let image = image::load_from_memory(&bytes).unwrap().to_rgb8();
    let mut red = [0; 3];
    let mut blue = 0;
    for (x, y, p) in image.enumerate_pixels() {
        if p[0] > p[2] && p[2] < 128 {
            assert!(y < 40);
            red[(x / 15).min(2) as usize] += 1;
        }
        if p[2] > p[0] && p[0] < 128 {
            assert!(y > 120);
            blue += 1;
        }
    }
    assert!(
        red[0] > 0 && red[1] == 0 && red[2] > 0 && blue > 0,
        "{red:?} {blue}"
    );
}

#[test]
fn decoration_colour_and_thickness_propagate_across_transparent_children() {
    let source = r#"<!doctype html><style>
        body{margin:0;font:20px/1 monospace}
        div{background:red;width:40px;height:20px;overflow:hidden;color:transparent;text-decoration:solid blue line-through;text-decoration-thickness:200%;text-decoration-skip-ink:none}
        #d{text-decoration:green double underline;text-decoration-thickness:3px;width:100px;height:40px;background:white;color:transparent}
        </style><div>A<span>BCD</span></div><div id=d>Abcd</div>"#;
    let bytes = run(&["screenshot", "--html", source, "--viewport", "110x65"]);
    let image = image::load_from_memory(&bytes).unwrap().to_rgb8();
    for x in [3, 15, 28, 38] {
        for y in [2, 10, 17] {
            assert_eq!(image.get_pixel(x, y).0, [0, 0, 255], "{x},{y}");
        }
    }
    let rows: Vec<_> = (20..60)
        .filter(|&y| image.get_pixel(8, y).0 == [0, 128, 0])
        .collect();
    assert_eq!(rows.len(), 6);
    assert!(rows[3] > rows[2] + 1);
}

#[test]
fn decoration_insets_are_shared_by_adjacent_runs_and_marks_skip_punctuation() {
    let source = r#"<!doctype html><style>body{margin:0;font:20px/60px monospace}u{text-decoration-inset:10px;text-decoration:underline blue 4px;text-decoration-skip-ink:none}div{text-emphasis:'X' red}</style><u>A<span>BC</span>D</u><div>A.B</div>"#;
    let bytes = run(&["screenshot", "--html", source, "--viewport", "90x130"]);
    let image = image::load_from_memory(&bytes).unwrap().to_rgb8();
    let blue = |x| (0..60).any(|y| image.get_pixel(x, y).0 == [0, 0, 255]);
    assert_eq!(
        [4, 11, 17, 30, 37, 42].map(blue),
        [false, true, true, true, true, false]
    );
    let red = |x| {
        (60..90).any(|y| {
            let p = image.get_pixel(x, y);
            p[0] > p[2] && p[2] < 150
        })
    };
    assert!((0..12).any(red) && !(12..24).any(red) && (24..36).any(red));
}

#[test]
fn ruby_reserves_space_and_accumulates_relative_offsets() {
    let source = r#"<!doctype html><style>body{margin:0;font:20px/1 monospace}ruby,rt{position:relative}#h{ruby-position:under}#b{ruby-position:over}</style>
    <div id=d><ruby id=g>x<rt id=a>longer</rt></ruby><ruby id=h>y<rt id=b>longer</rt></ruby></div>"#;
    let out = json(&[
        "eval",
        "--html",
        source,
        "--script",
        r#"
     let rect=n=>n.getBoundingClientRect();let before=rect(a);
     let values=[d.offsetHeight>=39,before.right<=rect(b).left+.1,before.y<rect(g).y,rect(b).y>rect(h).y];
     g.style.left='24px';a.style.left='10px';a.style.top='-4px';let after=rect(a);
     values.concat(Math.round(after.x-before.x),Math.round(after.y-before.y))"#,
    ]);
    assert_eq!(out, json!([true, true, true, true, 34, -4]));
}

#[test]
fn svg_hit_testing_intersects_clipped_group_and_child_silhouettes() {
    let source = r##"<!doctype html><style>body{margin:0}#blocked{clip-path:url(#triangle)}</style>
    <svg id=s width="250" height="100">
    <defs><circle id=c cx="40" cy="40" r="36" pointer-events="bounding-box"/>
    <clipPath id=limit><use href="#c" x="10"/></clipPath>
    <clipPath id=triangle clipPathUnits="objectBoundingBox"><polygon points="0,0 1,0 0,1"/></clipPath></defs>
    <g transform="translate(10 0)" clip-path="url(#limit)"><rect id=a width="100" height="100" fill="red"/></g>
    <rect id=blocked x="130" width="100" height="100" fill="blue"/></svg>"##;
    let out = json(&[
        "eval",
        "--html",
        source,
        "--script",
        r#"
        let hit=(x,y)=>document.elementFromPoint(x,y).id;
        let v=[hit(60,40),hit(30,10),hit(145,15),hit(210,80)];
        blocked.style.clipPath='none';v.concat(hit(210,80))
    "#,
    ]);
    assert_eq!(out, json!(["a", "s", "blocked", "s", "blocked"]));
}

#[test]
fn css_clip_paths_apply_to_descendants_in_local_coordinates() {
    let source = r##"<!doctype html><style>body{margin:0}main{transform:translateX(10px);width:100px;height:100px;clip-path:circle(45%)}section{width:100px;height:100px;clip-path:polygon(0 0,100% 0,0 100%)}div{width:100%;height:100%}</style><main><div id=a></div></main><section><div id=b></div></section>"##;
    let out = json(&[
        "eval",
        "--html",
        source,
        "--script",
        r#"
        [[12,4],[60,50],[10,110],[90,190]].map(([x,y])=>document.elementFromPoint(x,y).id)
    "#,
    ]);
    assert_eq!(out, json!(["", "a", "b", ""]));
}

#[test]
fn text_clip_hit_testing_uses_glyph_outlines_and_tspan_positions() {
    let source = r##"<!doctype html><style>body{margin:0}</style>
      <svg width=120 height=60 font-family="monospace" font-size="40">
        <clipPath id=letters><text id=t y=48><tspan x="5 75">OO</tspan></text></clipPath>
        <rect id=r width=120 height=60 clip-path="url(#letters)"/>
      </svg>"##;
    let out = json(&[
        "eval",
        "--html",
        source,
        "--script",
        r#"
        let hit=x=>document.elementFromPoint(x,34)===r;
        let count=x=>Array.from({length:25},(_,i)=>hit(x+i)).filter(Boolean).length;
        [getComputedStyle(t).fontSize,count(5)>0,count(75)>0,hit(17),hit(55)]
    "#,
    ]);
    assert_eq!(out, json!(["40px", true, true, false, false]));
}

#[test]
fn transition_pseudo_styles_keep_names_separate_and_inherit_timing() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>
        :root::before{color:blue;animation-duration:9s}
        :root::view-transition-group(card){animation-duration:4s;animation-fill-mode:forwards}
        ::view-transition-old(*){opacity:0.25}
        ::view-transition-old(card){opacity:0.5}
    </style><body>"#,
        "--script",
        r#"
       const css=s=>getComputedStyle(document.documentElement,'::view-transition-'+s);
       [css('group(root)').animationDuration,css('group(card)').animationDuration,
       css('old(card)').animationDuration,css('new(card)').animationFillMode,
       css('old(card)').opacity,css('old(other)').opacity,css('image-pair(card)').position]"#,
    ]);
    assert_eq!(
        out,
        json!(["0.25s", "4s", "4s", "forwards", "0.5", "0.25", "absolute"])
    );
}

#[test]
fn paused_view_transition_can_paint_old_and_live_elements_on_independent_layers() {
    let source = r#"<!doctype html><style>
      body{margin:0} #one,#two{position:absolute;top:10px;width:24px;height:24px;background:red}
      #one{view-transition-name:one;left:10px}
      #two{view-transition-name:two;left:50px}
      ::view-transition {background:lime}
      ::view-transition-group(*) {animation-play-state:paused}
      ::view-transition-group(root) {opacity:0}
      ::view-transition-old(*) {animation:none;opacity:0}
      ::view-transition-new(*) {animation:none;opacity:1}
      ::view-transition-old(one) {opacity:1}
      ::view-transition-new(one) {opacity:0}
    </style><body><div id=one></div><div id=two></div><script>
      document.startViewTransition(()=>{one.style.background=two.style.background='blue';one.style.left='82px'})
    </script>"#;
    let png = run(&[
        "screenshot",
        "--html",
        source,
        "--viewport",
        "120x70",
        "--animations",
        "run",
    ]);
    let image = image::load_from_memory(&png).unwrap().to_rgb8();
    assert_eq!(
        [20, 60, 90].map(|x| image.get_pixel(x, 20).0),
        [[255, 0, 0], [0, 0, 255], [0, 255, 0]]
    );
}

#[test]
fn transition_filters_capture_hits_and_preserves_the_unshared_document() {
    let html = r#"<!doctype html><style>
        html{view-transition-name:none} body{margin:0;background:gold}
        #target{width:40px;height:40px;background:blue;position:relative;left:100px}
        html:active-view-transition #target{view-transition-name:card;view-transition-class:important}
        ::view-transition{pointer-events:none}
        ::view-transition-group(*){animation-play-state:paused}
        ::view-transition-group(card){pointer-events:auto}
        ::view-transition-old(card.important){opacity:1;animation:none;border:4px solid red}
        ::view-transition-old(*){opacity:0} ::view-transition-new(*){animation:none;opacity:0}
        </style><div id=target></div>
        <script>void target.offsetHeight;let transition=document.startViewTransition(()=>target.style.left="0px");</script>"#;
    let out = json(&[
        "eval",
        "--html",
        html,
        "--script",
        r#"
      const at=x=>document.elementFromPoint(x,20).localName;
      [at(20),at(120),getComputedStyle(target).viewTransitionName]
    "#,
    ]);
    assert_eq!(out, json!(["body", "html", "card"]));
    let bytes = run(&[
        "screenshot",
        "--html",
        html,
        "--animations",
        "run",
        "--viewport",
        "180x80",
    ]);
    let im = image::load_from_memory(&bytes).unwrap().to_rgb8();
    assert_eq!(
        [10, 101, 122].map(|x| im.get_pixel(x, 20).0),
        [[255, 215, 0], [255, 0, 0], [0, 0, 255]]
    );
}

#[test]
fn canvas_transfers_are_atomic_and_keep_bitmap_pixels() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html><canvas></canvas>",
        "--script",
        r##"
        (() => {
          const failures=[];
          const err=fn=>{try{fn();failures.push(false)}catch(e){failures.push(e.name)}};
          const el=document.querySelector("canvas");
          el.getContext("2d");
          err(()=>el.transferControlToOffscreen());
          const src=new OffscreenCanvas(8,4);
          err(()=>structuredClone({src,fn(){}},{transfer:[src]}));
          const copy=structuredClone([src,src],{transfer:[src]});
          err(()=>src.getContext("2d"));
          const c=copy[0], x=c.getContext('2d');
          err(()=>structuredClone(c,{transfer:[c]}));
          x.fillStyle="red";x.fillRect(0,0,8,4);
          const image=c.transferToImageBitmap();
          const saved=structuredClone(image);
          const moved=structuredClone(image,{transfer:[image]});
          saved.close();
          x.drawImage(moved,0,0);
          return [failures,src.width,copy[0]===copy[1],c.width,c.height,image.width,moved.width,...x.getImageData(0,0,1,1).data];
        })()"##,
    ]);
    assert_eq!(
        out,
        json!([
            [
                "InvalidStateError",
                "DataCloneError",
                "InvalidStateError",
                "InvalidStateError"
            ],
            0,
            true,
            8,
            4,
            0,
            8,
            255,
            0,
            0,
            255
        ])
    );
}

#[test]
fn offscreen_canvas_and_bitmap_cross_workers_without_leaking_private_ports() {
    let out = json(&[
        "eval",
        "--wait-until",
        "networkidle",
        "--html",
        "<!doctype html><canvas width=8 height=4></canvas>",
        "--script",
        r##"
        (async()=>{
          const source="onmessage=e=>{const c=e.data,ctx=c.getContext('2d');ctx.fillStyle='lime';ctx.fillRect(0,0,c.width,c.height);const img=c.transferToImageBitmap();postMessage([e.ports.length,img,img],[img]);}";
          const worker=new Worker(URL.createObjectURL(new Blob([source],{type:'text/javascript'})));
          const el=document.querySelector("canvas"), off=el.transferControlToOffscreen();
          const received=new Promise((r,j)=>{worker.onmessage=e=>r(e);worker.onerror=j});
          worker.postMessage(off,[off]);
          const e=await received;
          const [count,img,again]=e.data;
          const ctx=new OffscreenCanvas(8,4).getContext('2d');
          ctx.drawImage(img,0,0);
          worker.terminate();
          return [off.width,count,e.ports.length,img.width,img.height,img===again,...ctx.getImageData(0,0,1,1).data];
        })()"##,
    ]);
    assert_eq!(out, json!([0, 0, 0, 8, 4, true, 0, 255, 0, 255]));
}

#[test]
fn worker_draws_refresh_the_placeholder_canvas() {
    let result = json(&[
        "eval",
        "--wait-until",
        "networkidle",
        "--html",
        "<!doctype html><canvas width=6 height=4></canvas>",
        "--script",
        r##"(async()=>{const el=document.querySelector("canvas"),src=el.transferControlToOffscreen();const code="onmessage=e=>{const x=e.data.getContext('2d');x.fillStyle='red';x.fillRect(0,0,6,4);setTimeout(()=>postMessage('ready'),5)}";const worker=new Worker(URL.createObjectURL(new Blob([code],{type:"text/javascript"})));let done=new Promise((resolve,reject)=>{worker.onmessage=resolve;worker.onerror=reject});worker.postMessage(src,[src]);await done;await new Promise(resolve=>setTimeout(resolve,30));const dst=document.createElement("canvas").getContext("2d");dst.drawImage(el,0,0);worker.terminate();return [el.width,el.height,...dst.getImageData(0,0,1,1).data]})()"##,
    ]);
    assert_eq!(result, json!([6, 4, 255, 0, 0, 255]));
}

#[test]
fn modern_canvas_colors_survive_save_restore_and_live_gradients() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><canvas style="color:blue" width=100 height=10></canvas>"#,
        "--script",
        r#"
      let c=document.querySelector("canvas").getContext("2d");
      c.fillStyle="color-mix(in srgb, currentColor, red)";
      c.save();c.fillStyle="red";c.restore();
      let saved=c.fillStyle;
      c.strokeStyle="rgb(from red g r b)";
      let g=c.createLinearGradient(0,0,100,0);
      c.fillStyle=g;g.addColorStop(0,"red");g.addColorStop(1,"rgb(from red g r b)");
      c.fillRect(0,0,100,10);
      const [r,b]=c.getImageData(50,0,1,1).data;
      [saved,c.strokeStyle,r>200&&r<217,b>164&&b<176]
    "#,
    ]);
    assert_eq!(
        out,
        json!(["color(srgb 0.5 0 0.5)", "color(srgb 0 1 0)", true, true])
    );
}

#[test]
fn canvas_lighting_follows_its_element_and_rejects_relative_lengths_without_a_context() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html><canvas></canvas>",
        "--script",
        r#"
      let canvas=document.querySelector("canvas"), ctx=canvas.getContext("2d");
      let css="light-dark(red, blue)";
      ctx.fillStyle=css;
      canvas.style.colorScheme="dark";
      ctx.strokeStyle=css;
      let other=new OffscreenCanvas(5,5).getContext("2d");
      other.fillStyle='lime';other.fillStyle='light-dark(rgb(calc(255 * 1em / 1px) 0 0), blue)';
      [ctx.fillStyle,ctx.strokeStyle,other.fillStyle]
    "#,
    ]);
    assert_eq!(out, json!(["#ff0000", "#0000ff", "#00ff00"]));
}

#[test]
fn zero_sized_svg_loads_but_has_no_pattern() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html><canvas></canvas>",
        "--script",
        r#" (async()=>{
          const ctx=document.querySelector('canvas').getContext('2d'), img=new Image();
          const event=new Promise(resolve=>{
            img.onload=()=>resolve("load"); img.onerror=()=>resolve("error");
          });
          img.src="data:image/svg+xml,"+encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="0" height="7"/>');
          return [await event,await img.decode().then(()=>true),img.naturalWidth,img.naturalHeight,ctx.createPattern(img,"repeat")===null];
        })()"#,
    ]);
    assert_eq!(out, json!(["load", true, 0, 7, true]));
}

#[test]
fn tree_dependent_animation_recomputes_without_restarting() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html>
<style>
@keyframes slide { from { top: calc(100px * sibling-index()); } to { top:0px; } }
#target { animation:slide 1000s step-end; position:absolute; top:13px; }
</style><section><i></i><div id="target"></div></section>"#,
        "--script",
        r#"(()=>{
          const el=document.getElementById('target'), prev=el.previousElementSibling;
          const top=()=>getComputedStyle(el).top;
          const values=[top()], a=el.getAnimations()[0];
          a.pause(); a.currentTime=1234;
          prev.remove();
          values.push(top(),el.getAnimations()[0]===a,a.currentTime);
          el.before(prev);
          values.push(top(),a.playState,a.currentTime);
          return values;
        })()"#,
    ]);
    assert_eq!(
        out,
        json!(["200px", "100px", true, 1234, "200px", "paused", 1234])
    );
}

#[test]
fn script_playback_controls_override_css_but_a_seek_alone_does_not() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html>
<style>@keyframes fade {from {opacity:0} to {opacity:1}}
i { animation:fade 1000s linear; }</style><i></i><i></i>"#,
        "--script",
        r#"(()=>{
      const [a,b]=document.querySelectorAll("i");
      const x=a.getAnimations()[0], y=b.getAnimations()[0];
      const states=()=>[a,b].map(e=>e.getAnimations()[0].playState);
      x.pause(); y.currentTime=500;
      a.style.animationDuration="200s"; b.style.animationPlayState="paused";
      const result=[states()];
      x.play(); a.style.animationPlayState="paused"; b.style.animationPlayState="running";
      result.push(states());
      return result;
    })()"#,
    ]);
    assert_eq!(out, json!([["paused", "paused"], ["running", "running"]]));
}

#[test]
fn grid_image_alignment_resolves_normal_and_stretch_per_axis() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>.g{display:grid; grid-template: 120px / 200px;}</style><div class="g" id="grid"><img id="item" src='data:image/svg+xml,%3Csvg%20xmlns="http://www.w3.org/2000/svg"%20width="30"%20height="20"/%3E'></div>"#,
        "--script",
        r#"(async()=>{
          const grid=document.getElementById("grid"), el=grid.firstElementChild;
          await el.decode();
          const out=[];
          for (const [a,j] of [["normal","normal"],["stretch","normal"],["normal","stretch"],
              ["stretch","stretch"],["start","stretch"],["stretch","start"],["center","center"]]) {
            grid.style.alignItems=a; grid.style.justifyItems=j;
            out.push([el.offsetWidth,el.offsetHeight]);
          }
          el.style.placeSelf="normal"; grid.style.placeItems="stretch";
          out.push([el.offsetWidth,el.offsetHeight]);
          return out;
        })()"#,
    ]);
    assert_eq!(
        out,
        json!([
            [30, 20],
            [180, 120],
            [200, 133],
            [200, 120],
            [200, 133],
            [180, 120],
            [30, 20],
            [30, 20]
        ])
    );
}

#[test]
fn grid_form_controls_without_a_natural_ratio_stretch_normally() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>div{display:grid;grid:80px/300px;}input{margin:0;padding:0;border:none;}</style><div><input><input type=range></div>"#,
        "--script",
        r#"
      let [a,b]=document.querySelectorAll("input");
      const read=()=>[a.offsetWidth,b.offsetWidth];
      let out=[read()];
      a.parentElement.style.placeItems="stretch";
      a.style.placeSelf=b.style.placeSelf="normal";
      out.push(read());
      out
    "#,
    ]);
    assert_eq!(out, json!([[300, 300], [300, 300]]));
}

#[test]
fn classic_scripts_validate_language_type_and_legacy_event_target() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html>
    <script>window.log=[]</script>
    <script type=" ">log.push(1)</script>
    <script type="">log.push(2)</script>
    <script for="document" event="onload">log.push(3)</script>
    <script for="window" event="onload()">log.push(4)</script>
    <script for="WINDOW" event=" OnLoAd ">log.push(5)</script>
    <script for="window" event="onclick">log.push(6)</script>
    <script type=" text/javascript " language="vbscript">log.push(7)</script>"#,
        "--script",
        "log",
    ]);
    assert_eq!(out, json!([2, 4, 5, 7]));
}

#[test]
fn json_module_suffix_requires_valid_mime_tokens() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html>",
        "--script",
        r#"(async()=>{
        const results=[];
        for(const mime of ["application/vendor+json","text/json/json+json","text/bad name+json","TEXT/JSON"]) {
          try {results.push((await import("data:"+mime+",42",{with:{type:"json"}})).default)}
          catch(e) {results.push(e.name)}
        }
        return results;
    })()"#,
    ]);
    assert_eq!(out, json!([42, "TypeError", "TypeError", 42]));
}

#[test]
fn intl_named_time_zones_keep_their_iana_identifiers() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html>",
        "--script",
        r#"["Asia/Tokyo","America/New_York","Asia/Kathmandu"].map(timeZone=>{
          const f=new Intl.DateTimeFormat("en-US",{timeZone,hour:"2-digit",hourCycle:"h23"});
          return [f.resolvedOptions().timeZone, f.format(0), f.format(Date.UTC(2024,6,1))];
        })"#,
    ]);
    assert_eq!(
        out,
        json!([
            ["Asia/Tokyo", "09", "09"],
            ["America/New_York", "19", "20"],
            ["Asia/Kathmandu", "05", "05"]
        ])
    );
}

#[test]
fn interrupted_transition_keeps_only_the_latest_effect_and_can_seek() {
    let result = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>button{color:blue;background-color:color-mix(in srgb,currentColor 20%,transparent);transition:background-color 60s linear}.light{background-color:color-mix(in srgb,currentColor 35%,transparent)}.dark{background-color:color-mix(in srgb,currentColor 50%,transparent)}</style><button>Menu</button>"#,
        "--script",
        r#"(()=>{
            const b=document.querySelector("button");
            const read=()=>getComputedStyle(b).backgroundColor;
            const alpha=()=>Number.parseFloat(read().split("/")[1]);
            const first=alpha();
            for(let i=0;i<200;i++){
                b.className=i%2?"dark":"light";
                read();
            }
            const list=b.getAnimations(), a=list[0];
            const start=alpha();
            a.pause();
            a.currentTime=30000;
            const middle=alpha();
            a.currentTime=60000;
            return [list.length,first,start,middle,alpha(),a.transitionProperty];
        })()"#,
    ]);
    assert_eq!(result, json!([1, 0.2, 0.2, 0.35, 0.5, "background-color"]));
}

#[test]
fn active_formatting_respects_attribute_sets_and_distinct_siblings() {
    let result = json(&[
        "eval",
        "--html",
        r#"<!doctype html><p><b data-k=q class=x><b class=x data-k=q><b data-k=q class=x><b class=x data-k=q><b class=y>head</p>tail"#,
        "--script",
        r#"(()=>{
          let node=document.body.lastChild,chain=[];
          while(node&&node.nodeType===1){
              chain.push(node.className);
              node=node.firstChild;
          }
          const many=Array.from({length:300},(_,i)=>'<b class="t'+i+'">').join("");
          const d=new DOMParser().parseFromString('<p>'+many+'heading</p>tail','text/html');
          return [document.querySelectorAll('p b').length,chain,node.data,
            d.querySelectorAll('b').length,d.body.lastChild.className];
        })()"#,
    ]);
    assert_eq!(result, json!([5, ["x", "x", "x", "y"], "tail", 600, "t0"]));
}

#[test]
fn data_recursion_uses_the_script_budget_and_recovers() {
    let result = json(&[
        "eval",
        "--html",
        "<!doctype html><title>still available</title>",
        "--script",
        r#"(()=>{
        const fail=fn=>{try{fn();return null}catch(e){return e.name}};
        let list=[7],record={value:7};
        for(let i=0;i<5000;i++){ list=[list];record={child:record} }
        const cycle={};cycle.me=cycle;
        const out=[fail(()=>JSON.stringify(record)),fail(()=>JSON.stringify(list)),
                   fail(()=>list.flat(Infinity)),fail(()=>JSON.stringify(cycle))];
        out.push(JSON.stringify({record},(key,value)=>key==="record"?7:value));
        out.push(Array.from({length:5000},(_,n)=>[n]).flat().length);
        out.push([[1],2].flatMap(x=>[x]),document.title);
        return out;
    })()"#,
    ]);
    assert_eq!(
        result,
        json!([
            "RangeError",
            "RangeError",
            "RangeError",
            "TypeError",
            r#"{"record":7}"#,
            5000,
            [[1], 2],
            "still available"
        ])
    );
}

#[test]
fn computed_transition_pseudos_need_one_name_even_when_rules_use_wildcards() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>::view-transition-new(*){color:green}</style><span>test</span>"#,
        "--script",
        r#"["::view-transition","::view-transition-new(*)","::view-transition-group(*)","::view-transition-new(header)","::view-transition-new(header.foo)","::view-transition-new(.foo)"].map(x=>{const d=getComputedStyle(document.documentElement,x);return [d.length>0,d.color]})"#,
    ]);
    assert_eq!(
        out,
        json!([
            [true, "rgb(0, 0, 0)"],
            [false, ""],
            [false, ""],
            [true, "rgb(0, 128, 0)"],
            [false, ""],
            [false, ""]
        ])
    );
}

#[test]
fn area_and_inactive_document_links_do_not_navigate() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html><body>",
        "--script",
        r#"(async()=>{
        window.log=[];
        const area=document.createElement('area');
        area.href="javascript:log.push('area')";area.click();
        const other=document.implementation.createHTMLDocument("other");
        const link=other.createElement("a");
        link.href="javascript:log.push('inactive')";link.click();
        const live=document.createElement("a");
        live.href="javascript:log.push('anchor')";live.click();
        log.push("synchronous");
        await new Promise(resolve=>setTimeout(resolve,0));
        return log;
    })()"#,
    ]);
    assert_eq!(out, json!(["synchronous", "anchor"]));
}

#[test]
fn dynamic_parsing_limits_preserve_literals_and_restore_the_realm() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html><p>Ready</p>",
        "--script",
        r#"(()=>{
          const group='('.repeat(800), close=')'.repeat(800);
          const error=f=>{try{f();return null}catch(e){return e.name}};
          return [error(()=>eval(group+'1'+close)),error(()=>new Function('return '+group+'1'+close)),
                  error(()=>new RegExp(group+'a'+close)),eval(JSON.stringify(group)).length,
                  eval('/*'+group+'*/21*2'),new RegExp('['+group+']').test('('),
                  document.querySelector('p').textContent];
        })()"#,
    ]);
    assert_eq!(
        out,
        json!([
            "RangeError",
            "RangeError",
            "RangeError",
            800,
            42,
            true,
            "Ready"
        ])
    );
}

#[test]
fn initial_blank_frame_preserves_early_globals_and_reentrant_callbacks() {
    let result = json(&[
        "eval",
        "https://host.test/owner",
        "--html",
        r#"<!doctype html><title>Main</title>
      <iframe id="child"></iframe>
      <script>
        const w=child.contentWindow;
        w.back=n=>n+2;
        w.eval("var own=12; function answer(n){return back(own+n)}");
        window.initial=[w.eval("document.title"),w.answer(3),typeof window.own];
        window.saved=w.answer;
      </script>"#,
        "--script",
        r#"(()=>{
        const values=[...initial,w===child.contentWindow,w.answer===saved,saved(1)];
        child.remove();
        try{saved(1)}catch(e){values.push(e.name)}
        return values;
      })()"#,
    ]);
    assert_eq!(
        result,
        json!(["", 17, "undefined", true, true, 15, "TypeError"])
    );
}

#[test]
fn initial_frame_access_respects_sandbox_and_navigation() {
    let result = json(&[
        "eval",
        "https://host.test/owner",
        "--html",
        r#"<!doctype html><body>
        <iframe id=denied sandbox="allow-scripts"></iframe><script>
        let blocked;try{blocked=typeof denied.contentWindow.eval!=="function"}catch(e){blocked=true}
        const f=document.body.appendChild(document.createElement("iframe"));
        f.contentWindow.early=123;
        f.srcdoc="<p>Replacement</p>";
        </script>"#,
        "--script",
        "[blocked,typeof f.contentWindow.early,f.contentDocument.body.textContent]",
    ]);
    assert_eq!(result, json!([true, "undefined", "Replacement"]));
}

#[test]
fn cross_window_construction_proxy_reads_and_error_classes_use_the_child_realm() {
    let out = json(&[
        "eval",
        "https://example.org/app",
        "--html",
        r#"<!doctype html><iframe id=frame></iframe>
    <script>
      const peer=frame.contentWindow;
      peer.eval("window.Card=class Card{ constructor(v){this.value=v} add(n){return this.value+n} }; window.reads=0; window.bag=new Proxy({}, {get(t,k){reads++;return k}});window.raise=()=>{throw new RangeError('test')}");
      const bag=peer.bag;
      peer.eval("var counter={n:1, add:function(v){this.n+=v;return this.n}}");
      window.values=[peer.reads,bag.test,peer.reads,new peer.Card(40).add(2),peer.counter.add(7),peer.counter.n];
      try {peer.raise()}catch(e){values.push(e instanceof RangeError)}
      peer.reply=()=>peer.descend();
      peer.eval("function descend(){return reply()}");
      try {peer.descend()}catch(e){values.push(e.name)}
      values.push(peer.eval("1+1"));
    </script>"#,
        "--script",
        "values",
    ]);
    assert_eq!(out, json!([0, "test", 1, 42, 8, 8, true, "RangeError", 2]));
}

#[test]
fn navigation_to_a_fragment_selects_reveals_and_focuses_its_target() {
    let result = json(&[
        "eval",
        "https://example.test/story",
        "--html",
        r#"<!doctype html>
      <style>body{margin:0}:target{color:green}</style>
      <div style="height:900px"></div><details><summary>See</summary>
      <article hidden=until-found><button id="café">choice</button></article></details>
      <div style="height:900px"></div>"#,
        "--script",
        r#"(()=>{
        const el=document.querySelector("button"),a=el.parentElement,d=a.parentElement;
        let fired=0;a.onbeforematch=()=>fired++;
        a.addEventListener('beforematch',()=>fired++);
        location.hash="café";
        const out=[document.querySelector(':target')===el,!a.hasAttribute("hidden"),d.open,
          fired>0,document.activeElement===el,scrollY>=900,getComputedStyle(el).color];
        location.hash="top";
        return [...out,scrollY,document.querySelector(':target')===null];
      })()"#,
    ]);
    assert_eq!(
        result,
        json!([
            true,
            true,
            true,
            true,
            true,
            true,
            "rgb(0, 128, 0)",
            0,
            true
        ])
    );
}

#[test]
fn fragment_selection_preserves_identity_and_prioritizes_literal_names() {
    let result = json(&[
        "eval",
        "https://example.test/",
        "--html",
        r#"<!doctype html>
    <a name="hello%20world"></a><p id="hello world">decoded</p>
    <button id="hello%20world">literal</button><p id="�">replacement</p>"#,
        "--script",
        r#"(()=>{
        const target=()=>document.querySelector(":target");
        location.hash='#hello%20world';
        const first=target(), out=[first?.localName];
        first.remove();out.push(target()===null);document.body.append(first);
        out.push(target()===first);
        const other=document.implementation.createHTMLDocument();
        other.body.appendChild(other.adoptNode(first));out.push(first.matches(':target'));
        document.body.appendChild(document.adoptNode(first));out.push(first.matches(':target'));
        location.hash="%FF"; out.push(target()?.textContent);
        history.replaceState(null,'','#changed'); out.push(target()?.textContent);
        return out;
    })()"#,
    ]);
    assert_eq!(
        result,
        json!([
            "button",
            true,
            true,
            false,
            true,
            "replacement",
            "replacement"
        ])
    );
}

#[test]
fn child_window_listeners_use_live_event_subclasses_and_can_be_removed() {
    let out = json(&[
        "eval",
        "https://host.test/start",
        "--html",
        r#"<!doctype html><body>
      <iframe id=f></iframe><script>
        window.observed=[];
        const w=f.contentWindow;
        w.addEventListener('hashchange',function changed(e){
          w.removeEventListener("hashchange",changed);
          observed.push([e.type,e.newURL,e.oldURL,e.target===w]);
          w.location.hash="twice";
        });
        window.onload=()=>{w.location.hash="once";};
      </script>"#,
        "--script",
        r#"[observed,typeof w.performance.now,w.location.hash]"#,
    ]);
    assert_eq!(
        out,
        json!([
            [["hashchange", "about:blank#once", "about:blank", true]],
            "function",
            "#twice"
        ])
    );
}

#[test]
fn script_url_only_replaces_with_a_primitive_string_and_keeps_document_address() {
    let out = json(&[
        "eval",
        "https://example.test/start",
        "--html",
        r#"<!doctype html>
       <script>location.href="javascript:"+encodeURIComponent("'<title>New</title><b>rendered</b>'")</script>"#,
        "--script",
        r#"[location.href,document.title,document.body.textContent,history.length]"#,
    ]);
    assert_eq!(
        out,
        json!(["https://example.test/start", "New", "rendered", 1])
    );
    let out = json(&[
        "eval",
        "https://example.test/",
        "--html",
        r#"<!doctype html><title>Original</title>
       <script>window.calls=[];location.href="javascript:window.calls.push(4);new String('replacement')";calls.push(1)</script>"#,
        "--script",
        r#"[document.title,calls]"#,
    ]);
    assert_eq!(out, json!(["Original", [1, 4]]));
}

#[test]
fn script_url_frames_keep_their_origin_and_honor_sandbox() {
    let out = json(&[
        "eval",
        "https://example.test/",
        "--html",
        r#"<!doctype html>
      <script>window.records=[]</script>
      <iframe id="plain" src="javascript:parent.records.push('frame');'%3Cb%3Eok%3C/b%3E'"></iframe>
      <iframe sandbox src="javascript:parent.records.push('blocked')"></iframe>"#,
        "--script",
        r#"[records,plain.contentDocument?.body.textContent,plain.contentWindow.location.href]"#,
    ]);
    assert_eq!(out, json!([["frame"], "ok", "about:blank"]));
}

#[test]
fn script_url_does_not_execute_under_restrictive_meta_policy() {
    let out = json(&[
        "eval",
        "https://example.test/",
        "--html",
        r#"<!doctype html>
      <meta http-equiv=Content-Security-Policy content="script-src 'self'">
      <a href="javascript:window.seen=1">link</a>"#,
        "--script",
        r#"(async()=>{document.querySelector("a").click();await new Promise(r=>setTimeout(r,1));return typeof window.seen})()"#,
    ]);
    assert_eq!(out, json!("undefined"));
}

#[test]
fn form_request_submit_is_non_reentrant_and_rechecks_the_input_type() {
    let result = json(&[
        "eval",
        "https://forms.test/start",
        "--html",
        r#"<!doctype html>
        <form id=f><input id=x name=q type=text value=a></form>
        <script>
         window.results=[];
         f.onsubmit=e=>{e.preventDefault();results.push([e.submitter?.name,e.submitter?.value]);f.requestSubmit()};
         x.onclick=()=>{x.type='submit';x.value='after'};
         x.click();f.requestSubmit();
        </script>"#,
        "--script",
        "results",
    ]);
    assert_eq!(result, json!([["q", "after"], [null, null]]));
}

#[test]
fn popup_dimensions_apply_before_open_returns_and_to_the_loaded_window() {
    let out = json(&[
        "eval",
        "https://example.test/popup",
        "--html",
        r#"<!doctype html><script>
      const w=open("about:blank","panel","=left=16 screenY=105.3 width=700 innerwidth==401,height=205x,popup=yes");
      window.early=[w.screenLeft,w.screenTop,w.innerWidth,w.innerHeight];
    </script>"#,
        "--script",
        r#"[early,w.screenX,w.screenY,w.innerWidth,w.innerHeight,w.toolbar.visible,w.menubar.visible,
      window.locationbar.visible,toolbar!==menubar, toolbar===window.toolbar,open("about:blank","private","=noopener")==null]"#,
    ]);
    assert_eq!(
        out,
        json!([
            [16, 105, 401, 205],
            16,
            105,
            401,
            205,
            false,
            false,
            true,
            true,
            true,
            true
        ])
    );
}

#[test]
fn close_callbacks_precede_the_final_teardown() {
    let out = json(&[
        "eval",
        "https://example.test/",
        "--html",
        r#"<!doctype html>
      <script>const w=open("about:blank","panel");window.closedEvents=[];window.record=x=>closedEvents.push(x)</script>"#,
        "--script",
        r#"(async()=>{
        w.eval("for (let name of ['beforeunload','pagehide','unload']) addEventListener(name,()=>opener.record(name))");
        const complete=new Promise(resolve=>{window.record=x=>{closedEvents.push(x);if(x==='unload')resolve()}});
        w.close(); w.close();
        await complete;
        return [w.closed,closedEvents];
      })()"#,
    ]);
    assert_eq!(out, json!([true, ["beforeunload", "pagehide", "unload"]]));
}

#[test]
fn blank_popups_adopt_early_handlers_and_preserve_proxy_identity() {
    let out = json(&[
        "eval",
        "https://example.test/",
        "--html",
        r#"<!doctype html><script>
      document.documentElement.append(document.createElement("body"));
      const w=open("","example","popup,width=489");
      w.saved={n:17};
      w.returnPeer=()=>w;
      w.eval("window.report = () => opener");
      const child=document.createElement("iframe");
      document.body.append(child);
      const peer=child.contentWindow;
      peer.name="temp";
      const old=peer.document;
      child.remove();
      peer.name="gone";
      window.initial=[peer.name,peer.document===old,w.toolbar.visible,w.innerWidth,w.report()===window,w.returnPeer()===w];
    </script>"#,
        "--script",
        "[initial,w.saved.n,w.report()===self,w.returnPeer()===w]",
    ]);
    assert_eq!(
        out,
        json!([["", true, false, 489, true, true], 17, true, true])
    );
}

#[test]
fn beforeunload_event_type_controls_cancellation_and_string_return_values() {
    let out = json(&[
        "eval",
        "https://example.test/",
        "--html",
        "<!doctype html>",
        "--script",
        r#"(()=>{
        onbeforeunload=()=>false;
        const plain=new CustomEvent('beforeunload',{cancelable:true});
        const e=document.createEvent('BeforeUnloadEvent');
        e.initEvent('beforeunload',false,true);
        const transition=new PageTransitionEvent('pagehide',{persisted:true});
        return [dispatchEvent(plain),dispatchEvent(e),e.returnValue,e instanceof BeforeUnloadEvent,transition.persisted,transition instanceof Event];
    })()"#,
    ]);
    assert_eq!(out, json!([true, false, "false", true, true, true]));
}

#[test]
fn child_navigation_runs_exit_handlers_once_before_the_replacement_document() {
    let out = json(&[
        "eval",
        "https://example.test/",
        "--html",
        r#"<!doctype html><body><script>
        const log=[];
        window.record=value=>log.push(value);
        let count=0;
        function loaded(frame) {
          if (++count!==1) return;
          let w=frame.contentWindow;
          w.onbeforeunload=()=>log.push("prompt");
          w.eval("onpagehide=e=>{document.open();document.write('discarded');parent.record(e.type+':'+e.persisted+':'+document.hidden)};document.onvisibilitychange=()=>parent.record('hidden:'+document.hidden);onunload=()=>parent.record('unloaded')");
          w.location.href="about:blank";
          log.push("assigned");
        }
    </script><iframe onload="loaded(this)" srcdoc="<body>before"></iframe>"#,
        "--script",
        "log",
    ]);
    assert_eq!(
        out,
        json!([
            "prompt",
            "assigned",
            "pagehide:false:false",
            "hidden:true",
            "unloaded"
        ])
    );
}

#[test]
fn unload_retains_original_document_and_proxy_targets() {
    let out = json(&[
        "eval",
        "https://example.test/",
        "--html",
        r#"<!doctype html><body>
    <script>
      const log=[];
      window.observe=e=>{const frame=document.querySelector('iframe');
          log.push([e.target===frame.contentDocument,e.currentTarget===frame.contentWindow,e.eventPhase]);};
      window.onload=e=>{
          log.push([e.target===document,e.currentTarget===window]);
          const peer=document.querySelector('iframe').contentWindow;
          peer.addEventListener("unload",observe);
          peer.location='about:blank';
      };
    </script><iframe srcdoc="before"></iframe>"#,
        "--script",
        "log",
    ]);
    assert_eq!(out, json!([[true, true], [true, true, 2]]));
}

#[test]
fn synchronous_requests_finish_with_load_and_loadend_and_head_omits_the_data() {
    let out = json(&[
        "eval",
        "https://example.test/",
        "--html",
        "<body>",
        "--script",
        r#"(()=>{
      function issue(method){
        const seen=[], request=new XMLHttpRequest();
        request.open(method,'data:text/plain,body',false);
        for (const type of ['loadstart','progress','readystatechange','load','loadend']){
           request.addEventListener(type,e=>seen.push([type,request.readyState,e.loaded??0]));
        }
        request.send();
        return [request.responseText,seen];
      }
      return [issue("GET"),issue("HEAD")];
    })()"#,
    ]);
    assert_eq!(
        out,
        json!([
            [
                "body",
                [
                    ["readystatechange", 4, 0],
                    ["load", 4, 4],
                    ["loadend", 4, 4]
                ]
            ],
            [
                "",
                [
                    ["readystatechange", 4, 0],
                    ["load", 4, 0],
                    ["loadend", 4, 0]
                ]
            ]
        ])
    );
}

#[test]
fn overriding_a_mime_type_changes_the_charset_only_if_it_supplies_a_new_one() {
    let out = json(&[
        "eval",
        "https://example.test/",
        "--html",
        "<body>",
        "--script",
        r#"(()=>{
      function read(type){
         let x=new XMLHttpRequest();
         x.overrideMimeType(type);
         x.open("GET","data:text/plain;charset=windows-1252,%C2%F0",false);
         x.send();
         return x.responseText;
      }
      return ["text/xml","bad;charset=shift_jis","text/plain;charset=UTF-8","text/plain;charset=unknown"].map(read);
    })()"#,
    ]);
    assert_eq!(out, json!(["Âð", "Âð", "��", "��"]));
}

#[test]
fn internal_body_reads_do_not_consult_inherited_promise_hooks() {
    let out = json(&[
        "eval",
        "https://example.test/",
        "--html",
        "<body>",
        "--script",
        r#"(async()=>{
      const payload=new Uint8Array([65,66]);
      const r=new Response(new ReadableStream({start(c){c.enqueue(payload);c.close()}}));
      let called=false;
      Object.prototype.then=resolve=>{
          called=true;delete Object.prototype.then;resolve({done:true})
      };
      try {
        const value=await r.text();
        return [value,called,r.bodyUsed];
      } finally {delete Object.prototype.then;}
    })()"#,
    ]);
    assert_eq!(out, json!(["AB", false, true]));
}

#[test]
fn a_buffered_fetch_pipe_uses_private_transport_records_and_public_iterator_results() {
    let out = json(&[
        "eval",
        "https://example.test/",
        "--html",
        "<body>",
        "--script",
        r#"(async()=>{
      const r=new Response(new Uint8Array([20,40,60])), bytes=[];
      const sink=new WritableStream({write(x){bytes.push(...x)}});
      Object.prototype.then=accept=>{
          delete Object.prototype.then;
          accept({value:new Uint8Array([7]),done:false});
      };
      try {await r.body.pipeTo(sink)} finally { delete Object.prototype.then; }
      const result=await new Response('abc').body.getReader().read();
      return [bytes,Object.getPrototypeOf(result)===Object.prototype,result.value.byteLength];
    })()"#,
    ]);
    assert_eq!(out, json!([[20, 40, 60], true, 3]));
}

#[test]
fn wrapped_flex_baselines_keep_the_physical_line_and_item_orders_distinct() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html>
    <style>
      article {display:grid;position:relative;grid-auto-flow:column;align-items:baseline;width:180px;line-height:0}
      section {display:flex;width:75px; flex-flow:row-reverse wrap}
      i {display:inline-block;width:var(--w);height:var(--w)}
    </style>
    <article><div id=probe><i style="--w:11px"></i></div><section>
      <div><i style="--w:29px"></i></div><div><i style="--w:34px"></i></div>
      <div><i style="--w:19px"></i></div><div><i style="--w:45px"></i></div>
    </section></article>"#,
        "--script",
        r#"(()=>{
       const node=document.querySelector("section"), row=node.parentNode, output=[];
       for (const wrap of ["wrap","wrap-reverse"]) {
         node.style.flexWrap=wrap;
         for(const kind of ["first baseline","last baseline"]) {
           row.style.alignItems=kind;
           output.push(probe.offsetTop);
         }
       }
       return output;
    })()"#,
    ]);
    assert_eq!(out, json!([23, 42, 34, 63]));
}

#[test]
fn an_outer_last_baseline_can_use_the_only_shared_baseline_in_a_nested_grid() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>
      article, section {display:grid;grid-auto-flow:column;align-items:baseline;}
      article {position:relative;align-items:last baseline;line-height:0}
      section {grid-template-rows:50px;grid-auto-columns:40px}
      section div:last-child {align-self:start}
      i {display:inline-block;width:8px;height:var(--h)}
    </style>
    <article><div id=probe><i style="--h:7px"></i></div><section>
      <div><i style="--h:10px"></i></div>
      <div><i style="--h:31px"></i></div>
      <div><i style="--h:16px"></i></div>
    </section></article>"#,
        "--script",
        "probe.offsetTop",
    ]);
    assert_eq!(out, json!(24));
}

#[test]
fn multicolumn_baseline_extrema_use_the_final_line_positions() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html>
    <style>
      main{position:relative;display:flex;align-items:baseline;font-size:12px;line-height:0}
      section{columns:3;width:300px;column-gap:10px;padding:8px}
      section div{break-before:column;break-inside:avoid}
      i{display:inline-block;width:1em;height:1em}
    </style><main><div id=probe><i></i></div><section>
      <div style="font-size:16px"><i></i><br><i></i></div>
      <div style="font-size:42px"><i></i><br><i></i></div>
      <div style="font-size:20px"><i></i><br><i></i></div>
    </section></main>"#,
        "--script",
        r#"(()=>{let a=probe.offsetTop; probe.parentNode.style.alignItems="last baseline";return [a,probe.offsetTop]})()"#,
    ]);
    assert_eq!(out, json!([12, 80]));
}

#[test]
fn fieldset_legend_overlaps_the_start_border_and_reserves_room_for_content() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>
        fieldset{margin:0;border:6px solid;padding:0;width:210px;position:relative;height:120px}
        legend{height:36px;padding:0;width:40px}
        div{height:100%}
    </style><fieldset><div></div><legend>name</legend></fieldset>"#,
        "--script",
        r#"(()=>{
       const field=document.querySelector("fieldset"), title=document.querySelector("legend"), body=document.querySelector("div");
       return [field.offsetHeight,title.offsetTop,title.offsetWidth,body.offsetTop,body.offsetHeight];
    })()"#,
    ]);
    assert_eq!(out, json!([132, -6, 40, 30, 90]));
}

#[test]
fn scrolling_keeps_the_legend_stationary_and_preserves_layout_offsets() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>
       fieldset{position:relative;overflow:scroll;height:200px;padding:0;border:2px solid;margin:0;line-height:20px}
       legend{position:relative;top:2px}
       div{height:400px}
    </style><fieldset><legend align=cEnTeR>Name</legend><div>Body</div></fieldset>"#,
        "--script",
        r#"(()=>{
       const field=document.querySelector("fieldset"),title=field.firstElementChild,body=field.lastElementChild;
       const snapshot=()=>[field.scrollHeight,field.scrollTop,title.offsetTop,body.offsetTop,
         title.getBoundingClientRect().y,body.getBoundingClientRect().y];
       const before=snapshot();
       field.scrollTop=500;
       return [getComputedStyle(title).justifySelf,before,snapshot()];
    })()"#,
    ]);
    assert_eq!(
        out,
        json!([
            "center",
            [400, 0, 0, 18, 10, 28],
            [400, 218, 0, 18, 10, -190]
        ])
    );
}

#[test]
fn positioned_children_use_the_static_column_including_exact_boundaries() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html>
      <style>
      section{position:relative;columns:3;column-fill:auto;column-gap:8px;height:80px;width:166px}
      i{position:absolute;width:8px;height:9px}
      </style><section><div></div><i></i></section>"#,
        "--script",
        r#"(()=>{
         let item=document.querySelector("i");
         return [44,80,81,132,160,175].map(n=>{
             item.previousElementSibling.style.height=n+"px";
             return [item.offsetLeft,item.offsetTop];
         });
      })()"#,
    ]);
    assert_eq!(
        out,
        json!([[0, 44], [0, 80], [58, 1], [58, 52], [58, 80], [116, 15]])
    );
}

#[test]
fn a_last_child_forced_break_propagates_to_its_flex_row() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html>
       <main style="columns:2;column-gap:0;width:100px;height:90px;column-fill:auto">
       <section style="display:flex;flex-wrap:wrap">
       <div style="height:68px;width:29px"><div style="break-after:column"></div></div>
       <div style="width:21px"></div><div id=last style="height:90px;width:50px"></div>
       </section></main>"#,
        "--script",
        r#"(()=>{
           const r=last.getBoundingClientRect(),p=document.querySelector('main').getBoundingClientRect();
           return [r.x-p.x,r.y-p.y,r.height];
       })()"#,
    ]);
    assert_eq!(out, json!([50, 0, 90]));
}

#[test]
fn order_changes_flex_and_grid_placement_without_reordering_the_dom() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html>
      <style>main{display:flex;position:relative;width:120px;grid-auto-flow:column;grid-auto-columns:30px}
        i{width:30px;height:20px}#a{order:2}#c{order:-1}
      </style><main><i id=a></i><i id=b></i><i id=c></i><i id=d></i></main>"#,
        "--script",
        r#"(()=>{
          const m=a.parentNode, offsets=()=>Array.from(m.children,k=>k.offsetLeft),first=offsets();
          m.style.display="grid";const second=offsets();b.style.order="-3";
          return [first,second,offsets(),m.firstElementChild.id,m.lastElementChild.id];
      })()"#,
    ]);
    assert_eq!(
        out,
        json!([[90, 30, 0, 60], [90, 30, 0, 60], [90, 0, 30, 60], "a", "d"])
    );
}

#[test]
fn promoted_descendants_follow_modified_paint_order_for_hit_testing() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>
        main{display:grid}div{grid-area:1/1;width:90px;height:90px}i{display:block;position:relative;width:60px;height:60px}
      </style><main><div id=a style="order:1"><i id=front></i></div><div><i id=back></i></div></main>"#,
        "--script",
        "(()=>{const hit=()=>document.elementFromPoint(20,20).id,one=hit();a.style.order='-1';return [one,hit()]})()",
    ]);
    assert_eq!(out, json!(["front", "back"]));
}

#[test]
fn a_fragmented_flex_gap_stops_at_the_column_boundary() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html>
       <style>
        main{columns:3;column-fill:auto;column-gap:0;width:180px;height:80px}
        section{display:flex;flex-direction:column;row-gap:15px}
        i{height:80px}
       </style>
       <main><section><i></i><i></i><i></i></section></main>"#,
        "--script",
        r#"(()=>{
         const origin=document.querySelector('main').getBoundingClientRect();
         return Array.from(document.querySelectorAll("i"),e=>{
           const r=e.getBoundingClientRect();return [r.x-origin.x,r.y-origin.y,r.width,r.height];
         });
       })()"#,
    ]);
    assert_eq!(
        out,
        json!([[0, 0, 60, 80], [60, 0, 60, 80], [120, 0, 60, 80]])
    );
}

#[test]
fn flex_fragmentation_does_not_push_a_neighbor_past_a_fixed_height_item() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html>
       <style>main{columns:2;column-fill:auto;column-gap:0;width:120px;height:80px}
       section{display:flex;flex-direction:column}i{width:60px;display:inline-block}</style>
       <main><section><div style="height:92px;line-height:0"><i style="height:60px"></i><i style="height:32px"></i></div>
       <div id=next style="height:68px"></div></section></main>"#,
        "--script",
        r#"(()=>{
         const r=next.getBoundingClientRect(),p=document.querySelector("main").getBoundingClientRect();
         return [r.x-p.x,r.y-p.y,r.width,r.height];
       })()"#,
    ]);
    assert_eq!(out, json!([60, 12, 60, 68]));
}

#[test]
fn absolutely_positioned_descendants_keep_their_flex_items_paint_order() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>
      main{display:flex;position:relative;width:80px;height:80px}
      i{position:absolute;inset:0}
    </style><main><div style="order:3" id=a><i id=front></i></div>
    <div style="order:2"><i id=back></i></div></main>"#,
        "--script",
        "(()=>{const hit=()=>document.elementFromPoint(20,20).id,one=hit();a.style.order='1';return [one,hit()]})()",
    ]);
    assert_eq!(out, json!(["front", "back"]));
}

#[test]
fn wrapped_columns_and_rows_share_continuous_rules_and_intersection_breaks() {
    let page = r#"<!doctype html><style>
      body{margin:0}main{columns:3;column-height:40px;column-wrap:wrap;width:140px;height:90px;gap:10px;
           column-rule:6px solid blue;row-rule:4px solid red}
      div{height:40px}
    </style><main><div></div><div></div><div></div><div></div><div></div><div></div></main>"#;
    let pixels = |html: &str| {
        let png = run(&["screenshot", "--html", html, "--viewport", "150x100"]);
        let image = image::load_from_memory(&png).unwrap().to_rgb8();
        [(45, 20), (95, 72), (28, 45), (45, 45), (45, 41)].map(|(x, y)| image.get_pixel(x, y).0)
    };
    let blue = [0, 0, 255];
    let red = [255, 0, 0];
    let white = [255, 255, 255];
    assert_eq!(pixels(page), [blue, blue, red, red, white]);
    let continuous = page.replace("columns:3;", "columns:3;column-rule-break:none;");
    assert_eq!(pixels(&continuous), [blue, blue, red, red, blue]);
    let split = page.replace(
        "columns:3;",
        "columns:3;rule-break:intersection;rule-inset:0;",
    );
    assert_eq!(pixels(&split), [blue, blue, red, white, white]);
}

#[test]
fn a_grid_row_gap_split_by_a_fragment_edge_has_no_rule_and_shifts_subsequent_rows() {
    let page = r#"<!doctype html><style>
       body{margin:0}main{width:180px;height:80px;columns:3;column-fill:auto;column-gap:0}
       section{display:grid;grid-template-rows:repeat(3,70px);row-gap:20px;row-rule:6px solid red}
       i{background:blue}
    </style><main><section><i></i><i></i><i></i></section></main>"#;
    let out = json(&[
        "eval",
        "--html",
        page,
        "--script",
        r#"Array.from(document.querySelectorAll('i'),e=>{
       const r=e.getBoundingClientRect();return [r.x,r.y,r.width,r.height];
    })"#,
    ]);
    assert_eq!(
        out,
        json!([[0, 0, 60, 70], [60, 0, 60, 70], [120, 0, 60, 70]])
    );
    let png = run(&["screenshot", "--html", page, "--viewport", "180x80"]);
    let image = image::load_from_memory(&png).unwrap().to_rgb8();
    assert_eq!(image.get_pixel(91, 0).0, [0, 0, 255]);
    assert_eq!(image.get_pixel(17, 78).0, [255, 255, 255]);
    assert!(!image.pixels().any(|p| p.0 == [255, 0, 0]));
}

#[test]
fn rule_paint_extents_use_grid_tracks_including_overflow_and_unoccupied_space() {
    let page = r#"<!doctype html>
    <style>body{margin:0}
      main{display:grid;grid-template:40px 40px/40px 40px;width:140px;height:55px;
        gap:10px;column-rule:4px solid blue;row-rule:4px solid green}
    </style><main></main>"#;
    let png = run(&["screenshot", "--html", page, "--viewport", "160x100"]);
    let image = image::load_from_memory(&png).unwrap().to_rgb8();
    assert_eq!(image.get_pixel(45, 81).0, [0, 0, 255]);
    assert_eq!(image.get_pixel(81, 45).0, [0, 128, 0]);
    assert_eq!(image.get_pixel(125, 45).0, [255, 255, 255]);
}

#[test]
fn right_to_left_tracks_and_body_overflow_leave_rules_in_the_viewport() {
    let page = r#"<!doctype html><style>
       body { margin:0; overflow:hidden; height:40px }
       main { display:grid; direction:rtl; grid-template:40px 40px/40px 40px;
              gap:10px;width:90px;column-rule:4px solid blue;row-rule:4px solid green }
    </style><main></main>"#;
    let png = run(&["screenshot", "--html", page, "--viewport", "100x100"]);
    let im = image::load_from_memory(&png).unwrap().to_rgb8();
    assert_eq!(im.get_pixel(78, 45).0, [0, 128, 0]);
    assert_eq!(im.get_pixel(45, 74).0, [0, 0, 255]);
    let html = page.replace("body {", "html{overflow:auto}body {");
    let clipped = run(&["screenshot", "--html", &html, "--viewport", "100x100"]);
    assert_eq!(
        image::load_from_memory(&clipped)
            .unwrap()
            .to_rgb8()
            .get_pixel(45, 74)
            .0,
        [255, 255, 255]
    );
}

#[test]
fn translucent_leaf_layers_keep_their_origin_and_the_parent_clip() {
    let page = r#"<!doctype html><style>
       body{margin:0;background:white}
       section{position:absolute;top:30px;left:20px;overflow:hidden;width:50px;height:50px}
       div{width:48px;height:28px;margin:11px 0 0 14px;background:blue;
           opacity:0.5;border:4px solid red}
    </style><section><div></div></section>"#;
    let png = run(&["screenshot", "--html", page, "--viewport", "150x120"]);
    let image = image::load_from_memory(&png).unwrap().to_rgb8();
    let color = |x, y| image.get_pixel(x, y).0;
    let [a, b, c] = color(35, 42);
    assert!(a == 255 && (126..=129).contains(&b) && b == c);
    let [a, b, c] = color(42, 52);
    assert!(c == 255 && (126..=129).contains(&b) && a == b);
    assert_eq!(color(71, 52), [255, 255, 255]);
    assert_eq!(color(34, 40), [255, 255, 255]);
}

#[test]
fn transfer_items_preserve_mixed_order_and_expose_an_assignable_file_list() {
    let out = json(&[
        "eval",
        "--html",
        r#"<input id=upload type=file multiple>"#,
        "--script",
        r#"(async()=>{
      const dt=new DataTransfer(),items=dt.items,files=dt.files;
      const text=items.add("air","text/plain");
      const file=new File(["first"],"letter.txt",{type:"text/plain"});
      let a=items.add(file),b=items.add(new File(["second"],"other.txt"));
      const types=Array.from(dt.types);
      let duplicate;
      try {items.add("twice","TEXT/PLAIN")} catch(e){duplicate=e.name}
      let result=[items===dt.items,items instanceof DataTransferItemList,a instanceof DataTransferItem,
                  Object.keys(items).join(","),types,duplicate,a.getAsFile()===file,files===dt.files];
      upload.files=files;
      result.push(upload.files[1].name,await upload.files[0].text(),await new Promise(resolve=>text.getAsString(resolve)));
      items.remove(1);
      result.push(a.getAsFile(),files.length,files[0].name,b===items[1]);
      dt.clearData();
      result.push(items.length,items[0].kind);
      items.clear();
      result.push(files.length,items.length);
      return result;
    })()"#,
    ]);
    assert_eq!(
        out,
        json!([
            true,
            true,
            true,
            "0,1,2",
            ["text/plain", "Files"],
            "NotSupportedError",
            true,
            true,
            "other.txt",
            "first",
            "air",
            null,
            1,
            "other.txt",
            true,
            1,
            "file",
            0,
            0
        ])
    );
}

#[test]
fn heading_outlines_are_per_print_and_refer_to_the_emitted_pages() {
    let html = "<h1>Home</h1><h3>Δ</h3><h3 hidden>Skip</h3><h2>End</h2>";
    let plain = run(&["pdf", "--html", html]);
    assert!(!String::from_utf8_lossy(&plain).contains("/Outlines"));
    let outlined = run(&["pdf", "--html", html, "--outline"]);
    let text = String::from_utf8_lossy(&outlined);
    assert!(text.contains("/Type /Outlines /First") && text.contains("/Count 3"));
    assert_eq!(text.matches("/Dest [").count(), 3);
    assert!(
        text.contains("/Title <FEFF0394>") && text.contains("/Prev ") && text.contains("/Next ")
    );
}

#[test]
fn resizing_an_embedded_view_updates_js_css_and_media_before_notifying() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html>
      <iframe style="width:200px;height:100px" srcdoc="<style>div{width:50vw;height:20px}</style><div></div>"></iframe>"#,
        "--script",
        r#"(async()=>{
        const f=document.querySelector("iframe"), w=f.contentWindow;
        const snapshot=()=>[w.innerWidth,w.eval("document.querySelector('div').offsetWidth"),w.matchMedia("(min-width:300px)").matches];
        const sizes=[snapshot()];
        await new Promise(resolve=>{
          w.addEventListener("resize",()=>{sizes.push(snapshot());resolve()},{once:true});
          f.style.width="250px";
          f.style.width="320px";
        });
        return sizes;
      })()"#,
    ]);
    assert_eq!(out, json!([[200, 100, false], [320, 160, true]]));
}

#[test]
fn blank_script_identity_does_not_grant_storage_or_unrelated_opaque_access() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><iframe></iframe>
       <iframe sandbox="allow-scripts" srcdoc="<script>window.secret=5</script>"></iframe>
       <iframe src="data:text/html,%3Cscript%3Ewindow.secret=6%3C/script%3E"></iframe>"#,
        "--script",
        r#"(()=>{
         const a=frames[0]; a.secret=4;
         const denied=w=>{try{return w.secret===undefined}catch{return true}};
         return [a.eval("secret"),denied(frames[1]),denied(frames[2]),
           a.eval("(()=>{try{localStorage.length;return false}catch{return true}})()")];
      })()"#,
    ]);
    assert_eq!(out, json!([4, true, true, true]));
}

#[test]
fn observers_keep_an_embedded_targets_identity_and_measure_its_own_document() {
    let out = json(&[
        "eval",
        "https://example.test/",
        "--html",
        r#"<!doctype html>
      <iframe style="width:150px;height:90px" srcdoc="<div style='height:40px;width:220px'></div>"></iframe>"#,
        "--script",
        r#"(async()=>{
         const p=document.querySelector('iframe').contentDocument.querySelector('div');
         const size=await new Promise(done=>{
            const o=new ResizeObserver(([v])=>{o.disconnect();done([v.target===p,v.contentRect.width,v.contentRect.height])});
            o.observe(p);
         });
         const visible=await new Promise(done=>{
            const o=new IntersectionObserver(([v])=>{o.disconnect();done([v.target===p,v.boundingClientRect.x,v.intersectionRect.width])});
            o.observe(p);
         });
         return [size,visible];
      })()"#,
    ]);
    assert_eq!(out, json!([[true, 220, 40], [true, 8, 142]]));
}

#[test]
fn stop_then_blank_navigation_discards_the_previous_realm() {
    let result = json(&[
        "eval",
        "https://fixture.test/path",
        "--html",
        r#"<!doctype html><title>Previous</title><script>window.old=42;window.stop();location.href='about:blank#end'</script>"#,
        "--script",
        "[location.href,document.title,typeof old,document.body.childElementCount]",
    ]);
    assert_eq!(result, json!(["about:blank#end", "", "undefined", 0]));
}

#[test]
fn document_source_lists_check_inline_scripts_events_styles_and_string_compilation() {
    let result = json(&[
        "eval",
        "https://fixture.test/",
        "--html",
        r#"<!doctype html>
        <script>
          window.events=[];
          document.addEventListener('securitypolicyviolation',e=>events.push(e.effectiveDirective+' '+e.blockedURI));
        </script>
        <meta http-equiv=Content-Security-Policy content="script-src 'nonce-ok' 'unsafe-inline';style-src 'nonce-css';connect-src 'none'">
        <script>window.bad=1</script>
        <script nonce=ok>
          window.good=1;
          try { eval('window.bad=2') } catch(e){ window.compile=e.name }
          fetch('data:text/plain,body').then(()=>window.bad=3,()=>window.denied=true);
        </script>
        <style nonce=css>button{color:green}</style>
        <style>button{color:blue}</style>
        <button style="color:red" onclick="window.bad=4">Policy</button>"#,
        "--script",
        r#"(async()=>{
          const b=document.querySelector('button');
          b.click();
          await new Promise(r=>setTimeout(r,1));
          return [good,typeof bad,compile,denied,b.getAttribute('style'),getComputedStyle(b).color,[...new Set(events)].sort()];
        })()"#,
    ]);
    assert_eq!(
        result,
        json!([
            1,
            "undefined",
            "EvalError",
            true,
            "color:red",
            "rgb(0, 128, 0)",
            [
                "connect-src data",
                "script-src eval",
                "script-src-attr inline",
                "script-src-elem inline",
                "style-src-attr inline",
                "style-src-elem inline"
            ]
        ])
    );
}

#[test]
fn multiple_source_policies_intersect_and_attribute_cssom_writes_still_work() {
    let result = json(&[
        "eval",
        "https://fixture.test/",
        "--html",
        r#"<!doctype html>
        <meta http-equiv=Content-Security-Policy content="default-src 'none';script-src 'nonce-a' 'nonce-b'">
        <meta http-equiv=Content-Security-Policy content="script-src 'nonce-a';script-src 'nonce-b'">
        <script nonce=b>window.bad=1</script><script nonce=a>window.good=1</script>
        <p>Text</p>"#,
        "--script",
        r#"(()=>{ const p=document.querySelector('p');
            p.setAttribute("style","color:red");
            const before=getComputedStyle(p).color;
            p.style.color="lime";
            return [good,typeof bad,before,getComputedStyle(p).color];
        })()"#,
    ]);
    assert_eq!(
        result,
        json!([1, "undefined", "rgb(0, 0, 0)", "rgb(0, 255, 0)"])
    );
}

#[test]
fn click_listener_can_disable_a_changed_submitter() {
    let result = json(&[
        "eval",
        "https://fixture.test/",
        "--html",
        "<form><input></form>",
        "--script",
        r#"(()=>{
            let n=0,form=document.forms[0],field=form.querySelector("input");
            form.onsubmit=e=>{e.preventDefault();n++};
            field.onclick=()=>{field.type="submit";field.disabled=true};
            field.click();
            return [field.type,field.disabled,n];
        })()"#,
    ]);
    assert_eq!(result, json!(["submit", true, 0]));
}

#[test]
fn contained_fieldsets_keep_legend_overflow_out_of_the_block_size() {
    let result = json(&[
        "eval",
        "https://fixture.test/",
        "--html",
        r#"<!doctype html>
      <style>fieldset{border:0;padding:0;contain:size;display:inline-block} legend{height:32px}</style>
      <fieldset><legend>Wide legend</legend></fieldset><fieldset style="height:6px"><legend>Name</legend></fieldset>"#,
        "--script",
        "Array.from(document.querySelectorAll('fieldset'),el=>[el.offsetHeight,el.firstElementChild.offsetHeight])",
    ]);
    assert_eq!(result, json!([[0, 32], [6, 32]]));
}

#[test]
fn generated_flex_items_sort_with_dom_items_and_anonymous_text() {
    let result = json(&[
        "eval",
        "https://fixture.test/",
        "--html",
        r#"<!doctype html>
      <style>body{margin:0}section{display:flex}
      section::before,section::after{content:'x';width:30px}section::before{order:3}section::after{order:-2}
      div{width:50px}</style>
      <section><div></div><div style="order:-1"></div></section>"#,
        "--script",
        "Array.from(document.querySelectorAll('div'),el=>el.offsetLeft)",
    ]);
    assert_eq!(result, json!([80, 30]));
}

#[test]
fn script_error_arguments_and_report_error_keep_location_and_identity() {
    let result = json(&[
        "eval",
        "https://fixture.test/walk",
        "--html",
        r#"<!doctype html>
<script>var seen=[];window.onerror=(msg,file,line,col,err)=>{seen.push([typeof msg,file,line,typeof col,err]);return true}</script>
<script>
throw 41
</script>
<script>reportError(42)</script>"#,
        "--script",
        "seen",
    ]);
    assert_eq!(
        result,
        json!([
            ["string", "https://fixture.test/walk", 4, "number", 41],
            ["string", "https://fixture.test/walk", 6, "number", 42]
        ])
    );
}

#[test]
fn report_error_across_same_origin_windows_uses_the_receiver() {
    let result = json(&[
        "eval",
        "https://fixture.test/",
        "--html",
        "<iframe></iframe>",
        "--script",
        r#"(()=>{const log=[],win=frames[0],error=new TypeError("boom");
            window.onerror=()=>log.push("wrong");
            win.addEventListener("error",e=>{e.preventDefault();log.push(e.error===error)});
            reportError.call(win,error);return log})()"#,
    ]);
    assert_eq!(result, json!([true]));
}

#[test]
fn print_during_loading_waits_for_the_document_and_suppresses_nested_requests() {
    let result = json(&[
        "eval",
        "https://fixture.test/",
        "--html",
        r#"<!doctype html>
<script>
window.log=[];
onbeforeprint=()=>{log.push("before");print()};
onafterprint=()=>log.push("after");
onload=()=>log.push("load");
print();print();log.push("parsing");
</script>"#,
        "--script",
        "log",
    ]);
    assert_eq!(result, json!(["parsing", "load", "before", "after"]));
}

#[test]
fn webvtt_timing_lines_recover_after_broken_blocks_and_accept_form_feed() {
    let result = json(&[
        "eval",
        "https://fixture.test/",
        "--html",
        "<video></video>",
        "--script",
        r#"new Promise(done=>{
        const t=document.createElement("track");t.default=true;
        t.onload=()=>done(Array.from(t.track.cues,c=>[c.id,c.startTime,c.endTime,c.text]));
        t.src=URL.createObjectURL(new Blob(["WEBVTT\n00:01.000-->00:02.000\nA\n00:03.000\f-->00:04.000\nB\n\nthird\n00:05.000 --> 00:06.000\nC"],{type:"text/vtt"}));
        document.querySelector("video").append(t)
    })"#,
    ]);
    assert_eq!(
        result,
        json!([["", 1, 2, "A"], ["", 3, 4, "B"], ["third", 5, 6, "C"]])
    );
}

#[test]
fn text_representations_wrap_without_author_style_permissions() {
    let result = json(&[
        "eval",
        "data:text/plain,quoted%20%3Cb%3E%26%3C/b%3E",
        "--script",
        "[document.contentType,document.body.textContent,getComputedStyle(document.querySelector('pre')).whiteSpace]",
    ]);
    assert_eq!(result, json!(["text/plain", "quoted <b>&</b>", "pre-wrap"]));
}

#[test]
fn passive_html_and_repaired_html_share_normalization_and_request_metadata() {
    let url = "https://example.test/item";
    for (source, markup) in [
        (
            "<title> A   B </title><p lang='fr'>ok</p>",
            "<html><head><title> A   B </title></head><body><p lang=\"fr\">ok</p></body></html>",
        ),
        (
            "<title> A   B </title><p>one<p>two &amp; three",
            "<html><head><title> A   B </title></head><body><p>one</p><p>two &amp; three</p></body></html>",
        ),
        (
            "<title> A   B </title><p>ok</p><script>document.querySelector('p').textContent='done'</script>",
            "<html><head><title> A   B </title></head><body><p>done</p><script>document.querySelector('p').textContent='done'</script></body></html>",
        ),
    ] {
        let output = json(&["html", url, "--html", source, "--json"]);
        assert_eq!(output["content"], markup);
        assert_eq!(output["title"], "A B");
        assert_eq!(output["url"], url);
        assert_eq!(output["notes"], json!([]));
    }
}

#[test]
fn grid_self_edges_follow_the_item_writing_mode_and_rtl_tracks_keep_physical_alignment() {
    let result = json(&[
        "eval",
        "https://fixture.test/",
        "--html",
        r#"<!doctype html>
    <style>
    body{margin:0}section {display:grid;position:relative; grid:120px / 100px; width:200px}
    section.rtl{direction:rtl;justify-content:left}
    div{width:20px;height:40px;writing-mode:vertical-rl;align-self:self-end;justify-self:self-end}
    </style><section><div></div></section><section class=rtl><div></div></section>"#,
        "--script",
        "Array.from(document.querySelectorAll('div'),e=>[e.offsetLeft,e.offsetTop])",
    ]);
    assert_eq!(result, json!([[0, 80], [0, 0]]));
}

#[test]
fn baseline_groups_for_vertical_items_use_their_under_edge() {
    let result = json(&[
        "eval",
        "https://fixture.test/",
        "--html",
        r#"<!doctype html>
    <style>main { display:grid; grid:30px 30px / 100px;position:relative; justify-items:baseline }
    div { width:20px;writing-mode:vertical-rl } div + div{width:50px;margin:0 10px}
    </style><main><div></div><div></div></main>"#,
        "--script",
        "Array.from(document.querySelectorAll('div'),e=>e.offsetLeft)",
    ]);
    assert_eq!(result, json!([40, 40]));
}

#[test]
fn forced_visibility_geometry_does_not_make_hidden_children_focusable_or_hit_targets() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html>
        <section style="content-visibility:hidden;height:100px;width:100px">
        <button style="width:40px;height:30px">OK</button></section>"#,
        "--script",
        r#"(()=>{const b=document.querySelector('button');b.focus();
          return [b.offsetWidth,b.getBoundingClientRect().height,document.activeElement===b,b.checkVisibility(),document.elementFromPoint(12,14)===b]})()"#,
    ]);
    assert_eq!(out, json!([40, 30, false, false, false]));
}
#[test]
fn auto_visibility_remembers_content_size_across_offscreen_scrolls() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><body style="margin:0"><div style="height:3500px"></div><div id="box" style="content-visibility:auto;contain-intrinsic-size:auto 20px"><div style="height:80px" id="child">x</div></div>"#,
        "--script",
        r#"(async()=>{const events=[];box.addEventListener('contentvisibilityautostatechange',e=>events.push([e.skipped,e instanceof ContentVisibilityAutoStateChangeEvent]));const step=()=>new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve)));await step();const read=()=>[box.offsetHeight,child.checkVisibility({contentVisibilityAuto:true}),child.offsetHeight];const a=read();scrollTo(0,3500);await step();const b=read();scrollTo(0,0);await step();return [a,b,read(),events.slice(-2)]})()"#,
    ]);
    assert_eq!(
        out,
        json!([
            [20, false, 80],
            [80, true, 80],
            [80, false, 80],
            [[false, true], [true, true]]
        ])
    );
}

#[test]
fn backdrop_filters_sample_prior_pixels_inside_the_border_and_precede_children() {
    let source = r#"<!doctype html><style>
      body{margin:0;background:red}
      #card{position:absolute;left:10px;top:10px;width:50px;height:50px;backdrop-filter:invert(1);border-radius:10px;}
      #card i{display:block;width:20px;height:20px;background:green}
      #blur{position:absolute;left:80px;top:10px;width:20px;height:30px;background:blue}
      #blur div{height:100%;backdrop-filter:blur(12px)}
    </style><div id=card><i></i></div><div id=blur><div></div></div>"#;
    let bytes = run(&["screenshot", "--html", source, "--viewport", "120x80"]);
    let image = image::load_from_memory(&bytes).unwrap().to_rgb8();
    let pixel = |x, y| image.get_pixel(x, y).0;
    assert_eq!(pixel(5, 5), [255, 0, 0]);
    assert_eq!(pixel(20, 20), [0, 128, 0]);
    assert_eq!(pixel(40, 40), [0, 255, 255]);
    assert_eq!(pixel(59, 59), [255, 0, 0]);
    assert_eq!(pixel(80, 12), [0, 0, 255]);
    assert_eq!(pixel(99, 38), [0, 0, 255]);
}

#[test]
fn css_shape_percentages_relative_lines_and_evenodd_have_shared_paint_and_hit_geometry() {
    let html = r#"<!doctype html><style>
    body{margin:0}#a{width:120px;height:80px;background:green;
       clip-path:shape(evenodd from 0 0, hline to right, vline to bottom, hline to left, close,
                       move to 25% 25%, line by 50% 0, vline by 50%, hline by -50%, close)}
    </style><div id=a></div>"#;
    let points = json(&[
        "eval",
        "--html",
        html,
        "--script",
        "[[5,5],[60,40],[115,75]].map(([x,y])=>document.elementFromPoint(x,y)===a)",
    ]);
    assert_eq!(points, json!([true, false, true]));
    let bytes = run(&["screenshot", "--html", html, "--viewport", "120x80"]);
    let pixels = image::load_from_memory(&bytes).unwrap().to_rgb8();
    assert_eq!(pixels.get_pixel(5, 5).0, [0, 128, 0]);
    assert_eq!(pixels.get_pixel(60, 40).0, [255, 255, 255]);
    assert_eq!(pixels.get_pixel(115, 75).0, [0, 128, 0]);
}

#[test]
fn fragment_clips_masks_and_filters_sample_the_owning_element() {
    let source = r##"<!doctype html><base href="https://other.invalid/assets/"><style>body{margin:0;background:white}
    div{width:80px;height:40px;background:green}
    #a{clip-path:url("#left")}
    #b{mask-image:url("#right")}
    #c{filter:url("#negative");background:red}
    </style><div id=a></div><div id=b></div><div id=c></div>
    <svg width=0 height=0><defs>
    <clipPath id="left" clipPathUnits="objectBoundingBox"><rect width="0.5" height="1"/></clipPath>
    <mask id="right"><rect x="40" width="40" height="40" fill="white"/></mask>
    <filter id="negative" color-interpolation-filters="sRGB">
      <feColorMatrix type="matrix" values="-1 0 0 0 1 0 -1 0 0 1 0 0 -1 0 1 0 0 0 1 0"/>
    </filter></defs></svg>"##;
    let bytes = run(&["screenshot", "--html", source, "--viewport", "100x130"]);
    let pixels = image::load_from_memory(&bytes).unwrap().to_rgb8();
    let p = |x, y| pixels.get_pixel(x, y).0;
    assert_eq!(p(20, 20), [0, 128, 0]);
    assert_eq!(p(60, 20), [255, 255, 255]);
    assert_eq!(p(20, 60), [255, 255, 255]);
    assert_eq!(p(60, 60), [0, 128, 0]);
    assert_eq!(p(30, 100), [0, 255, 255]);
}

#[test]
fn mask_uses_fragment_from_an_image_resource_and_preserves_unclipped_shadow() {
    let source = r##"<!doctype html><style>body{margin:0;background:white}
    #a{width:80px;height:40px;background:green;
    mask-image:url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg'%3E%3Cdefs%3E%3Cmask id='m'%3E%3Crect width='40' height='40' fill='white'/%3E%3C/mask%3E%3C/defs%3E%3C/svg%3E#m")}
    #b{position:absolute;left:20px;top:60px;background:green;
    width:30px;height:30px;box-shadow:0 0 0 10px blue;
    mask-image:image(black),image(black);mask-clip:border-box,no-clip;mask-composite:exclude}
    </style><div id=a></div><div id=b></div>"##;
    let bytes = run(&["screenshot", "--html", source, "--viewport", "100x120"]);
    let pixels = image::load_from_memory(&bytes).unwrap().to_rgb8();
    assert_eq!(pixels.get_pixel(20, 20).0, [0, 128, 0]);
    assert_eq!(pixels.get_pixel(60, 20).0, [255, 255, 255]);
    assert_eq!(pixels.get_pixel(15, 70).0, [0, 0, 255]);
    assert_eq!(pixels.get_pixel(30, 70).0, [255, 255, 255]);
}

#[test]
fn anchor_math_keeps_percentages_fallbacks_and_prior_box_dimensions() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>
    main{position:relative;width:400px;height:200px}
    section{position:absolute;top:0;height:20px;anchor-name:--item;
      left:calc(anchor(--item right, 0px) + 5%);width:calc(anchor-size(--item width, 30px) + 10px)}
    aside{position:absolute;position-anchor:--item;left:calc(anchor(left) + anchor-size(width) / 2);
      top:calc(anchor(--missing bottom, anchor(bottom)) + 8px);width:20px;height:20px}
    </style><main><section></section><section></section><section></section><aside></aside></main>"#,
        "--script",
        "Array.from(document.querySelector('main').children,e=>[e.offsetLeft,e.offsetTop,e.offsetWidth])",
    ]);
    assert_eq!(
        out,
        json!([[20, 0, 40], [80, 0, 50], [150, 0, 60], [180, 28, 20]])
    );
}

#[test]
fn positioned_container_has_in_flow_anchor_and_stretched_areas() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>
    main{position:absolute;width:400px;height:400px;border:2px solid}
    section{position:absolute;position-anchor:--mark;place-self:stretch}
    aside{margin:150px 0 0 100px;width:150px;height:75px;anchor-name:--mark}
    </style><main><section id=t></section><aside></aside></main>"#,
        "--script",
        r#"['span-all','center','bottom right'].map(a=>{t.style.positionArea=a;return [t.offsetLeft,t.offsetTop,t.offsetWidth,t.offsetHeight]})"#,
    ]);
    assert_eq!(
        out,
        json!([[0, 0, 400, 400], [100, 150, 150, 75], [250, 225, 150, 175]])
    );
}

#[test]
fn position_try_cssom_restricts_descriptor_mutations_and_keeps_sheet_identity() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>
    @position-try --near { left: 10px; top: 25px; color: red; }
    section { position:absolute;width:60px;height:60px;left:3000px;position-try:--near }
    </style><section id=t></section>"#,
        "--script",
        r#"
    const r=document.styleSheets[0].cssRules[0],s=r.style;
    const s2=new CSSStyleSheet();s2.replaceSync(r.cssText);
    const a=[r instanceof CSSPositionTryRule,r.name,s instanceof CSSPositionTryDescriptors,
      s instanceof CSSStyleDeclaration,s===r.style,s.parentRule===r,s.length,s.color,s.left,t.offsetLeft];
    s.left='55px';s.positionArea='center';s.setProperty('display','none');
    a.push(s.left,t.offsetLeft,s['position-area'],s.getPropertyValue('display'),s2.cssRules[0].style.left);
    r.style='right:12px; background:blue';
    a.push(s.length,s.right,s.left);a
    "#,
    ]);
    assert_eq!(
        out,
        json!([
            true, "--near", true, true, true, true, 2, null, "10px", 10, "55px", 55, "center", "",
            "10px", 1, "12px", ""
        ])
    );
}

#[test]
fn collapsed_space_keeps_its_range_and_highlight_owner_across_inline_boundaries() {
    let source = r#"<!doctype html><style>body{margin:0;font:20px/30px monospace;}
    ::highlight(mark){background-color:rgba(0,0,255,.5);text-decoration:underline green 3px;text-underline-offset:5px}
    </style><body><span id=a>A </span><span id=b>BC</span><script>
    const r=new Range();r.setStart(a.firstChild,0);r.setEnd(b.firstChild,1);
    const s=new Range();s.selectNodeContents(a);
    CSS.highlights.set('mark',new Highlight(r,s));
    </script>"#;
    let out = json(&[
        "eval",
        "--html",
        source,
        "--script",
        "let t=new Range();t.setStart(a.firstChild,1);t.setEnd(a.firstChild,2);[t.getBoundingClientRect().width>10,a.offsetWidth,b.offsetLeft]",
    ]);
    assert_eq!(out, json!([true, 24, 24]));
    let bytes = run(&["screenshot", "--html", source, "--viewport", "100x65"]);
    let img = image::load_from_memory(&bytes).unwrap().to_rgb8();
    let [r, g, b] = img.get_pixel(18, 12).0;
    assert!((125..=130).contains(&r) && g == r && b == 255);
    assert!(
        img.enumerate_pixels()
            .any(|(x, y, p)| x == 18 && y > 20 && p.0 == [0, 128, 0])
    );
}

#[test]
fn scrollable_anchor_padding_extent_excludes_relative_shift_and_out_of_flow_items() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>
    main{position:relative;width:80px;height:80px;padding:10px;overflow:hidden;border:3px solid}
    aside{position:relative;left:20px;top:40px;min-width:180px;min-height:180px}
    div{anchor-name:--item;width:20px;height:20px}
    section{position:absolute;place-self:stretch;inset:0}
    </style><main><aside><div></div></aside><section id=t></section></main>"#,
        "--script",
        r#"['--invalid','--item','--other'].map(a=>{t.style.positionAnchor=a;return [t.offsetTop,t.offsetLeft,t.offsetWidth,t.offsetHeight]})"#,
    ]);
    assert_eq!(
        out,
        json!([[0, 0, 100, 100], [0, 0, 200, 200], [0, 0, 100, 100]])
    );
}

#[test]
fn fixed_anchor_center_shrink_wraps_intrinsic_contents() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>body{margin:0}
    header{anchor-name:--a;margin-left:60px;width:40px;height:20px}
    section{position:fixed;position-anchor:--a;justify-self:anchor-center;top:anchor(bottom)}
    </style><header></header><section id=t><div style="width:30px;height:20px"></div></section>"#,
        "--script",
        "[t.offsetWidth,t.offsetLeft,t.offsetTop]",
    ]);
    assert_eq!(out, json!([30, 65, 20]));
}

#[test]
fn image_data_clone_preserves_a_shared_view_in_workers_and_local_graphs() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html><body>",
        "--script",
        r#"(async()=>{
        const input=new ImageData(2,2);input.data[3]=127;
        const local=structuredClone([input,input.data,input]);local[0].data[0]=13;
        const script='onmessage=e=>{const [im,bytes]=e.data;im.data[0]++;postMessage([im,bytes,im.data===bytes])}';
        const w=new Worker(URL.createObjectURL(new Blob([script],{type:'text/javascript'})));
        const response=new Promise((resolve,reject)=>{w.onmessage=e=>resolve(e.data);w.onerror=reject});
        w.postMessage(local);
        const [img,data,same]=await response; w.terminate();
        return [input.data[0],local[0]===local[2],local[1]===local[0].data,same,img instanceof ImageData,
            data===img.data,img.width,img.height,data[0],data[3]];
    })()"#,
    ]);
    assert_eq!(out, json!([0, true, true, true, true, true, 2, 2, 14, 127]));
}

#[test]
fn header_lookups_and_iteration_normalize_names_and_blob_responses_filter_invalid_types() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html><p>test</p>",
        "--script",
        r#"(async()=>{
        const h=new Headers([['X-Field','A'],['x-FIELD','B'],['Z','last']]);
        const both=h.get('X-FiElD');h.set('x-field','C');h.delete('z');
        const invalid=await fetch(URL.createObjectURL(new Blob(['a'],{type:"not-a-type"})));
        const valid=await fetch(URL.createObjectURL(new Blob(['b'],{type:"text/plain"})));
        return [both,h.has('X-field'),[...h],invalid.headers.get('Content-Type'),valid.headers.get('Content-Type')];
    })()"#,
    ]);
    assert_eq!(
        out,
        json!(["A, B", true, [["x-field", "C"]], "", "text/plain"])
    );
}

#[test]
fn input_cloning_cancellation_and_form_owner_changes_preserve_live_state() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><form id=f><input id=a type=radio name=g checked></form>
    <input id=b type=radio name=g checked><input id=c type=checkbox>
    <input id=t list=suggestions><datalist id=suggestions></datalist>"#,
        "--script",
        r#"
    const log=[a.checked,b.checked,t.list===suggestions];
    f.append(b);log.push(a.checked,b.checked);
    c.indeterminate=true;c.checked=false;
    c.onclick=e=>{log.push(c.checked,c.indeterminate);e.preventDefault()};
    c.click();log.push(c.checked,c.indeterminate,c.matches(':indeterminate'));
    t.value='edited';const copy=t.cloneNode(),clone=c.cloneNode();
    copy.defaultValue='new';clone.defaultChecked=true;
    log.push(copy.value,clone.checked,clone.indeterminate);
    t.type='button';log.push(t.value,t.defaultValue,t.list);
    t.type='time';t.valueAsNumber=-3600000;log.push(t.value);
    log"#,
    ]);
    assert_eq!(
        out,
        json!([
            true, true, true, false, true, true, false, false, true, true, "edited", false, true,
            "edited", "edited", null, "23:00"
        ])
    );
}

#[test]
fn constraint_selectors_and_input_values_follow_live_attribute_changes() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>input:invalid{color:red}input:valid{color:green}</style>
      <form id=f><input id=t pattern="[a-z]{2}" value="ABC"><input id=n type=number min=1 max=10 value=4></form>
      <input id=c type=color><input id=r type=range step=.1 max=1><input id=e type=email multiple>"#,
        "--script",
        r#"const a=[getComputedStyle(t).color,f.matches(':invalid'),n.matches(':in-range')];
      t.value="ok";a.push(getComputedStyle(t).color,f.matches(':valid'));
      n.min="6";a.push(n.matches(':out-of-range'),f.querySelector(':invalid')===n);
      c.type='text';r.value='.62';e.value='a@exämle.com, b@お.com';a.push(c.value,r.value,e.value);
      a"#,
    ]);
    assert_eq!(
        out,
        json!([
            "rgb(255, 0, 0)",
            true,
            true,
            "rgb(0, 128, 0)",
            true,
            true,
            true,
            "",
            "0.6",
            "a@xn--exmle-hra.com,b@xn--t8j.com"
        ])
    );
}

#[test]
fn selectedcontent_updates_in_tree_order_and_filters_active_descendants() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><select id=a><button><selectedcontent id=mirror></selectedcontent></button>
    <option value=one>one</option><option value=two><b>two</b></option></select>
    <select id=b><option id=other value=three>three</option></select>"#,
        "--script",
        r#"(async()=>{
        const values=[mirror.textContent];a.value='two';values.push(mirror.innerHTML);
        const script=document.createElement('script');script.type='text/plain';script.textContent='hidden';
        a.options[1].firstChild.append(script);a.value='two';values.push(mirror.innerHTML);
        a.moveBefore(other,null);values.push(a.value,mirror.textContent);
        await Promise.resolve();values.push(mirror.textContent);return values;
    })()"#,
    ]);
    assert_eq!(
        out,
        json!(["one", "<b>two</b>", "<b>two</b>", "three", "two", "three"])
    );
}

#[test]
fn legacy_event_initializers_and_unforgeable_attributes_respect_dispatch() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html><div id=t></div>",
        "--script",
        r#"
    const own=e=>Object.getOwnPropertyDescriptor(e,'isTrusted');
    const a=new Event('x'),b=new KeyboardEvent('keydown',{key:'A'});
    const results=[own(a).get===own(b).get,own(a).configurable,own(a).enumerable,a.timeStamp>0];
    t.addEventListener('keydown',e=>{e.initKeyboardEvent('other',true,false,null,'B',2,'Alt',true);results.push(e.type,e.key,e.repeat)});
    t.dispatchEvent(b);
    const c=document.createEvent('CompositionEvent');
    try {t.dispatchEvent(c)}catch(e){results.push(e.name)}
    c.initCompositionEvent('compose',false,false,window,'a');
    results.push(c instanceof CompositionEvent,c instanceof UIEvent,c.data);
    const s=t.attachShadow({mode:'open'});s.innerHTML='<span></span>';
    s.firstChild.addEventListener('focus',e=>results.push(window.event===undefined));
    s.firstChild.dispatchEvent(new Event('focus'));results"#,
    ]);
    assert_eq!(
        out,
        json!([
            true,
            false,
            true,
            true,
            "keydown",
            "A",
            false,
            "InvalidStateError",
            true,
            true,
            "a",
            true
        ])
    );
}

#[test]
fn focus_endpoints_are_retargeted_and_mouse_offsets_follow_the_padding_box() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><div id=h></div><input id=b><div id=t style="position:absolute;left:40px;top:30px;border:4px solid"></div>"#,
        "--script",
        r#"
      const shadow=h.attachShadow({mode:'closed'});shadow.innerHTML='<input><input>';
      const focus=[];let offset;
      document.addEventListener('focus',e=>focus.push([e.target.id,e.relatedTarget?.id||'',e instanceof FocusEvent]),true);
      shadow.firstChild.focus();shadow.lastChild.focus();b.focus();
      const event=new MouseEvent('click',{clientX:50,clientY:60});
      t.addEventListener('click',e=>offset=[e.offsetX,e.offsetY]);t.dispatchEvent(event);
      [focus,offset,event.offsetX]"#,
    ]);
    assert_eq!(
        out,
        json!([[["h", "", true], ["b", "h", true]], [6, 26], 50])
    );
}

#[test]
fn observers_track_svg_coordinates_thresholds_zoom_and_logical_axes() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>body{margin:0}
      #box{width:60px;height:30px;padding:5px;border:2px solid;writing-mode:vertical-rl;zoom:2}
      #clipped{position:fixed;left:-50px;top:0;width:100px;height:20px}</style>
      <div id=box></div><div id=clipped></div>
      <svg width="200" height="100" viewBox="0 0 100 50"><rect id=shape x="4" y="3" width="40" height="20"/></svg>"#,
        "--script",
        r#"(async()=>{
        const resize=e=>new Promise(resolve=>{let o=new ResizeObserver(([entry])=>{
          const s=entry.contentBoxSize; o.disconnect();
          resolve([s===entry.contentBoxSize,Object.isFrozen(s),s[0].inlineSize,s[0].blockSize,
            entry.contentRect.width,entry.contentRect.left,entry.devicePixelContentBoxSize[0].inlineSize])
          });o.observe(e)});
        const hit=e=>new Promise(resolve=>{let o=new IntersectionObserver(([a])=>{
          o.disconnect();resolve([a.isIntersecting,a.intersectionRatio,a.boundingClientRect.width])
        },{threshold:.75});o.observe(e)});
        return Promise.all([resize(box),resize(shape),hit(clipped),hit(shape)]);
      })()"#,
    ]);
    assert_eq!(
        out,
        json!([
            [true, true, 30, 60, 60, 5, 60],
            [true, true, 40, 20, 40, 0, 40],
            [false, 0.5, 100],
            [true, 1, 80]
        ])
    );
}

#[test]
fn svg_attribute_mutations_refresh_intersection_geometry_in_viewport_units() {
    let out = json(&[
        "eval",
        "--viewport",
        "300x200",
        "--html",
        r#"<!doctype html><svg width=120 height=2000><rect id=t x=0 y="100vh" width=100 height=100 fill="blue"></rect></svg>"#,
        "--script",
        r#"(async()=>{
          let result=[];
          const obs=new IntersectionObserver(([a])=>result.push([a.boundingClientRect.y,a.isIntersecting]));
          obs.observe(t);const tick=()=>new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)));
          await tick();t.setAttribute("y","0");await tick();obs.disconnect();return result
        })()"#,
    ]);
    assert_eq!(out, json!([[208, false], [8, true]]));
}

#[test]
fn text_imports_keep_bytes_as_utf8_data_without_running_script() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html><body>",
        "--script",
        r#"(async()=>{
        const url=URL.createObjectURL(new Blob(["\ufeffself.mal=42;\n雪"],{type:"application/javascript"}));
        const attrs={with:{type:"text"}};
        const [a,b]=await Promise.all([import(url,attrs),import(url,attrs)]);
        const empty=await import("data:application/octet-stream,",attrs);
        return [a===b,a.default,typeof self.mal,empty.default];
    })()"#,
    ]);
    assert_eq!(out, json!([true, "self.mal=42;\n雪", "undefined", ""]));
}

#[test]
fn navigation_event_constructors_and_transition_rule_preserve_descriptors() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>@view-transition { navigation:auto; types: next reverse; }</style><body>"#,
        "--script",
        r#"const rule=document.styleSheets[0].cssRules[0];
      const e=new PageSwapEvent("swap",{activation:navigation.activation});
      const r=new PageRevealEvent("reveal");
      [rule instanceof CSSViewTransitionRule,rule.navigation,rule.types,e instanceof Event,e.activation===navigation.activation,
        e.viewTransition,r.viewTransition,r.type]"#,
    ]);
    assert_eq!(
        out,
        json!([
            true,
            "auto",
            ["next", "reverse"],
            true,
            true,
            null,
            null,
            "reveal"
        ])
    );
}

#[test]
fn parser_registry_choice_survives_mutation_and_clone_but_import_uses_document_default() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><div id=host customelementregistry=local>
      <span id=move><demo-panel></demo-panel></span></div><div id=other></div>"#,
        "--script",
        r#"let count=0;customElements.define('demo-panel',class extends HTMLElement{constructor(){super();++count}});
      const before=[host.htmlCustomElementRegistry,host.customElementRegistry,move.customElementRegistry,count];
      other.append(move);other.htmlCustomElementRegistry='late';
      const copy=move.cloneNode(true),loaded=document.importNode(move,true);
      before.concat([other.customElementRegistry===customElements,move.customElementRegistry,copy.firstChild.customElementRegistry,
        loaded.firstChild.customElementRegistry===customElements,count])"#,
    ]);
    assert_eq!(
        out,
        json!(["local", null, null, 0, true, null, null, true, 1])
    );
}

#[test]
fn canvas_color_conversion_distinguishes_display_gamut_and_pixel_storage() {
    let out = json(&[
        "eval",
        "--html",
        "<canvas width=3 height=2></canvas>",
        "--script",
        r#"const c=document.querySelector('canvas').getContext('2d',{colorSpace:'display-p3'});
        const opts={colorSpace:'srgb',pixelFormat:'rgba-float16'};
        const f=new ImageData(new Float16Array([1,0,0,1]),1,1,opts);
        c.putImageData(f,0,0);
        const r=c.getImageData(0,0,1,1), read=c.getImageData(0,0,1,1,opts);
        c.fillStyle="color(display-p3 1 0 0)";c.fillRect(1,0,1,1);
        const [red,green,blue,alpha]=c.getImageData(1,0,1,1,opts).data;
        const copy=c.createImageData(f), failures=[];
        for(const a of [()=>new ImageData(new Float16Array(4),1),()=>new ImageData(new Uint8ClampedArray(4),1,1,opts),
                        ()=>{structuredClone(f.data.buffer,{transfer:[f.data.buffer]});c.putImageData(f,0,0)}]){
          try{a()}catch(e){failures.push(e.name)}
        }
        [c.getContextAttributes().colorSpace,r.colorSpace,...r.data,read.data instanceof Float16Array,
          Math.abs(read.data[0]-1)<.01,red>1.08,green<-.2,blue<-.14,alpha,copy.colorSpace,
          copy.pixelFormat,copy.data.length,...failures]"#,
    ]);
    assert_eq!(
        out,
        json!([
            "display-p3",
            "display-p3",
            234,
            51,
            35,
            255,
            true,
            true,
            true,
            true,
            true,
            1,
            "srgb",
            "rgba-float16",
            4,
            "InvalidStateError",
            "InvalidStateError",
            "InvalidStateError"
        ])
    );
}

#[test]
fn cloned_half_float_image_data_and_transferred_p3_bitmap_keep_their_color_space() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html>",
        "--script",
        r#"(async()=>{
            const settings={colorSpace:'display-p3',pixelFormat:'rgba-float16'};
            const input=new ImageData(new Float16Array([1,0,0,1]),1,1,settings);
            const bitmap=await createImageBitmap(input);
            const local=structuredClone(input);
            const channel=new MessageChannel();
            const next=new Promise(resolve=>channel.port1.onmessage=e=>resolve(e.data));
            channel.port2.postMessage([input,bitmap],[bitmap]);
            const [image,b]=await next;
            const c=new OffscreenCanvas(1,1).getContext('2d',settings);
            c.drawImage(b,0,0);
            return [local.pixelFormat,local.colorSpace,image.pixelFormat,image.colorSpace,
              image.data instanceof Float16Array,bitmap.width,b.width,...c.getImageData(0,0,1,1).data]
        })()"#,
    ]);
    assert_eq!(
        out,
        json!([
            "rgba-float16",
            "display-p3",
            "rgba-float16",
            "display-p3",
            true,
            0,
            1,
            255,
            0,
            0,
            255
        ])
    );
}

#[test]
fn line_break_strictness_reflows_japanese_text_when_the_style_changes() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>div{font:20px/1 monospace;width:6.1ch}span{color:red}</style><div lang="ja">abcdefぁx<span>z</span></div>"#,
        "--script",
        r#"const p=document.querySelector("div");
        const offsets=['strict','loose','normal','strict'].map(rule=>{
            p.style.lineBreak=rule;
            return p.lastElementChild.getBoundingClientRect().left-p.getBoundingClientRect().left
        });
        [offsets[1]>offsets[0],offsets[2]===offsets[1],offsets[0]===offsets[3]]"#,
    ]);
    assert_eq!(out, json!([true, true, true]));
}

#[test]
fn floating_canvas_retains_extended_range_through_cropping_draw_and_transfer() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html>",
        "--script",
        r#"(async()=>{
           const options={colorSpace:"srgb",pixelFormat:"rgba-float16",colorType:"float16"};
           const canvas=new OffscreenCanvas(3,2), c=canvas.getContext("2d",options);
           const raw=new Float16Array([1,2,-1,1,.5,.75,.125,1]);
           const image=new ImageData(raw,2,1,options);
           c.putImageData(image,0,0,1,0,1,1);
           const crop=c.getImageData(0,0,2,1,options).data;
           const bitmap=await createImageBitmap(image);
           const port=new MessageChannel();
           const done=new Promise(resolve=>port.port1.onmessage=e=>resolve(e.data));
           port.port2.postMessage(bitmap,[bitmap]);
           c.drawImage(await done,0,1);
           const copy=c.getImageData(0,1,1,1,options).data;
           c.clearRect(0,1,1,1);
           const rest=c.getImageData(0,1,2,1,options).data;
           canvas.width=1;
           return [c.getContextAttributes().colorType,...crop,...copy,...rest,...c.getImageData(0,0,1,1,options).data]
        })()"#,
    ]);
    assert_eq!(
        out,
        json!([
            "float16", 0, 0, 0, 0, 0.5, 0.75, 0.125, 1, 1, 2, -1, 1, 0, 0, 0, 0, 0.5, 0.75, 0.125,
            1, 0, 0, 0, 0
        ])
    );
}

#[test]
fn canvas_options_observe_reentrant_context_selection_and_focus_paint_preserves_state() {
    let out = json(&[
        "eval",
        "--html",
        r#"<canvas width=50 height=30><button>Focus</button></canvas><input>"#,
        "--script",
        r#"const el=document.querySelector('canvas'),button=document.querySelector('button');
        const second=document.createElement('canvas'),result=[];
        let n=0,inner;
        const outer=second.getContext('2d',{get alpha(){n++;inner=second.getContext('bitmaprenderer');return false}});
        result.push(n,outer===null,inner===second.getContext('bitmaprenderer'));
        const c=el.getContext("2d"),path=new Path2D();
        path.rect(5,5,20,20);c.lineWidth=11;c.globalAlpha=.5;
        const painted=()=>c.getImageData(0,0,50,30).data.some(v=>v>0);
        c.drawFocusIfNeeded(path,button);result.push(painted());
        button.focus();c.drawFocusIfNeeded(path,button);result.push(painted(),c.lineWidth,c.globalAlpha);
        c.clearRect(0,0,50,30);
        const input=document.querySelector('input');input.focus();c.drawFocusIfNeeded(path,input);
        result.push(painted());
        result"#,
    ]);
    assert_eq!(out, json!([1, true, true, false, true, 11, 0.5, false]));
}

#[test]
fn rendered_text_observes_the_cascade_and_preserves_authored_breaks() {
    let out = json(&[
        "eval",
        "--html",
        r#"<main translate=no><div id=a> x <i> y </i><span hidden>b</span><br> z </div><p id=b></p></main>"#,
        "--script",
        r#"
        const el=document.getElementById('a'),p=document.getElementById('b');
        const result=[el.innerText,el.translate];
        el.translate=true;result.push(el.translate,el.getAttribute('translate'));
        el.setAttribute('translate','unknown');result.push(el.translate);
        el.style.textTransform='uppercase';result.push(el.innerText);
        p.style.whiteSpace='pre-wrap';p.textContent='  one\t two\n';
        result.push(p.innerText);
        const marker=document.createElement('q');
        el.replaceChildren('a','b',marker,'d','e');
        marker.outerText='c';
        result.push(Array.from(el.childNodes,n=>n.data));
        result"#,
    ]);
    assert_eq!(
        out,
        json!([
            "x y\nz",
            false,
            true,
            "yes",
            false,
            "X Y\nZ",
            "  one\t two\n",
            ["a", "bcd", "e"]
        ])
    );
}

#[test]
fn document_language_fallback_and_recursive_clicks_are_scoped() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><meta http-equiv=Content-Language content=ja><button>A</button><button lang=en>B</button>"#,
        "--script",
        r#"const [a,b]=document.querySelectorAll("button"),events=[];
            a.onclick=()=>{events.push('a');if(events.length<5)b.click()};
            b.onclick=()=>{events.push('b');if(events.length<5)a.click()};
            a.click();a.click();
            [a.matches(':lang(ja)'),b.matches(':lang(ja)'),b.matches(':lang(en)'),a.lang,events]"#,
    ]);
    assert_eq!(out, json!([true, false, true, "", ["a", "b", "a", "b"]]));
}

#[test]
fn mathml_has_its_own_namespace_and_live_style_and_dataset_objects() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html><math><mi data-key=1>x</mi></math>",
        "--script",
        r#"const m=document.querySelector("mi"),d=m.dataset;
        d.key="2";m.tabIndex=3;m.style.color="red";
        const other=document.createElementNS("urn:other","mi");
        [m instanceof MathMLElement,m instanceof Element,m instanceof HTMLElement,
          d===m.dataset,d instanceof DOMStringMap,m.getAttribute("data-key"),m.tabIndex,
          m.style.color,typeof other.dataset,other instanceof MathMLElement]"#,
    ]);
    assert_eq!(
        out,
        json!([
            true,
            true,
            false,
            true,
            true,
            "2",
            3,
            "red",
            "undefined",
            false
        ])
    );
}

#[test]
fn automatic_direction_rechecks_current_form_control_type() {
    let out = json(&[
        "eval",
        "--html",
        r#"<input dir=auto value="اختبر">"#,
        "--script",
        r#"const i=document.querySelector("input"),rtl=()=>i.matches(":dir(rtl)");
        const states=[rtl()];i.type="number";states.push(rtl());i.type="radio";i.value="א";
        states.push(rtl());i.type="button";states.push(rtl());states"#,
    ]);
    assert_eq!(out, json!([true, false, false, true]));
}

#[test]
fn focus_event_order_survives_a_popover_closed_during_blur() {
    let observed = json(&[
        "eval",
        "--html",
        r#"<button id=a></button><div id=p popover><button id=b autofocus></button></div>"#,
        "--script",
        r#"(async()=>{const events=[];
        for(const kind of ['beforetoggle','toggle'])p.addEventListener(kind,e=>events.push(kind+' '+e.newState));
        a.addEventListener('blur',()=>{events.push(document.activeElement.tagName);p.removeAttribute('popover')});
        b.addEventListener('focus',()=>events.push('focus'));
        a.focus();p.showPopover();await new Promise(r=>setTimeout(r,50));return events})()"#,
    ]);
    assert_eq!(
        observed,
        json!([
            "beforetoggle open",
            "BODY",
            "beforetoggle closed",
            "focus",
            "toggle closed",
            "toggle open"
        ])
    );
}

#[test]
fn class_initializers_can_mutate_the_constructor_and_reenter_construction() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html><body>",
        "--script",
        r#"
    const steps=[];
    class Control {
      static counter=0;
      #label='control';
      #note(){ steps.push(this.#label+'-'+this.n); }
      n=++Control.counter;
      nested=this.n===1?new Control():null;
      record=this.#note();
      update=Object.defineProperty(Control,'last',{value:this.n,configurable:true});
    }
    class Child extends Control {
      static counter=0;
      own=++Child.counter;
      get order(){return [this.n,this.own]}
    }
    const c=new Control(), d=new Child();
    let caught=false;
    class Fault { a=Object.freeze(Fault); b=(()=>{throw Error('init')})(); }
    try {new Fault()} catch(e){caught=e.message==='init'}
    [steps,Control.counter,Control.last,c.nested.n,d.order,caught,Object.isFrozen(Fault)]
    "#,
    ]);
    assert_eq!(
        out,
        json!([
            ["control-2", "control-1", "control-3"],
            3,
            3,
            2,
            [3, 1],
            true,
            true
        ])
    );
}

#[test]
fn unchanged_text_reflows_when_geometry_changes_and_reshapes_for_font_changes() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html>
    <style>body{margin:0}main{width:300px;font:16px/20px monospace}
    .large span{font-size:28px;letter-spacing:2px} .short{width:72px}
    .smaller div{height:13px} .flip{direction:rtl}</style>
    <main><div><span>word word word</span></div><div>second</div></main>"#,
        "--script",
        r#"const root=document.querySelector('main'),t=root.querySelector('span');
    const read=()=>{const rect=t.getBoundingClientRect();return [rect.width,rect.x,root.lastElementChild.offsetTop]};
    const a=read();root.className="smaller";const b=read();
    root.className="large";const c=read();root.className="short";const d=read();
    root.className="flip";const e=read();root.className="";const f=read();
    [a[0]===b[0],b[2],c[0]>a[0],d[2]>a[2],e[1]>a[1],JSON.stringify(f)===JSON.stringify(a)]"#,
    ]);
    assert_eq!(out, json!([true, 13, true, true, true, true]));
}

#[test]
fn iterators_preserve_custom_next_holes_closure_and_reentrant_getters() {
    let value = json(&[
        "eval",
        "--html",
        "<p>A</p><p>B</p>",
        "--script",
        r#"
    const log=[],items=[1,,3],base=Object.create(Array.prototype);
    Object.setPrototypeOf(items,base);
    Object.defineProperty(base,1,{get(){log.push('getter');return 2}});
    for (const n of items) {log.push(n);if(n===1)items.push(4)}
    const pair=Array.from(new Uint16Array([8,9]).entries());
    const it=[10,11].values(),proto=Object.getPrototypeOf(it),prev=proto.next;
    let calls=0;proto.next=function(){calls++;return prev.call(this)};
    for (const n of it){log.push(n);proto.next=prev}
    const close=[5,6].values();close.return=()=>{log.push('closed');return {done:true}};
    for(const x of close){log.push(x);break}
    const target={length:2,get 0(){return iter.next().value+2},1:40};
    const iter=Array.prototype.values.call(target);
    const first=iter.next(),end=iter.next();
    const nodes=Array.from(document.querySelectorAll('p'),e=>e.textContent);
    function* delegated(){yield* [null,undefined,3]}
    const gen=delegated(),a=gen.next(),b=gen.next();
    [log,pair,calls,first.value,end.done,nodes,a!==b,a.value,b.value===undefined,b.done,gen.next().value,gen.next().done]
    "#,
    ]);
    assert_eq!(
        value,
        json!([
            [1, "getter", 2, 3, 4, 10, 11, 5, "closed"],
            [[0, 8], [1, 9]],
            3,
            42,
            true,
            ["A", "B"],
            true,
            null,
            true,
            false,
            3,
            true
        ])
    );
}

#[test]
fn json_record_shapes_preserve_escapes_duplicates_numeric_keys_and_revivers() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html>",
        "--script",
        r#"
    const seen=[];
    const a=JSON.parse(String.raw`[{"x":1,"long":{"id":2}},{"x":3,"long":{"id":4}},{"x":5},{"x":6,"long":7,"y":8},{"x":9,"\u0078":10},{"0":-0,"a":11,"1":12},{"__proto__":2},{"__proto__":3},{"escaped\u0022key":13},{"escaped\u0022key":14}]`,
      (k,v,c)=>{if(k==='id')seen.push(c.source);return v});
    a[1].long.id=99;
    const desc=Object.getOwnPropertyDescriptor(a[1],'x');
    const nums=JSON.parse('[0,-0,1,-1,900000000,1000000000,-2147483648,1.25,2e3,-3.3e-2]');
    const malformed=['[{"a":1},{"a":2,}]','[{"a":1},{"a":02}]','{"\\x00":1}','-','[-01]'];
    const many=JSON.parse(JSON.stringify(Array.from({length:100},(_,i)=>({[i]:i,key:i}))));
    [seen,a[0].long.id,a[1].long.id,Object.keys(a[2]),a[3].y,a[4].x,Object.keys(a[5]),Object.is(a[5][0],-0),
     Object.getPrototypeOf(a[6])===Object.prototype,a[7].__proto__,a[8]['escaped"key'],a[9]['escaped"key'],
     desc.enumerable,desc.writable,desc.configurable,Object.is(nums[1],-0),...nums.slice(2),many[99][99],
     malformed.every(text=>{try{JSON.parse(text);return false}catch(e){return e instanceof SyntaxError}})]
    "#,
    ]);
    assert_eq!(
        out,
        json!([
            ["2", "4"],
            2,
            99,
            ["x"],
            8,
            10,
            ["0", "1", "a"],
            true,
            true,
            3,
            13,
            14,
            true,
            true,
            true,
            true,
            1,
            -1,
            900000000,
            1000000000,
            -2147483648i64,
            1.25,
            2000,
            -0.033,
            99,
            true
        ])
    );
}

#[test]
fn repeated_property_access_respects_reentrant_getters_and_prototype_edits() {
    let value = json(&[
        "eval",
        "--html",
        "<p id=x></p>",
        "--script",
        r#"
    const read=x=>x.count;
    const target={other:90,get count(){delete this.count;this.tail=21;return 3}};
    const out=[read(target),read(target)===undefined];
    const proto={count:7};
    const item=Object.create(proto);
    out.push(read(item));item.count=42;out.push(read(item),proto.count);
    delete item.count;out.push(read(item));
    Object.defineProperty(proto,'count',{get(){return this.other},configurable:true});
    item.other=13;out.push(read(item),read(item));
    const loop=(items)=>{let sum=0;for(const x of items)sum+=x.count;return sum};
    for(let turn=0;turn<10;turn++){
      const list=JSON.parse('[{"n":9,"count":4},{"n":8,"count":3}]');
      out.push(loop(list));
    }
    const writes=[],set=(o,n)=>o.count=n;
    const base={set count(n){writes.push(n);Object.defineProperty(this,'count',{value:n,writable:true})}};
    const dst=Object.create(base);set(dst,5);set(dst,7);out.push(dst.count,writes.length);
    const elm=document.getElementById('x');const getId=n=>n.id;
    out.push(getId(elm));elm.id="y";out.push(getId(elm));
    out"#,
    ]);
    assert_eq!(
        value,
        json!([
            3, true, 7, 42, 7, 7, 13, 13, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 1, "x", "y"
        ])
    );
}

#[test]
fn indexed_dom_reads_preserve_custom_properties_accessors_and_live_iteration() {
    let out = json(&[
        "eval",
        "--html",
        "<div><p id=x>A</p><p id=y>B</p></div>",
        "--script",
        r#"
    const d=document.querySelector('div'),snap=document.querySelectorAll('p'),live=d.children;
    const a=[snap[0]===d.firstChild,snap['01']===undefined,live.x===snap.item(0)];
    const names=[];
    for(const entry of live){
      names.push(entry.id);
      if(names.length===1){const z=document.createElement('p');z.id='z';d.append(z)}
    }
    const mark=Symbol('flag');snap[mark]=4;
    Object.defineProperty(snap,'length',{get(){return 42},configurable:true});
    a.push(names,snap.length,live.length,snap[mark]);delete snap.length;
    d.firstChild.remove();a.push(snap.length,snap[0].textContent,live[0].textContent);
    let calls=0;const proxy=new Proxy(snap,{get(obj,key){calls++;return obj[key]}});
    a.push(proxy[1].id,calls);a"#,
    ]);
    assert_eq!(
        out,
        json!([
            true,
            true,
            true,
            ["x", "y", "z"],
            42,
            3,
            4,
            2,
            "A",
            "B",
            "y",
            1
        ])
    );
}

#[test]
fn sorting_keeps_equal_records_stable_and_rechecks_mutated_properties() {
    let data = json(&[
        "eval",
        "--html",
        "<body>",
        "--script",
        r#"
    const out=[];
    for(let size of [0,1,2,7,8,9,17,64,239,1025]){
        const list=Array.from({length:size},(_,i)=>({rank:(i*31+11)%17,index:i}));
        const expected=[];
        for(let rank=0;rank<17;rank++)for(const rec of list)if(rec.rank===rank)expected.push(rec);
        const result=list.sort((a,b)=>a.rank-b.rank);
        out.push(result===list && list.length===size && list.every((r,i)=>r===expected[i]));
    }
    const sparse=[3,,1,2,,undefined];sparse.sort((a,b)=>a-b);
    out.push(sparse.slice(0,3).join(''),3 in sparse,4 in sparse,5 in sparse);
    const original=[{i:3},{i:2},{i:1}];let changed=false, stored=0;
    original.sort((a,b)=>{
        if(!changed){changed=true;Object.defineProperty(original,1,{set(x){stored=x.i}})}
        return a.i-b.i;
    });
    out.push(stored,original[0].i,original[2].i);
    const arr=[4,2,7];let writes=0,failed=false;
    try{arr.sort(()=>{writes++;throw new RangeError()})}catch(e){failed=e instanceof RangeError}
    out.push(failed,writes,arr.join(''));
    const source=[1,2,3];const seen=[];
    source.forEach(function(n,i,list){if(i===0)delete list[1];seen.push([n,i,list===source,arguments.length])});
    out.push(seen);out"#,
    ]);
    assert_eq!(
        data,
        json!([
            true,
            true,
            true,
            true,
            true,
            true,
            true,
            true,
            true,
            true,
            "123",
            true,
            false,
            false,
            2,
            1,
            3,
            true,
            1,
            "427",
            [[1, 0, true, 3], [3, 2, true, 3]]
        ])
    );
}

#[test]
fn for_in_checks_deletions_shadows_indices_and_proxy_prototypes() {
    let got = json(&[
        "eval",
        "--html",
        "<body>",
        "--script",
        r#"
    const parent={shared:10,later:2},obj=Object.create(parent);
    Object.defineProperty(obj,"shared",{value:22});
    obj[4]=1;obj.x=2;obj.stale=3;obj[Symbol('secret')]=4;
    Object.defineProperty(obj,'cost',{enumerable:true,get(){throw new Error("read accessor")}});
    const first=[];for(const k in obj){first.push(k);if(k==='x')delete obj.stale}
    const calls=[],proxy=new Proxy({a:2,b:4},{
      getPrototypeOf(){calls.push('prototype');return {last:5}},
      ownKeys(target){calls.push('own');return Reflect.ownKeys(target)}
    });
    const second=[];for(const k in proxy)second.push(k);
    const final=[];Object.defineProperty(Object.prototype,'visible',{configurable:true,enumerable:true,value:3});
    try{for(const key in {foo:2})final.push(key)}finally{delete Object.prototype.visible}
    const custom={a:1,b:2,return(){throw new Error('wrong close target')}};
    const proto=Object.getPrototypeOf(Object.getPrototypeOf([][Symbol.iterator]()));
    Object.defineProperty(proto,'return',{configurable:true,get(){throw Error('leaked iterator')}});
    try {for(const k in custom)break} finally {delete proto.return}
    function* entries(o){for(const k in o)yield k}
    const suspended=entries(custom);const a=suspended.next().value;delete custom.b;
    const cyclic=new Proxy({z:1},{getPrototypeOf(){return cyclic}});
    const keys=[];for(const k in cyclic)keys.push(k);
    [first,second,calls.includes("own"),calls.includes("prototype"),final,a,suspended.next().value,keys]"#,
    ]);
    assert_eq!(
        got,
        json!([
            ["4", "x", "cost", "later"],
            ["a", "b", "last"],
            true,
            true,
            ["foo", "visible"],
            "a",
            "return",
            ["z"]
        ])
    );
}

#[test]
fn argument_and_property_operands_preserve_reentry_defaults_and_aliasing() {
    let got = json(&[
        "eval",
        "--html",
        "<body>",
        "--script",
        r#"
        function plain(a,b,c){return [a.id,b,c===undefined]}
        function defaults(a,b=a*3,c=b+1){return [a,b,c]}
        function destruct({x},...rest){return [x,rest.length,rest[1]]}
        function mapped(a,b){a=2;arguments[1]=4;return [arguments[0],b]}
        function closed(a){return () => ++a}
        function useComputed(o,key){return [o[(o={x:5},key)],o[key]]}
        function shorthand(base){return base.x + base.y}
        function duplicate(a,a){return a}
        let tdz=false;try{(function(a=b,b=2){}())}catch(e){tdz=e instanceof ReferenceError}
        const f=closed(7);
        const attrs={get x(){this.y+=1;return 3},y:4};
        const getter={get v(){return [3,2,1].sort((a,b)=>Math.sign(a-b)).join('')}};
        let called=0;
        const many=Array.of(0,1,2,3,4,5,6,7,8).map(function(x,i,a){
           called++;if(i===0)try{JSON.parse('{')}catch{};return x*2+a.length
        });
        const copied=Object.assign({},getter);
        [plain({id:6},2),defaults(2),destruct({x:1},3,5),mapped(6,7),f(),f(),
         useComputed({x:4},'x'),shorthand(attrs),duplicate(6,9),tdz,many[8],
         called,copied.v,Math.max(1,3,2,5),Math.min(9,4,8,3,1,5),eval('23 + 2')]
        "#,
    ]);
    assert_eq!(
        got,
        json!([
            [6, 2, true],
            [2, 6, 7],
            [1, 2, 5],
            [2, 4],
            8,
            9,
            [4, 5],
            8,
            9,
            true,
            25,
            9,
            "123",
            5,
            1,
            25
        ])
    );
}

#[test]
fn retained_event_objects_keep_their_wrappers_across_redispatch_and_nested_events() {
    let got = json(&[
        "eval",
        "--html",
        "<button id=a>child</button>",
        "--script",
        r#"
        const a = document.getElementById('a'), data={}, evt=new CustomEvent('go',{detail:data,bubbles:true});
        let count=0;
        const original=new WeakRef(evt);
        const prior=WeakRef.prototype.deref;
        const kept=[];
        const secondary=new Event('other');
        let ok=true;
        a.addEventListener('other',e=>{ok&&=e===secondary && e.currentTarget===a;});
        document.addEventListener('go',e=>{
            ok&&=e===evt && e.currentTarget===document && e.target===a && e.detail===data;
            count++;a.dispatchEvent(secondary);
            ok&&=e.currentTarget===document;
        });
        WeakRef.prototype.deref=()=>{throw Error('observable weak dereference')};
        try {
           for(let i=0;i<20;i++) {
               kept.push(new Event('change'));
               a.dispatchEvent(evt);
           }
        } finally { WeakRef.prototype.deref=prior }
        [ok,count,evt.currentTarget===null,original.deref()===evt,new Set(kept).size]
        "#,
    ]);
    assert_eq!(got, json!([true, 20, true, true, 20]));
}

#[test]
fn slots_and_closed_event_paths_are_snapshotted_before_callbacks() {
    let got = json(&[
        "eval",
        "--html",
        "<body>",
        "--script",
        r#"(()=>{
const host=document.createElement('div'), item=document.createElement('p');
const root=host.attachShadow({mode:'closed'}),slot=document.createElement('slot');
host.append(item);root.append(slot);
const info=[], names=new Map([[item,'item'],[slot,'slot'],[root,'root'],[host,'host']]);
for(const t of [item,slot,root,host])t.addEventListener('probe',e=>{
 info.push([names.get(e.currentTarget),names.get(e.target),e.eventPhase,e.composedPath().map(x=>names.get(x)).join('.')]);
 if(t===item)slot.remove();
});
const first=new CustomEvent('probe',{bubbles:true,composed:false});item.dispatchEvent(first);
const child=document.createElement('span');root.appendChild(child);names.set(child,'child');
const second=new Event('probe',{bubbles:true,composed:true});child.dispatchEvent(second);
return [info,first.target===item,second.target===host,second.composedPath().length];
})()"#,
    ]);
    assert_eq!(
        got,
        json!([
            [
                ["item", "item", 2, "item.host"],
                ["slot", "item", 3, "item.slot.root.host"],
                ["root", "item", 3, "item.slot.root.host"],
                ["host", "item", 3, "item.host"],
                ["root", "child", 3, "child.root.host"],
                ["host", "host", 2, "host"]
            ],
            true,
            true,
            0
        ])
    );
}

#[test]
fn events_snapshot_legacy_visibility_and_retarget_identical_endpoints() {
    let got = json(&[
        "eval",
        "--html",
        "<body>",
        "--script",
        r#"
      const host=document.createElement('div'),node=document.createElement('div');
      host.appendChild(node);
      const shadow=host.attachShadow({mode:'open'});
      const out=[];
      node.addEventListener('move',e=>{out.push(window.event===e);shadow.append(node)});
      node.addEventListener('move',e=>out.push(window.event===e));
      const move=new MouseEvent('move',{relatedTarget:host});node.dispatchEvent(move);
      out.push(move.target===node,move.relatedTarget===host);
      const focus=new FocusEvent('probe',{composed:true,bubbles:true,relatedTarget:node});
      for (const item of [node,shadow,host])item.addEventListener('probe',e=>{
          out.push(e.target===node,e.relatedTarget===node,e.composedPath().length);
      });
      node.dispatchEvent(focus);
      out.push(focus.target===null,focus.relatedTarget===null);
      out"#,
    ]);
    assert_eq!(
        got,
        json!([
            true, true, true, true, true, true, 2, true, true, 2, true, true
        ])
    );
}

#[test]
fn dictionary_property_caches_follow_same_width_descriptor_changes() {
    let got = json(&[
        "eval",
        "--html",
        "<body>",
        "--script",
        r#"
    const results=[];
    function put(o,v){'use strict';o.nameField=v;return o.nameField}
    function read(o){return o.testField}
    const object=Object.create(null);
    for(let i=0;i<1100;i++)object['key'+i]=i;
    for(let i=0;i<20;i++)put(object,i);
    Object.defineProperty(object,'nameField',{writable:false});
    try{put(object,123);results.push(false)}catch(e){results.push(e instanceof TypeError)}
    results.push(object.nameField);
    Object.defineProperty(object,'nameField',{writable:true});
    results.push(put(object,17));
    Object.defineProperty(object,'testField',{set(v){},configurable:true});
    for(let i=0;i<10;i++)read(object);
    Object.defineProperty(object,'testField',{get(){return 41}});
    results.push(read(object));
    Object.defineProperty(object,'testField',{get:undefined});
    results.push(read(object)===undefined);
    results"#,
    ]);
    assert_eq!(got, json!([true, 19, 17, 41, true]));
}

#[test]
fn short_callbacks_observe_shape_and_value_changes_and_never_replay_effects() {
    let got = json(&[
        "eval",
        "--html",
        "<body>",
        "--script",
        r#"
    const out=[],rows=[{v:0},{v:3},{v:1}];
    const read=x=>x.v;
    const compare=(a,b)=>a.v-b.v;
    const option=(x)=>x.v||x.fallback;
    const numeric=x=>x*3+1;
    for(let i=0;i<20;i++){rows.map(read);rows.sort(compare);rows.map(option);[1,2].map(numeric)}
    out.push(rows.map(read).join(','));
    let gets=0,probes=0,conversions=0,misses=0;
    const value={valueOf(){conversions++;return 5}};
    const changed={get v(){gets++;return 9}};
    const proxied=new Proxy({v:4},{get(t,p,r){probes++;return Reflect.get(t,p,r)}});
    out.push([changed,proxied,Object.create({v:7})].map(read));
    const descriptors={v:11};[descriptors].map(read);
    Object.defineProperty(descriptors,'v',{get(){gets++;return 13}});
    out.push([descriptors].map(read)[0]);
    out.push([value,-3].map(numeric));
    out.push([{v:10,get fallback(){throw 'e'}},{v:0,fallback:8}].map(option));
    try{[1n].map(numeric)}catch(e){out.push(e instanceof TypeError)}
    try{[{get v(){misses++;throw 'missing'}}].map(read)}catch(e){out.push(e)}
    out.push(gets,probes,conversions,misses);
    out.push([NaN,0,2].map(x=>x===x),[0,-0].map(x=>Object.is(-0,x/3)));
    const divide=x=>x/3;
    out.push([0,-0].map(divide).map(x=>Object.is(x,-0)));
    out.push([1,3,5,7].filter(x=>x>2&&x<6));
    out.push(['a','b'].map(x=>x+1));
    const seen=[];[1,2].forEach(x=>seen.push(x));out.push(seen);
    out"#,
    ]);
    assert_eq!(
        got,
        json!([
            "0,1,3",
            [9, 4, 7],
            13,
            [16, -8],
            [10, 8],
            true,
            "missing",
            2,
            1,
            1,
            1,
            [false, true, true],
            [false, true],
            [false, true],
            [3, 5],
            ["a1", "b1"],
            [1, 2]
        ])
    );
}

#[test]
fn record_literals_preserve_evaluation_order_suspension_and_fresh_descriptors() {
    let got = json(&[
        "eval",
        "--html",
        "<body>",
        "--script",
        r#"
        const out=[], log=[];
        function row(n) {
            let x=n;
            return { x, label:'id'+(x+=1), data:{count:x,initial:n}, later:x++, final:x };
        }
        const a=row(3), b=row(9), c=row(3);
        const attrs=Object.getOwnPropertyDescriptor(a,'label');
        out.push(Object.keys(a).join(','),a.x,a.label,a.data.count,a.later,a.final,
            a!==c,a.data!==c.data,Object.getPrototypeOf(c)===Object.prototype,
            attrs.enumerable,attrs.configurable,attrs.writable);
        delete a.label;Object.freeze(a);b.data.count=0;
        out.push(row(3).label,c.data.count);
        const bad={get value(){log.push(2);throw 1}};
        try{const p={a:log.push(1), b:bad.value,c:log.push(3)}}catch{}
        const dupe={a:log.push(4),a:log.push(5)};
        const proto={z:6};
        const special={__proto__:proto,0:1,'01':2};
        const dynamic={...special, ['k']:7, get r(){return this.k}, x(){return 5}};
        out.push(log,dupe.a,special.z,Object.keys(special).join(','),dynamic.r,dynamic.x());
        function* make(){return {a:yield 1, b:yield 2, c:'end'}}
        const it=make();out.push(it.next().value,it.next(7).value,it.next(9).value);
        const discard=Object.defineProperty(Object.prototype,'bar',{set(){throw 'setter'},configurable:true});
        try{out.push(({foo:5,bar:7}).bar)}finally{delete Object.prototype.bar}
        out"#,
    ]);
    assert_eq!(
        got,
        json!(["x,label,data,later,final",3,"id4",4,4,5,true,true,true,true,true,true,
        "id4",4,[1,2,4,5],4,6,"0,01",7,5,1,2,{"a":7,"b":9,"c":"end"},7])
    );
}

#[test]
fn property_writes_keep_the_actual_receiver_and_observe_accessors() {
    let got = json(&[
        "eval",
        "--html",
        "<body>",
        "--script",
        r#"
        const parent={x:1}, out=[];
        const child={__proto__:parent, put(v){super.x=v;return this.x}};
        for(let i=0;i<25;i++)child.put(i);
        out.push(parent.x,child.x);
        Object.freeze(child);
        try{child.put(7)}catch{}
        out.push(child.x,parent.x);
        const calls=[];
        Object.defineProperty(parent,'x',{configurable:true,set(v){calls.push(this===child,v)}});
        child.put(10);child.put(12);out.push(calls);
        function change(o,v){'use strict';o.x=v}
        const ordinary={x:1};for(let i=0;i<40;i++)change(ordinary,i);
        const proxy=new Proxy(ordinary,{set(t,k,v){out.push(v);return false}});
        try{change(proxy,77)}catch(e){out.push(e instanceof TypeError)}
        out.push(ordinary.x);
        const list=[1,2,3,4];function resize(n){list.length=n}resize(3);resize(1);resize(4);
        out.push(1 in list,2 in list);
        out"#,
    ]);
    assert_eq!(
        got,
        json!([
            1,
            24,
            24,
            1,
            [true, 10, true, 12],
            77,
            true,
            39,
            false,
            false
        ])
    );
}

#[test]
fn replacing_text_owners_rebinds_paint_and_recomputes_geometry() {
    let style = r#"<style>
        body{margin:0;font:18px sans-serif}
        .new{width:68px;color:blue;background:#fafafa;text-decoration:underline}
        .old{width:300px;color:red}
        .large{font:26px serif;direction:rtl;color:green}
        </style>"#;
    let content = r#"<section class=new>Project status</section><div class=large>العربية</div><div>Repeat</div><div>Repeat</div>"#;
    let fresh = format!("{style}<main id=container>{content}</main>");
    let changed = format!(
        r#"{style}<main id=container><section class=old>Project status</section><div>العربية</div><div>Repeat</div><div>Repeat</div></main>
        <script>
        const list=document.getElementById('container');
        const before=list.firstElementChild.getBoundingClientRect().height;
        const detached=list.firstChild;
        list.innerHTML='{content}';
        detached.style.color='orange';
        const after=list.firstElementChild.getBoundingClientRect().height;
        if(!(after>before))list.textContent='unexpected size';
        </script>"#
    );
    let render = |source: &str| {
        let png = run(&["screenshot", "--html", source, "--viewport", "320x190"]);
        image::load_from_memory(&png).unwrap().to_rgba8()
    };
    let expected = render(&fresh);
    assert!(expected.pixels().any(|p| p[2] > 180 && p[0] < 100));
    assert_eq!(render(&changed), expected);
}

#[test]
fn inherited_lookups_check_each_prototype_and_reenter_getters_safely() {
    let got = json(&[
        "eval",
        "--html",
        "<div id=box>hello</div>",
        "--script",
        r#"
      const out=[], top={data:1};
      const mid=Object.create(top), child=Object.create(mid);
      const subject=Object.create(child);
      function read(x){return x.data}
      for(let n=0;n<100;n++)read(subject);
      top.data=2;out.push(read(subject));
      mid.data=3;out.push(read(subject));delete mid.data;
      let calls=0;
      Object.defineProperty(top,'data',{configurable:true,get(){
        calls++;if(calls===3){Object.defineProperty(mid,'data',{value:19,configurable:true})}
        return this===subject?7:0;
      }});
      out.push(read(subject),read(subject),read(subject),read(subject),calls);
      delete mid.data;
      Object.setPrototypeOf(mid,{data:88});out.push(read(subject));
      let intercepted=0;
      Object.setPrototypeOf(mid,new Proxy({data:24},{get(t,k,r){intercepted++;return Reflect.get(t,k,r)}}));
      out.push(read(subject),read(subject),intercepted);
      const dictionary=Object.create({id2:'old'});
      for(let i=0;i<1100;i++)dictionary['p'+i]=i;
      const derived=Object.create(Object.create(dictionary));
      function lookup(x){return x.id2}
      for(let i=0;i<20;i++)lookup(derived);
      dictionary.id2='new';out.push(lookup(derived));
      const box=document.getElementById('box');
      function text(x){return x.textContent}
      for(let i=0;i<40;i++)text(box);
      Object.defineProperty(HTMLElement.prototype,'textContent',{value:'changed',configurable:true});
      out.push(text(box));delete HTMLElement.prototype.textContent;
      out.push(text(box));box.firstChild.data='next';out.push(text(box));
      out"#,
    ]);
    assert_eq!(
        got,
        json!([
            2, 3, 7, 7, 7, 19, 3, 88, 24, 24, 2, "new", "changed", "hello", "next"
        ])
    );
}

#[test]
fn a_loading_child_reports_beforeunload_before_location_returns() {
    let got = json(&[
        "eval",
        "https://example.test/",
        "--html",
        r#"<!doctype html><body><script>const events=[];window.record=x=>events.push(x);</script><iframe srcdoc="<body><script>let notified=false;onbeforeunload=()=>{notified=true;parent.record('before');location.href='about:blank#blocked'};location.replace('about:blank');parent.record(notified?'before-return':'late');</script>"></iframe>"#,
        "--script",
        "events",
    ]);
    assert_eq!(got, json!(["before", "before-return"]));
}

#[test]
fn direct_return_operands_keep_constructor_checks_cleanup_and_suspension() {
    let result = json(&[
        "eval",
        "--html",
        "<body>",
        "--script",
        r#"
        let count=0;
        const items={
          [Symbol.iterator](){return this},
          next(){return {value:4,done:false}},
          return(){count++;return {done:true}}
        };
        function first(){for(const x of items)return x*3}
        function cleanup(){try{return 2}finally{count++;return 8}}
        function* suspended(){return 1+(yield 4)}
        function empty(){return;}
        class Base{ constructor(){this.valid=true;return false} }
        class Child extends Base { constructor(){super();return 2} }
        let caught=false;try{new Child()}catch(e){caught=e instanceof TypeError}
        const gen=suspended();
        [first(),cleanup(),count,gen.next().value,gen.next(5).value,empty()===undefined,
        (new Base()).valid,caught,[{value:1},{value:4}].map(x=>x.value+1)]"#,
    ]);
    assert_eq!(result, json!([12, 8, 2, 4, 6, true, true, true, [2, 5]]));
}

#[test]
fn collections_and_qualified_attributes_keep_live_and_overridden_reads() {
    let out = json(&[
        "eval",
        "--html",
        "<body><main id=where><i id=first>alpha</i><b>beta</b></main></body>",
        "--script",
        r#"
      const where=document.getElementById('where'), live=where.children, fixed=where.querySelectorAll('*');
      const take=live[Symbol.iterator](), first=take.next().value, out=[first.textContent];
      first.setAttribute("DaTa-PRice","60");
      first.setAttribute("x:name","plain");
      first.setAttributeNS("urn:demo","p:color","orange");
      out.push(first.getAttribute("DATA-price"),first.hasAttribute('P:color'),first.getAttribute('p:color'),first.getAttribute('x:name'));
      first.setAttribute('p:color','green');out.push(first.getAttributeNS("urn:demo","color"));
      first.removeAttribute("X:Name");out.push(first.hasAttribute("x:name"));
      const svg=document.createElementNS("http://www.w3.org/2000/svg","svg");
      svg.setAttribute("viewBox","0 0 5 5");out.push(svg.hasAttribute('viewBox'),svg.hasAttribute('viewbox'));
      const tail=document.createElement('em');
      tail.textContent="after";where.append(tail);
      out.push(take.next().value.textContent,take.next().value.textContent,take.next().done,fixed.length,live.length);
      const prior=Object.getOwnPropertyDescriptor(NodeList.prototype,'length');
      let n=0;
      Object.defineProperty(NodeList.prototype,'length',{configurable:true,get(){n++;return 1}});
      try{out.push(Array.from(fixed).length,n>0)}finally{Object.defineProperty(NodeList.prototype,'length',prior)}
      const itr=fixed[Symbol.iterator]();
      out.push(itr.next().value===first);
      Object.defineProperty(fixed,'length',{value:1,configurable:true});
      out.push(itr.next().done,fixed.length);delete fixed.length;
      out.push(fixed.length);out"#,
    ]);
    assert_eq!(
        out,
        json!([
            "alpha", "60", true, "orange", "plain", "green", false, true, false, "beta", "after",
            true, 2, 3, 1, true, true, true, 1, 2
        ])
    );
}

#[test]
fn numeric_sort_matches_ordinary_calls_and_checks_all_records_before_reuse() {
    let got = json(&[
        "eval",
        "--html",
        "<body>",
        "--script",
        r#"
        const out=[],items=Array.from({length:513},(_,i)=>({
            id:i,group:i%9,score:(i%27-13)/3,tie:i%11,
        }));
        function same(list,cmp){
            const control=list.slice().sort((a,b)=>Reflect.apply(cmp,undefined,[a,b]));
            const actual=list.slice().sort(cmp);
            const copy=list.toSorted(cmp);
            return control.every((value,i)=>Object.is(value,actual[i])&&Object.is(value,copy[i]));
        }
        out.push(same(items,(a,b)=>a.group-b.group||b.score-a.score||a.tie-b.tie));
        out.push(same(items,(a,b)=>(a.score*3+a.group)%7-(b.score*3+b.group)%7));
        const special=items.map(o=>o.score);
        special.splice(63,5,NaN,0,-0,Infinity,-Infinity);
        out.push(same(special,(a,b)=>a-b));
        items[49].score=NaN;items[9].score=Infinity;
        out.push(same(items,(a,b)=>b.score-a.score||a.group-b.group));
        const read=(a,b)=>a.score-b.score;
        items.sort(read);items[513]=Object.create({score:-1000});
        out.push(items.sort(read)[0].score===-1000);
        let calls=0;
        const guarded=Array.from({length:64},(_,i)=>({score:i}));
        const last=guarded[63];
        Object.defineProperty(last,"score",{get(){calls++;return -1}});
        guarded.sort(read);
        out.push(calls>0,guarded[0]===last);
        const values=Array.from({length:36},(_,i)=>({score:36-i}));
        let once=0;
        values[31]=new Proxy(values[31],{get(t,k){once++;return t[k]}});
        values.sort(read);
        out.push(once>0,values[0].score===1);
        const logs=[];
        const dynamic=Array.from({length:41},(_,i)=>({val:i}));
        dynamic.sort((a,b)=>{if(logs.length===0)dynamic[0].val=90; logs.push(0);return a.val-b.val});
        out.push(logs.length>0,dynamic[40].val===90);
        let uncaught=0;
        Object.defineProperty(dynamic[37],"val",{get(){uncaught++;throw Error("special")}});
        try{dynamic.sort((a,b)=>a.val-b.val)}catch{}
        out.push(uncaught===1);
        const typed=new Float64Array(special);
        typed.sort((a,b)=>a-b);out.push(typed.length===special.length);
        out"#,
    ]);
    assert_eq!(
        got,
        json!([
            true, true, true, true, true, true, true, true, true, true, true, true, true
        ])
    );
}

#[test]
fn line_reuse_respects_wrapping_indentation_floats_and_columns() {
    const STYLE: &str = r#"<style>
          body{margin:0;font:15px/19px sans-serif}
          #outer{width:260px}
          p{margin:0;padding:0}
          .same p{background:#efe;text-align:left}
          .shift p{text-align:right;text-indent:22px}
          .thin p{width:94px;text-align:justify}
          .float b{display:block;float:left;width:65px;height:42px;background:orange}
          .columns{columns:2;column-gap:12px}
        </style>"#;
    let paint = |from: &str, to: &str| {
        let html = format!(
            r#"{STYLE}<section id="outer" class="{from}"><b></b>
          <p>A short line of text plus a few more words that wrap</p>
          <p>More text in a second paragraph.</p></section><script>
             const root=document.getElementById('outer');
             void root.offsetHeight;
             root.className="{to}";
             void root.lastElementChild.getBoundingClientRect();
          </script>"#
        );
        let bytes = run(&["screenshot", "--html", &html, "--viewport", "320x260"]);
        image::load_from_memory(&bytes).unwrap().to_rgba8()
    };
    for (from, to) in [
        ("", "same"),
        ("same", "shift"),
        ("shift", "thin"),
        ("same", "float"),
        ("float", "same"),
        ("same", "columns"),
        ("columns", "same"),
    ] {
        assert_eq!(paint(from, to), paint(to, to), "{from} to {to}");
    }
}

#[test]
fn inline_declarations_follow_dom_writes_reactions_and_independent_clones() {
    let got = json(&[
        "eval",
        "--html",
        "<!doctype html><body>",
        "--script",
        r#"(()=>{
const out=[];
class Watch extends HTMLElement{
  static get observedAttributes(){return ['style']}
  attributeChangedCallback(k,old,v){
    if(v && v.includes('width: 23px') && !this.edited){
      this.edited=true;
      this.style.height='13px';
    }
  }
}
customElements.define('x-watch',Watch);
const el=document.createElement('x-watch');document.body.append(el);
const s=el.style;
s.cssText='display:block; margin: 4px 6px; width: 23px; color: green !important';
out.push(s.width,s.height,s.marginLeft,s.getPropertyPriority('color'));
el.setAttribute("style","display: block; height: 16px; --a: Test; padding: 2px");
out.push(s.width,s.height,s.getPropertyValue('--a').trim(),s.paddingTop);
s.height='bad-unit';out.push(s.height);
const observer=new MutationObserver(()=>{});
observer.observe(el,{attributes:true,attributeOldValue:true,attributeFilter:['style']});
const before=el.getAttribute('style');s.height="25px";
out.push(observer.takeRecords()[0]?.oldValue===before);
const b=el.cloneNode(true);document.body.append(b);
b.style.height='34px';
out.push(s.height,b.style.height);
for(let i=0;i<12;i++){
  el.style.height=i%2?'17px':'42px';
  if(el.offsetHeight!==(i%2?21:46))return ['stale',i,el.offsetHeight];
}
el.removeAttribute('style');out.push(s.length,s.cssText);
s.cssText='border:1px solid red;--Color: 1;--color:2';
out.push(s.getPropertyValue('--Color').trim(),s.getPropertyValue('--color').trim(),s.borderTopWidth);
return out;
})()"#,
    ]);
    assert_eq!(
        got,
        json!([
            "23px",
            "13px",
            "6px",
            "important",
            "",
            "16px",
            "Test",
            "2px",
            "16px",
            true,
            "25px",
            "34px",
            0,
            "",
            "1",
            "2",
            "1px"
        ])
    );
}

#[test]
fn shared_dom_shapes_do_not_share_expandos_prototypes_or_event_state() {
    let got = json(&[
        "eval",
        "--html",
        "<body><div id='a'>one</div><div id='b'>two</div></body>",
        "--script",
        r#"
       const a=document.getElementById('a'),b=document.getElementById('b'),out=[];
       const show=x=>[x.id,x.textContent,x.privateValue??null];
       for(let i=0;i<40;i++){show(a);show(b)}
       a.privateValue=1;b.privateValue=2;delete a.privateValue;
       out.push(show(a),show(b));
       Object.defineProperty(a,'textContent',{value:'hidden',configurable:true});
       out.push(show(a),show(b));delete a.textContent;
       const proto=Object.create(Object.getPrototypeOf(a));
       Object.defineProperty(proto,'id',{get(){return 'new'}});
       Object.setPrototypeOf(a,proto);out.push(show(a),show(b));
       const events=Array.from({length:70},(_,i)=>new CustomEvent('e',{detail:i}));
       const read=e=>[e.detail,e.isTrusted,e.target?.id];
       for(let i=0;i<events.length;i++)(i%2?a:b).dispatchEvent(events[i]);
       out.push(read(events[0]),read(events[1]),read(events[68]),events[0]!==events[1]);
       events[0].local=13;
       out.push(events[1].local===undefined,!Reflect.deleteProperty(events[0],'isTrusted'));
       const clone=b.cloneNode(true);out.push(show(clone));
       out"#,
    ]);
    assert_eq!(
        got,
        json!([
            ["a", "one", null],
            ["b", "two", 2],
            ["a", "hidden", null],
            ["b", "two", 2],
            ["new", "one", null],
            ["b", "two", 2],
            [0, false, "b"],
            [1, false, "new"],
            [68, false, "b"],
            true,
            true,
            true,
            ["b", "two", null]
        ])
    );
}

#[test]
fn built_in_array_outputs_distinguish_holes_from_observable_species_writes() {
    let got = json(&[
        "eval",
        "--html",
        "<body>",
        "--script",
        r#"(()=>{
  const result=[];
  const source=[3,,5,6];
  const mapped=source.map((n,k)=>{if(k===0)delete source[2];return n+1});
  result.push(mapped.length,Object.keys(mapped),mapped[0],mapped[3]);
  let exposed;const writes=[];
  function Setter(n){const a=new Array(n);exposed=a;return new Proxy(a,{defineProperty(t,k,d){
    writes.push([k,d.value]);return Reflect.defineProperty(t,k,d);
  }})}
  class Custom extends Array {static get [Symbol.species](){return Setter}}
  const before=[];
  const filtered=new Custom(4,7,9).filter((n,i)=>{before.push(exposed.length);return n!==7});
  result.push(filtered.join(),before,writes.splice(0));
  let built=Array.from.call(Setter,{length:2,0:5,1:3},(x,i)=>x+i);
  result.push(built.join(),writes.splice(0));
  let array;
  function Leak(n){array=[];return array}
  let threw=false;
  try{Array.from.call(Leak,[1,2,3],(n,i)=>{if(i===1)Object.freeze(array);return n})}
  catch(e){threw=e instanceof TypeError}
  result.push(threw,array.join());
  const proto=Object.create(Array.prototype);proto[2]=11;
  const sp=Object.setPrototypeOf([1,,,,9],proto);
  const target=sp.map(x=>2*x);
  result.push(target.length,target[2],Object.hasOwn(target,1));
  const mix=Array.from([-0,1.5,3,{x:8}]);result.push(Object.is(mix[0],-0),mix[1],mix[3].x);
  let count=0;const gen={*[Symbol.iterator](){try{yield 1;yield 2}finally{count++}}};
  try{Array.from(gen,()=>{throw 1})}catch{}
  result.push(count);
  return result;
})()"#,
    ]);
    assert_eq!(
        got,
        json!([
            4,
            ["0", "3"],
            4,
            7,
            "4,9",
            [0, 1, 1],
            [["0", 4], ["1", 9]],
            "5,4",
            [["0", 5], ["1", 4], ["length", 2]],
            true,
            "1",
            5,
            22,
            false,
            true,
            1.5,
            8,
            1
        ])
    );
}

#[test]
fn discarded_field_assignments_and_negated_branches_preserve_evaluation_order() {
    let got = json(&[
        "eval",
        "--html",
        "<body>",
        "--script",
        r#"
        const out=[];
        function assignments(base,value){
          base.first=value; base.second=11;
          const original=base;
          base.next=(base={second:9});
          const read=()=>{out.push('read');return base};
          read().last=value;
          base[(base=original,'final')]=value;
          out.push(base.first,base.second,base.next.second,base.next.last,base.next.final)
        }
        assignments({},4);
        const log=[];
        const receiver={set x(v){log.push(v,this===receiver)}};
        function set(obj,key){obj.x=key;obj.x=0;}
        set(receiver,13);out.push(log);
        function branches(x){let n=0;if(!x)n++;if(!!x)n+=2;
          if(!!!x)n+=4;if(x)n+=8;return n;}
        out.push([0,1,'',{},undefined,null,NaN].map(branches));
        let i=0;while(!(i===3))i++;out.push(i);
        let hits=0;const item={get yes(){hits++;return 1}};
        out.push(!item.yes?0:1,hits);out"#,
    ]);
    assert_eq!(
        got,
        json!([
            "read",
            4,
            11,
            9,
            4,
            4,
            [13, true, 0, true],
            [5, 10, 5, 10, 5, 5, 5],
            3,
            1,
            1
        ])
    );
}

#[test]
fn compiled_host_expressions_recreate_scopes_and_runtime_state() {
    use boa_engine::{Context, Script, Source};
    const EXPR: &str = r#"(()=>{
       const privateStore=new WeakMap();
       class Holder {
          constructor(value){privateStore.set(this,value)}
          read(){return privateStore.get(this)}
       }
       let count=0;
       const first=new Holder(42);
       const make=(tag)=>({first,tag,number:++count});
       const a=make('start');
       globalThis.cacheProbe={make,a,Holder};
       return [a.first.read(),a.number,typeof documentMarker,typeof Object.prototype.sessionOnly,
          Object.getPrototypeOf(a)===Object.prototype].join('|');
    })()"#;
    const PATH: Option<&str> = Some("crowser:test-expression");
    Script::register_host_expression(PATH, EXPR);
    let evaluate = |cx: &mut Context| {
        let compiled = Script::parse_host_expression(EXPR, PATH, cx).unwrap();
        compiled
            .evaluate(cx)
            .unwrap()
            .as_string()
            .unwrap()
            .to_std_string_escaped()
    };
    let mut one = Context::default();
    let mut two = Context::default();
    assert_eq!(evaluate(&mut one), "42|1|undefined|undefined|true");
    one.eval(Source::from_bytes(
        "Object.prototype.sessionOnly=1; cacheProbe.Holder.prototype.read=()=>87;",
    ))
    .unwrap();
    let before = two.interner().len();
    assert_eq!(evaluate(&mut two), "42|1|undefined|undefined|true");
    // A reused host program does not intern its identifiers a second time.
    assert_eq!(two.interner().len(), before);
    assert_eq!(
        two.eval(Source::from_bytes("cacheProbe.make('next').number"))
            .unwrap()
            .as_number(),
        Some(2.0)
    );
    assert_eq!(
        one.eval(Source::from_bytes("cacheProbe.a.first.read()"))
            .unwrap()
            .as_number(),
        Some(87.0)
    );
    let mut three = Context::default();
    three
        .eval(Source::from_bytes("let documentMarker=123"))
        .unwrap();
    assert_eq!(evaluate(&mut three), "42|1|number|undefined|true");
    let different = Script::parse_host_expression("(()=>39)()", PATH, &mut two).unwrap();
    assert_eq!(
        different.evaluate(&mut two).unwrap().as_number(),
        Some(39.0)
    );
    drop(one);
    drop(two);
    let mut last = Context::default();
    assert_eq!(evaluate(&mut last), "42|1|undefined|undefined|true");
}

#[test]
fn generated_glyphs_keep_their_own_color_and_table_layout() {
    let render = |s: &str| {
        let html = format!("<!doctype html><style>body{{margin:0;font:16px serif}}</style>{s}");
        let bytes = run(&["screenshot", "--html", &html, "--viewport", "340x140"]);
        image::load_from_memory(&bytes).unwrap().to_rgba8()
    };
    let actual = render(
        "<style>a::before{color:green;content:attr(title)}a::after{color:red;content:'after'}</style><a title='before'>middle</a>",
    );
    let expected =
        render("<span style=color:green>before</span>middle<span style=color:red>after</span>");
    assert_eq!(actual, expected);
    for part in [
        "table-cell",
        "table-row",
        "table-footer-group",
        "table-row-group",
        "table-caption",
    ] {
        assert_eq!(
            render(&format!(
                "<style>div::before{{content:'part';display:{part}}}</style><div>tail</div>"
            )),
            render("<div>part</div><div>tail</div>"),
            "{part}"
        );
    }
    assert_eq!(
        render(
            "<style>div::before{content:counters(stage,'.');counter-reset:stage}</style><div><div></div></div>"
        ),
        render("<div>0<br>0.0</div>")
    );
}

#[test]
fn root_margins_offset_the_document_and_leave_viewport_children_in_place() {
    let got = json(&[
        "eval",
        "--viewport",
        "360x220",
        "--html",
        r#"<!DOCTYPE html>
        <style>html{padding:5px;border:2px solid;margin:11px 23px 3px 17px}
        body{margin:0}aside{position:fixed;left:4px;top:10px;width:40px;height:18px}</style>
        <div>text</div><aside></aside>"#,
        "--script",
        r#"
        const root=document.documentElement;
        const rect=x=>{const r=x.getBoundingClientRect();return [r.x,r.y,r.width]};
        const out=[rect(root),rect(document.body),rect(document.querySelector('aside'))];
        root.style.cssText="margin:12px auto;width:186px";
        out.push(rect(root));root.style.cssText="margin:0 21px 0 7px;width:186px;direction:rtl";
        out.push(rect(root),rect(document.querySelector('aside')));out"#,
    ]);
    assert_eq!(
        got,
        json!([
            [17, 11, 320],
            [24, 18, 306],
            [4, 10, 40],
            [80, 12, 200],
            [139, 0, 200],
            [4, 10, 40]
        ])
    );
}

#[test]
fn canvas_background_extends_over_margins_and_fixed_layers_use_viewport_coordinates() {
    let html = r#"<!doctype html><style>
        html{margin:10px}body{margin:0;background:linear-gradient(orange,orange) repeat 0 0/10px 10px}
        #port{background:blue linear-gradient(red,red) fixed no-repeat 0 0/100% 30px;
              width:100px;height:100px}
        </style><div id=port></div>"#;
    let bytes = run(&["screenshot", "--html", html, "--viewport", "160x140"]);
    let image = image::load_from_memory(&bytes).unwrap().to_rgb8();
    for (x, y, color) in [
        (0, 0, [255, 165, 0]),
        (150, 133, [255, 165, 0]),
        (30, 20, [255, 0, 0]),
        (30, 36, [0, 0, 255]),
    ] {
        assert_eq!(image.get_pixel(x, y).0, color, "{x},{y}");
    }
}

#[test]
fn explicit_line_height_is_preserved_on_lines_with_only_inline_blocks() {
    let got = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>body{margin:0} div{width:120px;line-height:96px} span{display:inline-block;vertical-align:bottom;width:14px;height:15px}</style><div><span></span></div><div><span></span><br><span></span></div>"#,
        "--script",
        r#"Array.from(document.querySelectorAll('div,span'),x=>{const r=x.getBoundingClientRect();return [r.top,r.height]})"#,
    ]);
    assert_eq!(
        got,
        json!([[0, 96], [81, 15], [96, 192], [177, 15], [273, 15]])
    );
}

#[test]
fn cached_receiver_reads_finish_before_nested_getters_and_proxy_calls() {
    let got = json(&[
        "eval",
        "--html",
        "<!doctype html><body>",
        "--script",
        r#"
      const out=[];
      let hits=0;
      const base={get field(){
        ++hits;
        const target=this;
        const nested=Array.from({length:100},(_,i)=>({i,owner:target}));
        return nested.every(v=>v.owner===this)?this.value:-1;
      }};
      const middle=Object.create(base), object=Object.create(middle);
      object.value=12;
      function read(x){return x.field}
      for(let i=0;i<100;i++){if(read(object)!==12)throw Error('stale receiver')}
      const proxied=new Proxy(object,{get(t,k,r){if(k==='value')return 19;return Reflect.get(t,k,r)}});
      out.push(read(proxied),hits);
      Object.defineProperty(middle,'field',{get(){
        delete middle.field;
        return read(this)+1
      },configurable:true});
      out.push(read(object),read(object),hits);
      function call(f,x){return f(x)}
      const func=new Proxy(x=>x+1,{apply(t,self,args){
        args.push(...new Array(8192).fill(2));
        return Reflect.apply(t,self,args);
      }});
      out.push(call(func,14));
      let failed=false;try{call(1,2)}catch(e){failed=e instanceof TypeError}
      function size(x){return x.length}
      out.push(failed,size("abc"),size([1,2,3,4]),size({length:5}),"k".toUpperCase());
      out"#,
    ]);
    assert_eq!(got, json!([19, 101, 13, 12, 103, 15, true, 3, 4, 5, "K"]));
}

#[test]
fn live_text_replacement_recomputes_heights_overflow_and_text_ownership() {
    let output = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>
    body{margin:0}main{position:relative;width:87px}p{margin:0;font:16px/20px monospace;overflow-wrap:anywhere}
    .short p{width:55px}p[data-wide]{font-size:24px}
    </style><main><p>alpha</p><p>beta</p><p>gamma</p></main>"#,
        "--script",
        r#"
    const [a,b,c]=document.querySelectorAll("p"),host=a.parentNode;
    const info=()=>[a.offsetHeight,b.getBoundingClientRect().top,c.offsetTop,host.offsetHeight];
    const out=[info()];
    a.textContent="abcdefghijabcdefghij";out.push(info());
    const old=a.firstChild, other=b.firstChild;
    b.replaceChildren(old);a.append(other);out.push(info(),a.textContent,b.textContent);
    const r=new Range();r.selectNodeContents(old);
    out.push(r.getBoundingClientRect().top>=b.getBoundingClientRect().top);
    old.data="ok";out.push(info());
    b.textContent="";out.push(info());
    b.innerHTML="<span>two words</span>";a.textContent="hello";out.push(info());
    host.className='short';a.textContent="abcdefghij";out.push(a.offsetHeight>=40);
    a.setAttribute("data-wide","");out.push(getComputedStyle(a).fontSize);
    out"#,
    ]);
    assert_eq!(
        output,
        json!([
            [20, 20, 40, 60],
            [60, 60, 80, 100],
            [20, 20, 80, 100],
            "beta",
            "abcdefghijabcdefghij",
            true,
            [20, 20, 40, 60],
            [20, 20, 20, 40],
            [20, 20, 40, 60],
            true,
            "24px"
        ])
    );
}

#[test]
fn simple_returns_and_array_like_reads_preserve_late_bindings() {
    let got = json(&[
        "eval",
        "--html",
        "<body>",
        "--script",
        r#"
      const out=[];
      const source={length:5};
      let hits=0;
      const keys=Array.from(source,(value,i)=>{
        if(i===0){source[1]=3;Object.setPrototypeOf(source,{get 2(){hits++;return 4}})}
        if(i===2)Object.setPrototypeOf(source,new Proxy({}, {get(t,k){return +k+10}}));
        return value??'empty'
      });
      out.push(keys,hits);
      let probes=0;
      const values=Array.from({length:128},(_,i)=>({field:i+5}));
      const read=v=>v.field;
      values.map(read);
      Object.defineProperty(values[19],'field',{get(){probes++;return 7}});
      out.push(values.map(read).reduce((sum,n)=>sum+n,0),probes);
      const take=(a,b=9)=>b;
      out.push([1,2,3].map(take),[1,2,3].map((_,i)=>i),[1,2,3].map(()=>19));
      let called=0;const numeric={valueOf(){called++;return 11}};
      out.push([numeric,1].reduce((a,b)=>a+b),called);
      let finish=0;try{[{}].map(x=>x.unknown.field)}catch(e){finish+=e instanceof TypeError}
      out.push(finish);out"#,
    ]);
    assert_eq!(
        got,
        json!([
            ["empty", 3, 4, 13, 14],
            1,
            8751,
            1,
            [0, 1, 2],
            [0, 1, 2],
            [19, 19, 19],
            12,
            1,
            1
        ])
    );
}

#[test]
fn repeated_box_style_updates_keep_line_breaks_and_offsets_fresh() {
    let got = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>
*{margin:0;padding:0}main{width:100px}p{width:10ch;font:16px/20px monospace;overflow-wrap:anywhere;background:blue}
.narrow{width:5ch;background:red}.tall{min-height:70px}.gone{display:none}
.inline{font-size:22px;background:green}.marker::after{content:'!'}
</style><main><p>abcdeabcde</p><p>ok</p><p>end</p></main>"#,
        "--script",
        r#"const [a,b,c]=document.querySelectorAll("p"),host=a.parentNode;
const geom=()=>[a.offsetHeight,b.offsetTop,c.offsetTop,host.offsetHeight];
const out=[geom()];a.className="narrow";out.push(geom(),getComputedStyle(a).backgroundColor);
b.style.height="36px";out.push(geom());a.className="tall";out.push(geom());
b.style.backgroundColor="orange";out.push(geom(),getComputedStyle(b).backgroundColor);
a.textContent="a";b.style.height="25px";a.className="";out.push(geom());
a.className="gone";out.push(geom());a.className="narrow";out.push(geom());
a.className="inline";out.push(getComputedStyle(a).fontSize);
a.className="marker";out.push(getComputedStyle(a,"::after").content);
a.className="";b.innerHTML="<span>words</span>";b.style.height="";out.push(geom());out"#,
    ]);
    assert_eq!(
        got,
        json!([
            [20, 20, 40, 60],
            [40, 40, 60, 80],
            "rgb(255, 0, 0)",
            [40, 40, 76, 96],
            [70, 70, 106, 126],
            [70, 70, 106, 126],
            "rgb(255, 165, 0)",
            [20, 20, 45, 65],
            [0, 0, 25, 45],
            [20, 20, 45, 65],
            "22px",
            "\"!\"",
            [20, 20, 40, 60]
        ])
    );
}

#[test]
fn iterator_consumers_validate_close_and_release_at_the_right_step() {
    let got = json(&[
        "eval",
        "--html",
        "<body>",
        "--script",
        r#"
      const out=[], traced=[];
      function source(values){
        let i=0;
        return {__proto__:Iterator.prototype,
          get next(){traced.push('get'); return function(){return i>=values.length?{done:true}:{value:values[i++]}}},
          return(){traced.push('close');return {}}
        };
      }
      out.push(source([null,3,undefined,'x']).join({toString(){traced.push('string');return '|'}}));
      out.push(source([NaN,0,NaN]).includes(NaN,1),source([1,2]).includes(1,Infinity));
      try{source([]).includes(0,1.5)}catch(e){out.push(e.name)}
      try{source([]).take(2**53)}catch(e){out.push(e.name)}
      try{source([Symbol()]).join()}catch(e){out.push(e.name)}
      out.push(source([])[Symbol.dispose]()===undefined,traced);
      out.push([1,2,3].values().chunks(2).toArray());
      out.push([1,2,3].values().windows(2,'allow-partial').toArray());
      out.push([1,2,3].values().windows(4294967295,'allow-partial').toArray());
      let x,closed=[];
      const wrap=()=>Iterator.prototype.map.call({next(){return {value:1}},return(){
          try{closed.push(x.next().done)}catch(e){closed.push(e.name)}return {}
      }},v=>v);
      x=wrap();x.return();x=wrap();x.next();x.return();out.push(closed,x.next().done);out"#,
    ]);
    assert_eq!(
        got,
        json!([
            "|3||x",
            true,
            false,
            "TypeError",
            "RangeError",
            "TypeError",
            true,
            [
                "string", "get", "get", "close", "get", "close", "close", "get", "close", "close"
            ],
            [[1, 2], [3]],
            [[1, 2], [2, 3]],
            [[1, 2, 3]],
            [true, "TypeError"],
            true
        ])
    );
}

#[test]
fn repeated_field_writes_observe_late_changes_to_ancestor_descriptors() {
    let got = json(&[
        "eval",
        "--html",
        "<body>",
        "--script",
        r#"
      'use strict';
      const out=[], a={}, b=Object.create(a);
      function store(obj, value) {obj.token=value;return obj;}
      function write(v) {const o=store(Object.create(b),v);return [o.token,Object.hasOwn(o,'token')];}
      for(let n=0;n<64;n++)write(n);
      const x=store(Object.create(b),1);
      out.push(write('ok'),Object.keys(x),Object.getOwnPropertyDescriptor(x,'token'));
      Object.defineProperty(a,'token',{set(v){out.push(['set',v,Object.hasOwn(this,'token')])},configurable:true});
      out.push(write(2),store(x,3).token);
      Object.defineProperty(a,'token',{value:4,writable:false,configurable:true});
      try{write(5)}catch(e){out.push(e.name)}
      delete a.token;out.push(write(6));
      try{store(Object.preventExtensions(Object.create(b)),7)}catch(e){out.push(e.name)}
      Object.setPrototypeOf(b,new Proxy({},{set(t,k,v,r){out.push([k,v]);return true}}));out.push(write(8));
      const y={}; Object.freeze(y);try{store(y,9)}catch(e){out.push(e.name)}
      const z=Object.create(null);out.push(store(z,10).token);out"#,
    ]);
    assert_eq!(
        got,
        json!([["ok",true],["token"],{"value":1,"writable":true,"enumerable":true,"configurable":true},
        ["set",2,false],[null,false],3,"TypeError",[6,true],"TypeError",["token",8],[null,false],"TypeError",10])
    );
}

#[test]
fn eval_can_await_distant_timers_within_the_settle_budget() {
    let value = json(&[
        "eval",
        "--html",
        "<body>",
        "--wait-until",
        "load",
        "--script",
        r#"(async()=>{
          const start=performance.now();
          await new Promise(resolve=>setTimeout(resolve,1000));
          await new Promise(resolve=>setTimeout(resolve,420));
          return [42,performance.now()-start>=1420];
        })()"#,
    ]);
    assert_eq!(value, json!([42, true]));
    let got = json(&[
        "eval",
        "--html",
        "<body><script>window.flag=false;setTimeout(()=>flag=true,1234)</script>",
        "--script",
        "flag",
    ]);
    assert_eq!(got, false);
}

#[test]
fn joint_iteration_handles_padding_symbols_and_closes_remaining_inputs() {
    let got = json(&[
        "eval",
        "--html",
        "<body>",
        "--script",
        r#"
        const out=[];
        out.push(Iterator.zip([[1,2],[3,4,5]]).toArray());
        out.push(Iterator.zip([[1],[],[2,3]],{mode:'longest',padding:[7,8]}).toArray());
        const k=Symbol(), inputs={a:[1,2],__proto__:null,[k]:[9],absent:undefined};
        const rows=Iterator.zipKeyed(inputs,{mode:'longest',padding:{[k]:-1}}).toArray();
        out.push(Object.getPrototypeOf(rows[0])===null, rows[0][k],rows[1][k],Object.keys(rows[0]));
        const calls=[];
        function* source(n){try{for(let i=0;i<n;i++)yield i}finally{calls.push(n)}}
        try{Iterator.zip([source(3),source(1),source(4)],{mode:'strict'}).toArray()}
        catch(e){out.push(e.name,calls)}
        const counted={next(){return {done:false}},return(){calls.push('return');return {done:true}}};
        Iterator.zip([counted]).return();
        out.push(Iterator.zip([]).next().done);out"#,
    ]);
    assert_eq!(
        got,
        json!([
            [[1, 3], [2, 4]],
            [[1, 8, 2], [7, 8, 3]],
            true,
            9,
            -1,
            ["a"],
            "TypeError",
            [1, 4, 3, "return"],
            true
        ])
    );
}

#[test]
fn line_edge_aligned_spans_keep_their_inline_block_offsets() {
    let value = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>body{margin:0}p{line-height:100px;margin:0}i{display:inline-block;height:10px;width:10px}b{font:0/0 sans-serif}b i{vertical-align:50px}</style><p><i></i><b style="vertical-align:top"><i></i></b></p><p><i></i><b style="vertical-align:bottom"><i></i></b></p><p><i></i><b style="vertical-align:top;line-height:20px;font-size:16px"><i></i></b></p>"#,
        "--script",
        r#"Array.from(document.querySelectorAll("p,i"),t=>{let r=t.getBoundingClientRect();return [t.localName,r.top,r.height]})"#,
    ]);
    assert_eq!(
        value,
        json!([
            ["p", 0, 100],
            ["i", 45, 10],
            ["i", 0, 10],
            ["p", 100, 100],
            ["i", 145, 10],
            ["i", 140, 10],
            ["p", 200, 100],
            ["i", 245, 10],
            ["i", 200, 10]
        ])
    );
}

#[test]
fn transformed_ancestor_localizes_descendant_fixed_backgrounds() {
    let html = r#"<!doctype html><style>
      body{margin:0;padding-top:24px}section{width:48px;height:48px}
      div{width:40px;height:40px;background:blue linear-gradient(red,red) fixed no-repeat left top/40px 15px}
      section+section{transform:translateX(8px)}
    </style><section><div></div></section><section><div></div></section>"#;
    let bytes = run(&["screenshot", "--html", html, "--viewport", "160x140"]);
    let image = image::load_from_memory(&bytes).unwrap().to_rgb8();
    assert_eq!(image.get_pixel(24, 29).0, [0, 0, 255]);
    assert_eq!(image.get_pixel(24, 77).0, [255, 0, 0]);
    assert_eq!(image.get_pixel(24, 102).0, [0, 0, 255]);
}

#[test]
fn call_temporaries_live_through_reentrant_arguments_and_unwind() {
    let value = json(&[
        "eval",
        "--html",
        "<!doctype html><body>",
        "--script",
        r#"
        const out=[], saved=[];
        function make(id){
            return {id, get callMe(){
                saved.push('read'+this.id);
                return function(x,y){return [this.id,x.name,y,saved.length]};
            }};
        }
        let a=make(1), b=make(2);
        const arg={name:'value'};
        out.push(a.callMe(arg,(a=b,3)),arg.name);
        out.push(b?.callMe?.({name:'kept'},a.callMe({name:'inner'},5)));
        out.push(make(4).callMe(...[{name:'spread'},8]));
        try{a.callMe({name:'discarded'},(()=>{throw new Error('caught')})())}catch(e){out.push(e.message)}
        function* generator(){
            return make(9).callMe({name:'held'},yield 11);
        }
        const g=generator();out.push(g.next().value,g.next(12).value,saved);
        function recurse(n){return n===0?7:make(n).callMe({name:'more'},recurse(n-1))[2]}
        out.push(recurse(18),arg.name);out[7]=saved.slice(0,6);out"#,
    ]);
    assert_eq!(
        value,
        json!([
            [1, "value", 3, 1],
            "value",
            [2, "kept", [2, "inner", 5, 3], 3],
            [4, "spread", 8, 4],
            "caught",
            11,
            [9, "held", 12, 6],
            ["read1", "read2", "read2", "read4", "read2", "read9"],
            7,
            "value"
        ])
    );
}

#[test]
fn text_trim_measures_the_font_strut_on_lines_with_only_atomic_children() {
    let value = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>body{margin:0} div,button{font:32px/96px serif;margin:0;border:0;padding:0;appearance:none;text-box-trim:trim-both;text-box-edge:ex alphabetic}section{display:inline-block;width:20px;height:35px} .plain{ text-box-trim:none }</style><div><button>label</button></div><div><section></section></div><div class=plain><section></section></div><div><button>label</button><button>another</button></div>"#,
        "--script",
        r#"
     const [a,b,c,d]=document.querySelectorAll("div");
     const rect=e=>e.getBoundingClientRect();
     const rows=[a,b,d];
     [rows.every(e=>rect(e).height>0&&rect(e).height<30),rect(c).height,
      Math.abs(rect(a).height-rect(a.firstChild).height)<1,
      Math.abs(rect(a).top-rect(a.firstChild).top)<1,
      Math.abs(rect(d).height-rect(a).height)<1]"#,
    ]);
    assert_eq!(value, json!([true, 96, true, true, true]));
}

#[test]
fn zero_height_root_can_paint_fixed_size_canvas_tiles() {
    for html in [
        r#"<!doctype html><style>body{margin:0}html{background:linear-gradient(red,red) 0 0/16px 16px}</style>"#,
        r#"<!doctype html><style>body{margin:0;background:linear-gradient(red,red) 0 0/16px 16px}</style>"#,
    ] {
        let image = image::load_from_memory(&run(&[
            "screenshot",
            "--html",
            html,
            "--viewport",
            "120x120",
        ]))
        .unwrap()
        .to_rgb8();
        for (x, y) in [(0, 0), (35, 78), (119, 119)] {
            assert_eq!(image.get_pixel(x, y).0, [255, 0, 0]);
        }
    }
}

#[test]
fn html_encoding_prescan_respects_comments_attributes_and_precedence() {
    use catpaw_fetch::{EncodingSource, decode_document};
    for raw in [
        r#"<!--<meta charset="iso-8859-8">--><META CHARSET = 'ISO-8859-5'>"#,
        r#"<div data-label="> <meta charset=GBK>"><meta content="text/html; charset=ISO-8859-5" http-equiv="Content-Type">"#,
        r#"<meta content="charset=GBK"><meta charset="bogus"><metadata charset=gbk><meta charset=iso-8859-5 charset=gbk>"#,
        r#"<meta http-equiv=content-type content="text/html; charset = 'iso-8859-5'">"#,
    ] {
        let doc = decode_document(raw.as_bytes(), None);
        assert_eq!(doc.encoding, "ISO-8859-5", "{raw}");
        assert_eq!(doc.source, EncodingSource::MetaPrescan);
    }
    assert_eq!(
        decode_document(b"<meta charset=x-user-defined>", None).encoding,
        "windows-1252"
    );
    assert_eq!(
        decode_document(b"<meta charset=utf-16>", None).encoding,
        "UTF-8"
    );
    assert_eq!(
        decode_document(b"<meta charset=gbk>", Some("utf-8")).source,
        EncodingSource::Transport
    );
    assert_eq!(
        decode_document(b"\xef\xbb\xbf<meta charset=gbk>", Some("windows-1252")).source,
        EncodingSource::Bom
    );
    let beyond = format!("{}<meta charset=gbk>", " ".repeat(1024));
    assert_eq!(
        decode_document(beyond.as_bytes(), None).source,
        EncodingSource::Default
    );
}

#[test]
fn root_filter_includes_body_canvas_and_descendants_once() {
    let output = run(&[
        "screenshot",
        "--html",
        r#"<!doctype html><style>
        html{filter:invert(1)}body{margin:0;background:linear-gradient(white,white) fixed}
        div{width:20px;height:20px;background:blue}
        </style><div></div>"#,
        "--viewport",
        "100x80",
    ]);
    let image = image::load_from_memory(&output).unwrap().to_rgb8();
    assert_eq!(image.get_pixel(25, 35).0, [0, 0, 0]);
    assert_eq!(image.get_pixel(10, 10).0, [255, 255, 0]);
}

#[test]
fn typed_comparisons_keep_nan_signed_zero_and_uncoerced_identity() {
    let got = json(&[
        "eval",
        "--html",
        "<body>",
        "--script",
        r#"
        const sym=Symbol('x'),ref={};
        const xs=[null,undefined,NaN,0,-0,1,Infinity,false,"one",0n,sym,ref];
        const out=xs.map(v=>[v===v,Object.is(v,v),xs.includes(v)]);
        const {proxy,revoke}=Proxy.revocable(ref,{});
        revoke();let ticks=0;const obj={valueOf(){ticks++;return 3}};
        [out.every((a,i)=>a[0]===(i!==2)&&a[1]&&a[2]), Object.is(-0,0),0===-0,
         sym===Symbol('x'),ref===proxy,proxy===proxy,proxy==null,
         obj==null,3==obj,3===obj,ticks,document.all==null,document.all===undefined,
         new Set([NaN,NaN,-0,0,ref,ref,proxy]).size,1n==1,Boolean(1n===1)]"#,
    ]);
    assert_eq!(
        got,
        json!([
            true, false, true, false, false, true, false, false, true, false, 1, true, false, 4,
            true, false
        ])
    );
}

#[test]
fn document_all_is_a_live_callable_with_a_host_only_legacy_slot() {
    let got = json(&[
        "eval",
        "--html",
        r#"<!doctype html><html id=root><body><a name=n></a><i id=n></i><div name=miss></div><b id=32></b><p id=043></p>"#,
        "--script",
        r#"(()=>{const a=document.all;if(a===undefined)return null;const list=a('n'),out=[a===document.all,a instanceof HTMLAllCollection,typeof a,a==null,Boolean(a),Object.prototype.toString.call(a),a.length,Array.from(a).length,a[0]===document.documentElement,a.root===a[0],a.miss===undefined,a[32]===undefined,a.namedItem(32).id,a['043'].id,list instanceof HTMLCollection,list.length,list!==a.n,a()===null,typeof new Proxy(a,{})];document.querySelector('a').name='third';out.push(list.length,a.n.localName);const host=document.createElement('div');document.body.append(host);host.attachShadow({mode:'open'}).innerHTML='<span id=n></span>';out.push(list.length,a.n.localName,a.length);document.querySelector('i').remove();out.push(list.length,a.n===undefined);return out})()"#,
    ]);
    assert_eq!(
        got,
        json!([
            true,
            true,
            "undefined",
            true,
            false,
            "[object HTMLAllCollection]",
            8,
            8,
            true,
            true,
            true,
            true,
            "32",
            "043",
            true,
            2,
            true,
            true,
            "function",
            1,
            "i",
            1,
            "i",
            9,
            0,
            true
        ])
    );
}

#[test]
fn positional_argument_transfers_preserve_arguments_rest_defaults_and_resumption() {
    let got = json(&[
        "eval",
        "--html",
        "<body>",
        "--script",
        r#"
        const v={n:2},out=[];
        function sloppy(a,b){const p=arguments[0];a=b;arguments[1]=19;return [p===v,arguments[0],a,b]}
        function strict(a){'use strict';a=4;return [arguments[0]===v,a]}
        function def(a,b=arguments[0],...rest){return [a===v,b===v,rest.length,rest[1],arguments[2]]}
        function* g(a,b){yield a;return [arguments[0]===a,b]}
        const it=g(v,7);
        class A{constructor(x,y){this.list=[x===v,y,arguments[0]===v]}}
        class B extends A{}
        const f=(a,b)=>()=>[a===v,b===undefined];
        out.push(sloppy(v,8),strict(v),def(v,undefined,1,3),it.next().value===v,it.next().value,new B(v,11).list,f(v)());
        (async()=>{async function h(a,b){await 0;return [arguments[0]===v,a.n,b]}out.push(await h(v,'done'));return out})()"#,
    ]);
    assert_eq!(
        got,
        json!([
            [true, 8, 8, 19],
            [true, 4],
            [true, true, 2, 3, 1],
            true,
            [true, 7],
            [true, 11, true],
            [true, true],
            [true, 2, "done"]
        ])
    );
}

#[test]
fn comparison_branches_keep_conversion_order_and_side_effects() {
    let got = json(&[
        "eval",
        "--html",
        "<!doctype html><body>",
        "--script",
        r#"
       const out=[];
       function branch(x,y){
          let b=0;
          if(x==y)b|=1;
          if(x!=y)b|=2;
          if(x===y)b|=4;
          if(x!==y)b|=8;
          return b;
       }
       let calls=0;
       const n={valueOf(){calls++;return 3}};
       out.push(branch(n,3),calls,branch(0,-0),branch(NaN,NaN),branch(n,n),calls,
          branch(null,undefined),branch(3n,3),branch(3n,'3'),branch(document.all,undefined));
       try{branch({[Symbol.toPrimitive](){throw new TypeError("bad")}},2)}catch(e){out.push(e.message)}
       function side(x){let k=0;if(x===(x=2))k=1;return [k,x]}
       out.push(side(1));
       for(let i=0;i!==5;i++){if(i==3)continue;out.push(i)}
       out"#,
    ]);
    assert_eq!(
        got,
        json!([9, 2, 5, 10, 5, 2, 9, 9, 9, 9, "bad", [0, 2], 0, 1, 2, 4])
    );
}

#[test]
fn style_candidates_preserve_class_case_scope_and_sibling_rules() {
    for (doctype, expected) in [("<!doctype html>", 1), ("", 2)] {
        let html = format!(
            r#"{doctype}<style>
            main div{{height:10px}}.selected{{height:16px}}main>div.selected:nth-child(2n+1){{height:24px}}
            main.active>div:not(.selected){{height:30px}}
        </style><main><div class=selected></div><div class=SELECTED></div><div class=Selected2></div></main>"#
        );
        let out = json(&[
            "eval",
            "--html",
            &html,
            "--script",
            r#"
           const host=document.querySelector('main'), kids=Array.from(host.children);
           const count=()=>host.querySelectorAll('.selected').length;
           const result=[count(),kids[0].offsetHeight,kids[2].offsetHeight];
           host.className='active';kids[1].className='selected';
           result.push(count(),...kids.map(n=>n.offsetHeight));
           kids[0].classList.remove('selected');host.append(kids[0]);
           result.push(count(),...Array.from(host.children,n=>n.offsetHeight));
           const root=document.body.attachShadow({mode:'open'});
           root.innerHTML='<style>div.selected{height:37px}</style><div class=selected></div><slot></slot>';
           result.push(root.querySelector('.selected').offsetHeight);result"#,
        ]);
        assert_eq!(
            out,
            json!([expected, 24, 10, 2, 24, 16, 30, 1, 24, 30, 30, 37])
        );
    }
}

#[test]
fn fieldset_elements_follow_descendants_even_with_different_form_owners() {
    let got = json(&[
        "eval",
        "--html",
        r#"<!doctype html><form id=f><fieldset name=g><input name=a><input type=image name=b><select name=a form=other></select><fieldset name=h><object name=o></object><output name=v></output></fieldset></fieldset></form><form id=other></form>"#,
        "--script",
        r#"(()=>{let group=document.querySelector("fieldset"),items=group.elements;if(!items)return null;let radios=items.namedItem('a');const out=[group.type,group.form===document.querySelector('form'),items===group.elements,items instanceof HTMLFormControlsCollection,Array.from(items,x=>x.name),radios instanceof RadioNodeList,radios.length,items.b===group.children[1]];group.querySelector('select').name='x';out.push(radios.length,items.a===group.firstElementChild);group.remove();out.push(group.form===null,items.length);group.firstElementChild.remove();out.push(items.length,radios.length);return out})()"#,
    ]);
    assert_eq!(
        got,
        json!([
            "fieldset",
            true,
            true,
            false,
            ["a", "b", "a", "h", "o", "v"],
            false,
            null,
            true,
            null,
            true,
            true,
            6,
            5,
            null
        ])
    );
}

#[test]
fn handler_slots_keep_order_when_updated_and_reorder_after_being_cleared() {
    let got = json(&[
        "eval",
        "--html",
        "<!doctype html><body><button></button>",
        "--script",
        r#"
      window.logs=[];
      const b=document.querySelector('button');
      b.addEventListener('click',()=>logs.push('a'));
      b.setAttribute('onclick',"logs.push('orig')");
      b.addEventListener('click',()=>logs.push('b'));
      b.setAttribute('onclick',"logs.push('new')");
      b.click();
      b.onclick=null;
      b.addEventListener('click',()=>logs.push('c'));
      b.onclick=()=>logs.push('last');
      b.click();
      const d=document.createElement('button');
      d.addEventListener('click',()=>{d.onclick=()=>logs.push('replaced')});
      d.onclick=()=>logs.push('stale');
      d.click();
      const doc=document.implementation.createHTMLDocument("");
      const el=doc.createElement("input");el.setAttribute("onclick","logs.push('disabled')");
      el.dispatchEvent(new Event("click"));logs.push(el.onclick===null);
      el.onclick=()=>logs.push('assigned');el.dispatchEvent(new Event("click"));logs"#,
    ]);
    assert_eq!(
        got,
        json!([
            "a", "new", "b", "a", "b", "c", "last", "replaced", true, "assigned"
        ])
    );
}

#[test]
fn content_handler_resolves_scopes_without_leaking_the_factory_in_source() {
    let got = json(&[
        "eval",
        "--html",
        r#"<!doctype html><form><input id=field><div></div></form>"#,
        "--script",
        r#"
      window.elements="outer";
      const f=document.querySelector('form'), el=f.firstElementChild;
      el.setAttribute("onclick","return [id, elements===this.form.elements, event.type]");
      const cb=el.onclick;
      const other=f.lastElementChild;
      other.setAttribute("onclick","return elements");
      [cb.call(el,new Event("click")),cb.name,cb.length,cb.toString(),other.onclick()]"#,
    ]);
    assert_eq!(
        got,
        json!([
            ["field", true, "click"],
            "onclick",
            1,
            "function onclick(event) {\nreturn [id, elements===this.form.elements, event.type]\n}",
            "outer"
        ])
    );
}

#[test]
fn single_runtime_slot_keeps_host_type_identity_across_promotion() {
    let mut data = boa_engine::HostDefined::<dyn std::any::Any>::default();
    assert!(data.insert(5_u32).is_none());
    assert_eq!(data.get::<u32>(), Some(&5));
    assert!(data.remove::<i32>().is_none());
    assert!(data.has::<u32>());
    assert_eq!(data.insert(9_u32).as_deref(), Some(&5));
    *data.get_mut::<u32>().unwrap() += 1;
    assert_eq!(data.remove::<u32>().as_deref(), Some(&10));
    data.insert_default::<String>();
    data.get_mut::<String>().unwrap().push('a');
    let (s, n) = data.get_many_mut::<(String, u8), 2>();
    assert!(n.is_none());
    s.unwrap().push('b');
    data.insert(3_u8);
    assert_eq!(data.get::<String>().map(String::as_str), Some("ab"));
    data.clear();
    assert!(!data.has::<u8>());
    data.insert(true);
    data.insert(2.5_f64);
    let (b, n) = data.get_many_mut::<(bool, f64), 2>();
    assert!(b.is_some_and(|v| *v));
    assert_eq!(n.map(|v| *v), Some(2.5));
}

#[test]
fn repeated_queries_return_independent_snapshots_after_reorder_adoption_and_state_changes() {
    let got = json(&[
        "eval",
        "--html",
        "<!doctype html><main><i id=a class=x></i><i id=b class=x></i></main><article></article><input type=checkbox>",
        "--script",
        r#"
      const root=document.querySelector('main'),other=document.querySelector('article');
      const all=(el=root)=>el.querySelectorAll('i.x'),a=all(),b=all();
      const ids=list=>Array.from(list,e=>e.id).join('');
      a.marker=7;
      const out=[a!==b,b.marker===undefined,ids(a),ids(all()),all(other).length,root.querySelector('i.x')===a[0]];
      root.prepend(a[1]);out.push(ids(all()),ids(a));
      other.append(a[0]);out.push(ids(all()),ids(all(other)));
      a[1].className='y';out.push(ids(all()),root.querySelector('i.x')===null,ids(a));
      const shadow=other.attachShadow({mode:'open'});
      shadow.innerHTML='<i id=c class=x></i>';out.push(ids(all(shadow)),ids(all(other)),ids(all(document)));
      const check=document.querySelector('input'),checked=()=>document.querySelectorAll(':checked').length;
      out.push(checked());check.checked=true;out.push(checked());
      try{root.querySelectorAll('[')}catch(e){out.push(e.name)}
      for(let i=0;i<22;i++)root.querySelectorAll('i[data-index="'+i+'"]');
      out.push(ids(all(other)));out"#,
    ]);
    assert_eq!(
        got,
        json!([
            true,
            true,
            "ab",
            "ab",
            0,
            true,
            "ba",
            "ab",
            "b",
            "a",
            "",
            true,
            "ab",
            "c",
            "a",
            "a",
            0,
            1,
            "SyntaxError",
            "a"
        ])
    );
}

#[test]
fn autofocus_uses_connection_order_and_rechecks_eligibility_before_frame_callbacks() {
    let value = json(&[
        "eval",
        "--html",
        r#"<!doctype html>
        <style>.hidden{display:none}</style>
        <input autofocus id=hidden class=hidden><input autofocus id=first>
        <input autofocus id=second disabled><input autofocus id=third>
        <script>
        let firstNode=document.getElementById('first'),secondNode=document.getElementById('second');
        firstNode.remove();document.body.prepend(firstNode);secondNode.disabled=false;
        const late=document.createElement('input');late.autofocus=true;late.id='late';document.body.prepend(late);
        requestAnimationFrame(()=>{self.selected=document.activeElement.id;});
        </script>"#,
        "--script",
        "[self.selected,document.activeElement.id]",
    ]);
    assert_eq!(value, json!(["second", "second"]));
    let value = json(&[
        "eval",
        "--html",
        r#"<!doctype html><body><input id=a><input id=b autofocus><script>document.getElementById('a').focus()</script>"#,
        "--script",
        "document.activeElement.id",
    ]);
    assert_eq!(value, "a");
    let value = json(&[
        "eval",
        "--html",
        "<!doctype html><body>",
        "--script",
        r#"
      (async()=>{const f=document.createElement('input');f.autofocus=true;document.body.append(f);
      await new Promise(requestAnimationFrame);return document.activeElement===f})()"#,
    ]);
    assert_eq!(value, true);
}

#[test]
fn style_storage_follows_connected_elements_through_replacement_and_journal_rollover() {
    use catpaw_dom::{HtmlParseOptions, parse_html};
    use catpaw_style::{StyleEngine, StyleOptions};
    let mut dom = parse_html(
        "<!doctype html><main><p>kept</p><b>remove</b><article></article></main>",
        &HtmlParseOptions::default(),
    )
    .dom;
    let root = dom
        .descendants(dom.document())
        .find(|&n| dom.is_html_element(n, "main"))
        .unwrap();
    let p = dom.first_child(root).unwrap();
    let b = dom.next_sibling(p).unwrap();
    let article = dom.last_child(root).unwrap();
    let mut engine = StyleEngine::new(&StyleOptions::default());
    engine.add_author_stylesheet("main:has(b) p{color:green} b + article{height:47px}");
    engine.restyle(&dom);
    let original = engine.table().len();
    dom.detach(b);
    engine.restyle(&dom);
    assert_eq!(engine.table().len(), original - 1);
    assert!(engine.table().slot(b).is_none());
    assert!(engine.primary_style(p).is_some() && engine.primary_style(article).is_some());
    dom.insert_before(root, b, Some(article));
    engine.restyle(&dom);
    assert_eq!(engine.table().len(), original);
    assert!(engine.primary_style(b).is_some());
    let mut removed = Vec::new();
    for _ in 0..3 {
        for _ in 0..180 {
            let child = dom.create_html_element("div", vec![]);
            dom.append_child(root, child);
            removed.push(child);
        }
        engine.restyle(&dom);
        assert_eq!(engine.table().len(), original + 180);
        for id in removed.drain(..) {
            dom.detach(id);
        }
        for _ in 0..4300 {
            let _ = dom.element_mut(p);
        }
        engine.restyle(&dom);
        assert_eq!(engine.table().len(), original);
        assert!(engine.primary_style(article).is_some());
    }
}

#[test]
fn history_state_empty_url_preserves_both_document_and_fragment() {
    let got = json(&[
        "eval",
        "--html",
        "<!doctype html><body>",
        "--script",
        r#"
        location.hash='kept';
        const before=location.href;
        const base=document.createElement('base');base.href="https://example.com/elsewhere";document.head.append(base);
        const len=history.length;
        history.pushState({marker:1},'','');
        const out=[location.href===before,history.length-len,history.state.marker];
        history.replaceState({marker:2},'','');
        out.push(location.href===before,history.length-len,history.state.marker);
        try{history.replaceState(null,'','relative')}catch(e){out.push(e.name)}out"#,
    ]);
    assert_eq!(got, json!([true, 1, 1, true, 1, 2, "SecurityError"]));
}

#[test]
fn window_length_and_legacy_client_information_can_be_shadowed_independently() {
    let got = json(&[
        "eval",
        "--html",
        "<body>",
        "--script",
        r#"
        const out=[length,clientInformation===navigator];
        const user={}; window.clientInformation=user;
        const old=Object.getOwnPropertyDescriptor(window,'length');
        const frame=document.createElement('iframe');
        document.body.append(frame);
        const result=(0,eval)('var length={};length');
        out.push(length===result,typeof length,old.get.call(window),
          clientInformation===user,navigator!==user);
        const desc=Object.getOwnPropertyDescriptor(window,'length');
        out.push(desc.writable,desc.configurable,desc.enumerable);out"#,
    ]);
    assert_eq!(
        got,
        json!([0, true, true, "object", 1, true, true, true, true, true])
    );
}

#[test]
fn sort_short_lengths_and_conversion_reentry_do_not_visit_unused_indices() {
    let got = json(&[
        "eval",
        "--html",
        "<body>",
        "--script",
        r#"
        let lengths=0,items=0;
        const single={get length(){lengths++;return 1},get 0(){items++},set 0(v){items++}};
        const out=[Array.prototype.sort.call(single)===single,lengths,items];
        try{Array.prototype.sort.call(single,123)}catch(e){out.push(e.name,lengths)}
        const a=[1,2,3],hints=[];
        const size={[Symbol.toPrimitive](hint){hints.push(hint);Object.defineProperty(a,"length",{writable:false});return 0}};
        out.push(Reflect.set(a,"length",size),a.length,hints);out"#,
    ]);
    assert_eq!(
        got,
        json!([true, 1, 0, "TypeError", 1, false, 3, ["number", "number"]])
    );
}

#[test]
fn from_async_awaits_inputs_and_mappers_and_closes_on_callback_failure() {
    let got = json(&[
        "eval",
        "--html",
        "<body>",
        "--script",
        r#"
        (async()=>{
          const log=[],out=[];
          async function* source(){
            try{log.push("first");yield 10;log.push("second");yield 20}finally{log.push("close")}
          }
          const scale={factor:3};
          class Result extends Array{}
          const a=await Result.fromAsync([Promise.resolve(2),4],async function(x,i){
            return this.factor*x+i
          },scale);
          out.push(a instanceof Result,Array.from(a));
          out.push(await Array.fromAsync({0:Promise.resolve(7),length:2},v=>v??-1));
          try{await Array.fromAsync(source(),async v=>{log.push(v);throw new RangeError("stop")})}catch(e){out.push(e.name)}
          out.push(log);
          const invalid=Array.fromAsync(null);
          out.push(invalid instanceof Promise);try{await invalid}catch(e){out.push(e.name)}
          return out;
        })()"#,
    ]);
    assert_eq!(
        got,
        json!([
            true,
            [6, 13],
            [7, -1],
            "RangeError",
            ["first", 10, "close"],
            true,
            "TypeError"
        ])
    );
}

#[test]
fn only_ordinary_sloppy_functions_reflect_an_eligible_active_caller() {
    let got = json(&[
        "eval",
        "--html",
        "<!doctype html><body>",
        "--script",
        r#"
        function inner(){return inner.caller}
        function outer(){return inner()}
        function strictCaller(){'use strict';return inner()}
        function repeat(f){return f.caller}
        const result=[outer()===outer,strictCaller()===null,inner.caller===null];
        inner.caller=outer;result.push(inner.caller===null);
        for(const f of [strictCaller,()=>{},({method(){}}).method,async function(){},function*(){},outer.bind(null)]){
            try{repeat(f);result.push(false)}catch(e){result.push(e instanceof TypeError)}
        }
        Object.defineProperty(inner,'caller',{get(){return 77}});
        result.push(repeat(inner),outer());result"#,
    ]);
    assert_eq!(
        got,
        json!([
            true, true, true, true, true, true, true, true, true, true, 77, 77
        ])
    );
}

#[test]
fn window_top_document_and_location_keep_their_bindings_while_status_and_bars_change() {
    let got = json(&[
        "eval",
        "--html",
        "<!doctype html><body>",
        "--script",
        r#"
        const out=['window','document','location','top'].map(k=>{
          const d=Object.getOwnPropertyDescriptor(window,k);return [d.enumerable,d.configurable,Reflect.deleteProperty(window,k)]
        });
        const before=window.toolbar;
        window.toolbar=7;
        out.push(typeof before,toolbar,Object.keys(window).includes('toolbar'),status);
        window.status={toString(){return "busy"}};out.push(status,document===window.document);out"#,
    ]);
    assert_eq!(
        got,
        json!([
            [true, false, false],
            [true, false, false],
            [true, false, false],
            [true, false, false],
            "object",
            7,
            true,
            "",
            "busy",
            true
        ])
    );
}

#[test]
fn external_compatibility_methods_check_the_receiver_and_have_no_side_effects() {
    let got = json(&[
        "eval",
        "--html",
        "<body>",
        "--script",
        r#"
       const original=window.external,p=External.prototype;
       const out=[original===window.external,original instanceof External,Object.prototype.toString.call(original),
         Object.keys(p),Reflect.ownKeys(original).length];
       for(const fn of [p.AddSearchProvider,p.IsSearchProviderInstalled]){
          out.push(typeof fn.call(original),fn.length);
          try{fn.call({})}catch(e){out.push(e.name)}
       }
       try{new External()}catch(e){out.push(e.name)}
       window.external=123;out.push(external,original instanceof External);out"#,
    ]);
    assert_eq!(
        got,
        json!([
            true,
            true,
            "[object External]",
            ["AddSearchProvider", "IsSearchProviderInstalled"],
            0,
            "undefined",
            0,
            "TypeError",
            "undefined",
            0,
            "TypeError",
            "TypeError",
            123,
            true
        ])
    );
}

#[test]
fn named_call_instructions_order_getters_receivers_arguments_and_exceptions() {
    let got = json(&[
        "eval",
        "--html",
        "<!doctype html><body>",
        "--script",
        r#"
        const log=[];
        function invoke(x,value){return x.run(value)}
        function multiple(x,value){return x.run(value, ...[2,3])}
        let receiver={id:4,get run(){
          log.push('read');
          receiver={id:9,run(){return 20}};
          return function(v){return [this.id,v,arguments.length]}
        }};
        const original=receiver;
        log.push(receiver.run(receiver.id));
        log.push(receiver.run(),invoke(original,12),multiple(original,15));
        const p=new Proxy({id:11},{get(t,k,r){if(k==='run')return function(v){return [this===r,v]};return Reflect.get(t,k,r)}});
        log.push(invoke(p,31));
        try{({get run(){log.push("throws");throw new Error("stop")}}).run(log.push("not reached"))}catch(e){log.push(e.message)}
        try{({run:null}).run(log.push("evaluated"))}catch(e){log.push(e.name)}
        log.push('Ab'.toLowerCase(),Math.abs(-3),[4].slice(0)[0]);
        const weird={length(){return this===weird}};
        log.push(weird.length());
        class Parent{sum(x){return this.offset+x}}
        class Child extends Parent{offset=3;sum(x){return super.sum(x)+2}}
        log.push(new Child().sum(7));log"#,
    ]);
    assert_eq!(
        got,
        json!([
            "read",
            [4, 9, 1],
            "read",
            "read",
            20,
            [4, 12, 1],
            [4, 15, 3],
            [true, 31],
            "throws",
            "stop",
            "evaluated",
            "TypeError",
            "ab",
            3,
            4,
            true,
            12
        ])
    );
}

#[test]
fn shape_rebuild_after_deletion_and_accessor_changes_keeps_key_order_and_attributes() {
    let got = json(&[
        "eval",
        "--html",
        "<body>",
        "--script",
        r#"
      class Example{alpha(){} beta(){} gamma(){}}
      const p=Example.prototype;
      for(const key of ['alpha','beta','gamma'])Object.defineProperty(p,key,{enumerable:true});
      const original=Object.getOwnPropertyDescriptor(p,'constructor');
      delete p.constructor;
      Object.defineProperty(p,'constructor',original);
      let output=[Object.keys(p),Object.getOwnPropertyNames(p)];
      const key=Symbol();
      const inherited={inherited:true};
      for(let i=0;i<20;i++){
        const o={first:1,second:2,third:3,fourth:4,[key]:5};
        Object.defineProperty(o,'second',{writable:false});
        Object.defineProperty(o,'third',{enumerable:false});
        Object.setPrototypeOf(o,inherited);
        Object.defineProperty(o,'first',{get(){return 6}});
        if(!o.inherited||o.first!==6||o.second!==2||Reflect.set(o,'second',7))throw Error("bad reconfiguration");
        delete o.first;
        if(o.third!==3||o.fourth!==4||o[key]!==5||Object.keys(o).join()!=='second,fourth')throw Error("bad deletion");
      }
      output"#,
    ]);
    assert_eq!(
        got,
        json!([
            ["alpha", "beta", "gamma"],
            ["alpha", "beta", "gamma", "constructor"]
        ])
    );
}

#[test]
fn raised_and_lowered_text_expand_both_line_edges_and_reflow_following_blocks() {
    let got = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>body{margin:0;font:20px/20px sans-serif}.up{vertical-align:40px}.down{vertical-align:-30px}</style><div><span class=up>top</span>normal<span class=down>bottom</span></div><section>marker</section>"#,
        "--script",
        r#"const d=document.querySelector("div"),u=d.firstElementChild,v=d.lastElementChild;
const info=()=>[d.offsetHeight,d.nextElementSibling.offsetTop,Math.round(v.getBoundingClientRect().top-u.getBoundingClientRect().top)];
const r=[info()];u.style.verticalAlign="100%";r.push(info());v.style.verticalAlign="0";r.push(info());r"#,
    ]);
    assert_eq!(got, json!([[90, 90, 70], [70, 70, 50], [40, 40, 20]]));
}

#[test]
fn repeated_edits_before_grid_and_structure_changes_recompute_layout_cache_inputs() {
    let got = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>*{margin:0}section{width:150px}p{font:16px/20px monospace;overflow-wrap:anywhere;width:8ch}.narrow p{width:4ch}.grid{display:grid;grid-template-columns:100px 100px}.grid p{width:9ch}</style><section><p>abcdef</p><p>abc</p><p>last</p></section>"#,
        "--script",
        r#"const host=document.querySelector('section'),[a,b,c]=host.children;
const snap=()=>[a.offsetHeight,b.offsetTop,c.offsetTop,host.offsetHeight];
const out=[snap()];a.textContent='abcdefghij';out.push(snap());host.className='narrow';out.push(snap());
a.textContent='x';b.textContent='abcdefghijkl';out.push(snap());
host.className='grid';out.push(snap());b.append(document.createElement('br'),'z');out.push(snap());
host.className='';c.before(a);out.push(snap());out"#,
    ]);
    assert_eq!(
        got,
        json!([
            [20, 20, 40, 60],
            [40, 40, 60, 80],
            [60, 60, 80, 100],
            [20, 20, 80, 100],
            [40, 0, 40, 60],
            [60, 0, 60, 80],
            [20, 0, 80, 100]
        ])
    );
}

fn indexed_db_script(body: &str) -> serde_json::Value {
    let script = r#"(async()=>{
const result=r=>new Promise((resolve,reject)=>{
  r.onsuccess=()=>resolve(r.result);
  r.onerror=()=>reject(r.error);
});
const done=t=>new Promise((resolve,reject)=>{
  t.oncomplete=()=>resolve();t.onabort=()=>reject(t.error);
});
const open=(version,upgrade)=>{
  const r=indexedDB.open("catalog",version);
  r.onupgradeneeded=()=>upgrade(r.result,r.transaction);
  return result(r);
};
$body
})()"#
        .replace("$body", body);
    json(&[
        "eval",
        "--html",
        "<!doctype html><body>",
        "--script",
        &script,
    ])
}

#[test]
fn indexed_db_orders_keys_and_copies_values_at_submission() {
    let got = indexed_db_script(
        r#"
        const circular=[];circular.push(circular);
        const codes=[undefined,NaN,new Date(NaN),circular,[,1]].map(v=>{
          try{indexedDB.cmp(v,0);return "accepted"}catch(e){return e.name}
        });
        const sequence=[-Infinity,-2,0,Infinity,new Date(-1),"a","\ud800","\ue000",new Uint8Array([1]),[],[0],[0,1]];
        const ordered=sequence.slice(1).every((k,i)=>indexedDB.cmp(sequence[i],k)===-1);
        const bytes=new Uint8Array([8,3,9]);
        const bound=IDBKeyRange.bound(bytes.subarray(1,2),[],false,true);
        bytes[1]=4;
        const db=await open(1,(d)=>{
          const s=d.createObjectStore("books",{autoIncrement:true,keyPath:"meta.id"});
          s.createIndex("tags","tags",{multiEntry:true});
        });
        const tx=db.transaction("books","readwrite");
        const s=tx.objectStore("books");
        const item={name:"first",tags:["one","one","two"],day:new Date(135),bytes,blob:new Blob(["rust"])};
        const first=s.add(item);
        item.name="changed";bytes[0]=2;
        s.add({name:"second",tags:["one"]});
        s.add({name:"third",tags:["zero","one"]});
        await done(tx);
        const index=db.transaction("books").objectStore("books").index("tags");
        const got=await result(index.getAllRecords({query:"one",count:2,direction:"prev"}));
        const record=await result(index.get("two"));
        const ids=await result(index.getAllKeys({direction:"nextunique"}));
        db.close();
        return [codes.every(e=>e==="DataError"),ordered,bound.includes(new Uint8Array([3])),bound.includes([]),
         first.result,!item.meta,got[0] instanceof IDBRecord,got.map(r=>[r.key,r.primaryKey,r.value.name]),
         record.meta.id,record.name,record.day.getTime(),record.bytes[0],await record.blob.text(),ids];
    "#,
    );
    assert_eq!(
        got,
        json!([
            true,
            true,
            true,
            false,
            1,
            true,
            true,
            [["one", 3, "third"], ["one", 2, "second"]],
            1,
            "first",
            135,
            8,
            "rust",
            [1, 1, 3]
        ])
    );
}

#[test]
fn indexed_db_rolls_back_schema_and_routes_request_failures() {
    let got = indexed_db_script(
        r#"
        const db=await open(1,d=>{
          const s=d.createObjectStore("books");
          s.createIndex("name","name",{unique:true});
          s.add({name:"A"},1);
        });
        const log=[];
        const tx=db.transaction("books","readwrite");
        const store=tx.objectStore("books");
        const q=store.add({name:"A"},2);
        db.addEventListener("error",e=>log.push(["db",e.eventPhase,e.target===q,e.defaultPrevented]));
        tx.addEventListener("error",e=>log.push(["tx",e.eventPhase,e.target===q]),true);
        q.onerror=e=>{
          log.push(["q",q.error.name,e.composedPath()[2]===db]);
          e.preventDefault();
          store.put({name:"B"},3);
        };
        await done(tx);
        const bad=db.transaction("books","readwrite");
        const target=bad.objectStore("books");
        target.put({name:"C"},4);
        const dup=target.add({name:"A"},5);
        dup.onerror=e=>e.stopPropagation();
        try{await done(bad)}catch(e){log.push(e.name)}
        db.close();
        try{
          await open(2,(d,t)=>{
            const s=t.objectStore("books"), idx=s.index("name");
            s.name="modified";idx.name="changed";
            d.createObjectStore("other");
            t.abort();
            log.push([s.name,idx.name,d.version,Array.from(d.objectStoreNames)]);
          });
        }catch(e){log.push(e.name)}
        const fresh=await open(1);
        log.push(await result(fresh.transaction("books").objectStore("books").getAllKeys()));
        fresh.close();return log;
    "#,
    );
    assert_eq!(
        got,
        json!([
            ["tx", 1, true],
            ["q", "ConstraintError", true],
            ["db", 3, true, true],
            "ConstraintError",
            ["books", "name", 1, ["books"]],
            "AbortError",
            [1, 3]
        ])
    );
}

#[test]
fn indexed_db_serializes_writers_and_resumes_cursors_after_edits() {
    let got = indexed_db_script(
        r#"
        const db=await open(1,d=>d.createObjectStore("books"));
        const one=db.transaction("books","readwrite");
        const two=db.transaction("books","readwrite");
        const a=one.objectStore("books"),b=two.objectStore("books");
        for(let i=1;i<=6;i++)a.put(i*10,i);
        const seen=b.get(2);
        b.put(25,2);
        await Promise.all([done(one),done(two)]);
        const log=[seen.result];
        const tx=db.transaction("books","readwrite");
        const s=tx.objectStore("books");
        const req=s.openCursor(IDBKeyRange.bound(2,5));
        req.onsuccess=()=>{
          const c=req.result;
          if(!c)return;
          log.push(c.key,c.value);
          if(c.key===2){
            s.put(35,3.5);
            c.advance(2);
          }else if(c.key===3.5){
            c.update(37);
            c.continue(5);
          }else{c.delete();c.continue()}
        };
        await done(tx);
        try{s.get(1)}catch(e){log.push(e.name)}
        log.push(await result(db.transaction("books").objectStore("books").getAll()));
        db.close();
        return log;
    "#,
    );
    assert_eq!(
        got,
        json!([
            20,
            2,
            25,
            3.5,
            35,
            5,
            50,
            "TransactionInactiveError",
            [10, 25, 30, 37, 40, 60]
        ])
    );
}

#[test]
fn indexed_db_listener_exceptions_abort_only_automatic_commits() {
    let got = indexed_db_script(
        r#"
        const log=[];
        self.addEventListener("error",e=>e.preventDefault());
        const db=await open(1,d=>d.createObjectStore("books"));
        for(const explicit of [false,true]){
          const tx=db.transaction("books","readwrite");
          const s=tx.objectStore("books");
          const q=s.put(42,1);
          q.addEventListener("success",{handleEvent:null});
          q.addEventListener("success",()=>{log.push("listener")});
          if(explicit)tx.commit();
          try{await done(tx);log.push("committed")}catch(e){log.push(e.name)}
          log.push(await result(db.transaction("books").objectStore("books").count()));
        }
        db.close();return log;
    "#,
    );
    assert_eq!(
        got,
        json!(["listener", "AbortError", 0, "listener", "committed", 1])
    );
}

#[test]
fn indexed_db_connection_requests_remain_in_arrival_order() {
    let got = indexed_db_script(
        r#"
        const events=[];
        const first=await open(1,d=>d.createObjectStore("books"));
        first.onversionchange=e=>events.push(["version",e.oldVersion,e.newVersion]);
        const upgrade=indexedDB.open("catalog",2);
        upgrade.onblocked=e=>{events.push(["blocked",e.oldVersion,e.newVersion]);first.close()};
        upgrade.onupgradeneeded=e=>events.push(["change",e.oldVersion,e.newVersion]);
        const deletion=indexedDB.deleteDatabase("catalog");
        const deleted=result(deletion);
        const next=indexedDB.open("catalog");
        next.onupgradeneeded=e=>events.push(["fresh",e.oldVersion,e.newVersion]);
        const last=result(next);
        const second=await result(upgrade);
        events.push(["open",second.version]);
        second.onversionchange=e=>{events.push(["close",e.newVersion]);second.close()};
        await deleted;
        events.push("deleted");
        const empty=await last;
        events.push([empty.version,empty.objectStoreNames.length]);
        empty.close();
        return events;
    "#,
    );
    assert_eq!(
        got,
        json!([
            ["version", 1, 2],
            ["blocked", 1, 2],
            ["change", 1, 2],
            ["open", 2],
            ["close", null],
            "deleted",
            ["fresh", 0, 1],
            [1, 0]
        ])
    );
}

#[test]
fn indexed_db_activity_is_scoped_to_handler_and_microtasks() {
    let got = indexed_db_script(
        r#"
        const db=await open(1,d=>d.createObjectStore("books"));
        const tx=db.transaction("books");
        const s=tx.objectStore("books");
        let alive=true;
        function keepAlive(){if(alive)s.get(1).onsuccess=keepAlive}
        keepAlive();
        const completed=done(tx);
        const q=await result(s.count());
        await Promise.resolve().then(()=>Promise.resolve());
        const second=s.count();
        const inactive=await new Promise(resolve=>setTimeout(()=>{
          alive=false;
          try{s.get(1);resolve(false)}catch(e){resolve(e.name)}
        },0));
        await completed;db.close();return [q,second.result,inactive];
    "#,
    );
    assert_eq!(got, json!([0, 0, "TransactionInactiveError"]));
}

#[test]
fn cloned_file_lists_keep_their_type_aliases_and_file_contents() {
    let got = indexed_db_script(
        r#"
        const dt=new DataTransfer();
        dt.items.add(new File(["payload"], "sample.txt", {lastModified:25}));
        const copy=structuredClone({list:dt.files,file:dt.files[0]});
        dt.items.clear();
        const db=await open(1,d=>d.createObjectStore("books"));
        const tx=db.transaction("books","readwrite");
        tx.objectStore("books").put(copy,1);
        await done(tx);
        const obj=await result(db.transaction("books").objectStore("books").get(1));
        db.close();
        return [dt.files.length,copy.list instanceof FileList,copy.list[0]===copy.file,
          obj.list instanceof FileList,obj.list!==copy.list,obj.list.item(0)===obj.file,
          obj.file.name,obj.file.lastModified,await obj.file.text()];
    "#,
    );
    assert_eq!(
        got,
        json!([0, true, true, true, true, true, "sample.txt", 25, "payload"])
    );
}

#[test]
fn rebuilt_layout_maps_only_current_boxes_after_many_detached_generations() {
    let got = json(&[
        "eval",
        "--html",
        "<!doctype html><style>body{margin:0}main>div{height:12px}</style><main></main>",
        "--script",
        r#"
        (()=>{
        const main=document.querySelector("main");
        const saved=[];
        for(let i=0;i<20;i++){
          main.innerHTML=("<div><em>text</em></div>").repeat(61);
          saved.push(main.lastElementChild);
          if(main.offsetHeight!==732 || saved[i].getBoundingClientRect().top!==720)return false;
        }
        const old=saved[1];
        if(old.getBoundingClientRect().height!==0)return false;
        main.prepend(old);
        old.firstElementChild.textContent="new";
        const r=old.getBoundingClientRect();
        return [r.top,r.height,old.firstElementChild.getBoundingClientRect().width>0,
          main.lastElementChild.getBoundingClientRect().top,main.offsetHeight];
        })()
    "#,
    ]);
    assert_eq!(got, json!([0, 12, true, 732, 744]));
}

#[test]
fn compound_condition_branches_keep_short_circuits_nan_and_conversion_order() {
    let result = json(&[
        "eval",
        "--html",
        "<!doctype html><body>",
        "--script",
        r#"
        (()=>{
          const marks=[];
          function value(n,v){marks.push(n);return v}
          let selected=0;
          for(let i=0; i<8; ++i){
            if(((i&1)!==0 && (i>5 || i<3)) || (!(i>=0) && value("never",true)))selected|=(1<<i);
          }
          const obj={valueOf(){marks.push("lhs");return 5}};
          const rhs={valueOf(){marks.push("rhs");return 6}};
          if(value("first",true) && obj<=rhs && value("ok",true))marks.push("done");
          if(NaN>=0 || !(NaN<42) && (rhs>obj || value("unexpected",true)))marks.push("ordered");
          if(NaN<4 || NaN>0 || NaN<=12 || NaN>=-1)marks.push("wrong");
          if((null==document.all || value("bad",true)) && !(document.all===null))marks.push("legacy");
          if((undefined!=null || null===undefined) && value("bad",false))marks.push("bad");
          if((null!==undefined && true) && (document.all!=null || null!==document.all))marks.push("strict");
          try{
            if((value("test",0) || ({valueOf(){throw Error("stop")}})<1) && value("bad",true))marks.push("bad");
          }catch(e){marks.push(e.message)}
          let n=0;
          while((n<1 || n<5) && n!==4){++n}
          do{--n}while(n!==null && n>0 && n<4);
          const ref={};
          const f=x=>(x!==null && x>0 || x===-1)?"yes":"no";
          return [selected,marks,n,f(1),f(0),f(-1),f(null),(false||ref&&ref)===ref, (null??"go")];
        })()
    "#,
    ]);
    assert_eq!(
        result,
        json!([
            130,
            [
                "first", "lhs", "rhs", "ok", "done", "rhs", "lhs", "ordered", "legacy", "strict",
                "test", "stop"
            ],
            0,
            "yes",
            "no",
            "yes",
            "no",
            true,
            "go"
        ])
    );
}

#[test]
fn local_updates_convert_once_and_preserve_bindings_when_conversion_throws() {
    let result = json(&[
        "eval",
        "--html",
        "<!doctype html><body>",
        "--script",
        r#"
        (()=>{
          function lexical(){
            let a="41", b="41", n=2n, x=-0, big=2147483647;
            const v=[a++,a,b--,b,String(n++),String(n),Object.is(x++,-0),x,big++,big];
            let bad={valueOf(){throw Error("no")}},original=bad;
            try{bad++}catch(e){v.push(e.message,bad===original)}
            try{--bad}catch(e){v.push(e.message,bad===original)}
            return v;
          }
          function vars(){
            var v="8", total=0;
            for(var i=0; i<5; i++)total+=i;
            return [v++,++v,v,--v,v--,v,total];
          }
          return [lexical(),vars()];
        })()
    "#,
    ]);
    assert_eq!(
        result,
        json!([
            [
                41,
                42,
                41,
                40,
                "2",
                "3",
                true,
                1,
                2147483647,
                2147483648u32,
                "no",
                true,
                "no",
                true
            ],
            [8, 10, 10, 9, 9, 8, 10]
        ])
    );
}

#[test]
fn direct_data_reads_follow_transitions_index_holes_and_inherited_string_keys() {
    let result = json(&[
        "eval",
        "--html",
        "<!doctype html><body>",
        "--script",
        r#"
        (()=>{
          function lookup(x,i){return x[i]}
          function named(x){return x.name}
          const log=[], a=[1,2,3];
          const proto=Object.create(Array.prototype);
          proto[1]=45;
          Object.setPrototypeOf(a,proto);
          log.push(lookup(a,1));delete a[1];log.push(lookup(a,1));
          Object.defineProperty(a,1,{get(){return 33},configurable:true});
          log.push(lookup(a,1));
          a[-1]="negative";log.push(lookup(a,-1),lookup(a,-0));
          String.prototype[7]="inherited";
          try{log.push(lookup("short",7));}finally{delete String.prototype[7]}
          const b={name:1};
          for(let i=0;i<5;i++)log.push(named(b));
          b.name=7;log.push(named(b));
          Object.defineProperty(b,"name",{get(){return 9},configurable:true});
          log.push(named(b));delete b.name;
          Object.setPrototypeOf(b,{name:4});log.push(named(b));
          log.push(named(new Proxy({name:1},{get(){return "trap"}})));
          return log;
        })()
    "#,
    ]);
    assert_eq!(
        result,
        json!([
            2,
            45,
            33,
            "negative",
            1,
            "inherited",
            1,
            1,
            1,
            1,
            1,
            7,
            9,
            4,
            "trap"
        ])
    );
}

#[test]
fn pushing_local_and_captured_arguments_preserves_dynamic_environments_and_receivers() {
    let result = json(&[
        "eval",
        "--html",
        "<!doctype html><body>",
        "--script",
        r#"
        (()=>{
          const log=[];
          function use(k){
            const pair=(a,b)=>[a,b,k];
            function triple(a,b,c){return [a,b,c]}
            function chain(x,y){return [pair(x,y),triple(x,y),pair(y,x),pair?.(x,y)]}
            log.push(chain("a","b"));
            function defaults(a,b,c=b,d=a+1,...rest){return [a,b,c,d,rest]}
            log.push(defaults(3,4,undefined,undefined,8,9));
            function init(a,b,c,d){this.v=[a,b,c,d]}
            log.push(new init("x","y",1,2).v);
            function cap(){return pair(9,10)}
            k++;
            log.push(cap());
            function calls(fn,a,b){return fn(a,b)}
            log.push(calls((a,b)=>a+b,3,4));
          }
          use(5);
          function nested(){
            const local=5;
            function take(a,b){return a+b}
            function inner(){return take(local, local)}
            return inner();
          }
          log.push(nested());
          function throughEval(){var hidden=1;function get(){return hidden}eval("hidden=3");return get()}
          log.push(throughEval());
          function missing(a,b){return [a,b]}
          log.push(missing(1));
          function withReceiver(){with({t:7,f(){return this.t}}){return f()}}
          log.push(withReceiver());
          function late(){return value}
          try{late()}catch(e){log.push(e.name)}
          let value=5;
          return log;
        })()
    "#,
    ]);
    assert_eq!(
        result,
        json!([
            [
                ["a", "b", 5],
                ["a", "b", null],
                ["b", "a", 5],
                ["a", "b", 5]
            ],
            [3, 4, 4, 4, [8, 9]],
            ["x", "y", 1, 2],
            [9, 10, 6],
            7,
            10,
            3,
            [1, null],
            7,
            "ReferenceError"
        ])
    );
}

#[test]
fn branch_operands_are_snapshotted_before_later_mutation() {
    let result = json(&[
        "eval",
        "--html",
        "<!doctype html><body>",
        "--script",
        r#"
        (()=>{
        function tricky(z){
          let a=z;
          const first=a===(a=3);
          a=z;
          const second=(a<(a=4))&&!!a;
          a=z;
          let res=0;
          if(a<(a=5))res+=1;
          if(a!==(a=6)|| (res+=8))res+=2;
          a=z;
          const obj=a+(a=7);
          return [first,second,res,obj];
        }
        return tricky(2);
        })()
    "#,
    ]);
    assert_eq!(result, json!([false, true, 3, 9]));
}

#[test]
fn fused_literal_branches_maintain_abstract_and_strict_comparisons() {
    let result = json(&[
        "eval",
        "--html",
        "<!doctype html><body>",
        "--script",
        r#"
        (()=>{
         const seen=[];
         for (const x of [0,1,-1,NaN,Infinity,"0","1",null,undefined,0n,1n,{},document.all]) {
           let n=0;
           if(x===0)n+=1;
           if(x!==1)n+=2;
           if(x==0)n+=4;
           if(!(x!=1))n+=8;
           if(x<1)n+=16;
           if(x<=0)n+=32;
           if(x>0)n+=64;
           if(x>=1)n+=128;
           seen.push(n);
         }
         let first={p:4},other={p:5},c=first;
         const key={toString(){c=other;return 'p'}};
         seen.push(c[key],c.p);
         return seen;
        })()
    "#,
    ]);
    assert_eq!(
        result,
        json!([55, 200, 50, 2, 194, 54, 202, 50, 2, 54, 202, 2, 2, 4, 5])
    );
}

#[test]
fn nested_bubbling_events_do_not_reuse_live_paths_or_ignore_new_capture_listeners() {
    let result = json(&[
        "eval",
        "--html",
        "<main><button>a</button><i>b</i></main>",
        "--script",
        r#"
        (()=>{
          const outer=document.querySelector('main'), a=outer.firstChild,b=outer.lastChild;
          const log=[];
          const parent=e=>log.push([e.eventPhase,e.target.localName,e.composedPath()[0]===e.target]);
          const event=new CustomEvent('ping',{bubbles:true});
          outer.addEventListener('ping',parent);
          a.addEventListener('ping',e=>{
            outer.addEventListener('ping',parent,true);
            log.push(e.composedPath()[0]===a);
            b.dispatchEvent(new Event('ping',{bubbles:true}));
            log.push(e.target===a,e.composedPath()[1]===outer);
          },{once:true});
          a.dispatchEvent(event);
          log.push(event.composedPath().length);
          a.dispatchEvent(event);
          return log;
        })()
    "#,
    ]);
    assert_eq!(
        result,
        json!([
            true,
            [1, "i", true],
            [3, "i", true],
            true,
            true,
            [3, "button", true],
            0,
            [1, "button", true],
            [3, "button", true]
        ])
    );
}

#[test]
fn direct_text_reflow_preserves_geometry_and_invalidates_wrapping_and_overflow() {
    let result = json(&[
        "eval",
        "--html",
        r#"<!doctype html><meta charset=utf-8><style>
*{margin:0;padding:0}
main{width:120px;position:relative;font:16px/20px monospace}
main>div{white-space:pre}
</style><main></main>"#,
        "--script",
        r#"
        (()=>{
        const root=document.querySelector("main"),log=[];
        root.innerHTML="<div>item</div>".repeat(32);
        const rows=Array.from(root.children);
        function measure(){
         const r=rows[31].getBoundingClientRect();
         const range=document.createRange();
         range.selectNodeContents(rows[0]);
         return [root.offsetHeight,r.top,rows[16].offsetHeight,
            rows[0].scrollWidth>rows[0].clientWidth,
            range.getBoundingClientRect().width>0];
        }
        log.push(measure());
        for(let i=0;i<4;i++){
          rows[0].textContent="first"+i;
          rows[12].firstChild.data="edit"+i;
          rows[16].textContent="other"+i;
          log.push(measure());
        }
        rows[0].textContent="text";
        rows[16].textContent="line1\nline2\nline3";
        log.push(measure());
        rows[0].firstChild.data="long".repeat(32);
        rows[16].textContent="one";
        log.push(measure());
        rows[0].textContent="short";
        log.push(measure());
        root.style.width="80px";
        rows[16].style.whiteSpace="normal";
        rows[16].textContent="text ".repeat(30);
        const rewrapped=measure();
        log.push([rewrapped[0]>640,rewrapped[1]>620,rewrapped[2]>20]);
        rows[16].firstChild.data="one";
        log.push(measure());
        return log;
        })()
    "#,
    ]);
    let unchanged = json!([640, 620, 20, false, true]);
    assert_eq!(
        result,
        json!([
            unchanged,
            unchanged,
            unchanged,
            unchanged,
            unchanged,
            [680, 660, 60, false, true],
            [640, 620, 20, true, true],
            unchanged,
            [true, true, true],
            unchanged
        ])
    );
}

#[test]
fn data_and_class_writes_still_notify_custom_elements_and_attribute_observers() {
    let result = json(&[
        "eval",
        "--html",
        "<body>",
        "--script",
        r#"
        (async()=>{
          const reactions=[];
          class Example extends HTMLElement{
            static get observedAttributes(){return ['class','data-label']}
            attributeChangedCallback(n,old,v){reactions.push([n,old,v])}
          }
          customElements.define('x-entry',Example);
          const el=document.createElement('x-entry'), host=document.createElement('div');
          const records=[];
          new MutationObserver(rows=>records.push(...rows.map(x=>[x.attributeName,x.oldValue])))
            .observe(host,{attributes:true,attributeOldValue:true,subtree:true});
          host.appendChild(el);document.body.appendChild(host);
          el.className="a";el.setAttribute("data-label","first");
          host.className="outer";
          el.removeAttribute("data-label");el.className="b";
          host.setAttribute("data-order","2");host.removeAttribute("data-order");
          await Promise.resolve();
          return [reactions,records,document.querySelectorAll(".b").length];
        })()
    "#,
    ]);
    assert_eq!(
        result,
        json!([
            [
                ["class", null, "a"],
                ["data-label", null, "first"],
                ["data-label", "first", null],
                ["class", "a", "b"]
            ],
            [
                ["class", null],
                ["data-label", null],
                ["class", null],
                ["data-label", "first"],
                ["class", "a"],
                ["data-order", null],
                ["data-order", "2"]
            ],
            1
        ])
    );
}

#[test]
fn indexed_db_readers_progress_together_and_disjoint_reads_pass_an_active_writer() {
    let got = indexed_db_script(
        r#"
        const db=await open(1,d=>{
          d.createObjectStore("books").put("A",1);
          d.createObjectStore("notes").put("ok",1);
        });
        const log=[];
        const readers=[db.transaction("books"),db.transaction("books")];
        let ready=[false,false];
        const jobs=readers.map((tx,i)=>{
          function tick(){
            tx.objectStore("books").get(1).onsuccess=()=>{
              ready[i]=true;
              if(!ready[1-i])tick();
            }
          }
          tick();return done(tx);
        });
        await Promise.all(jobs);
        log.push(ready);
        const writer=db.transaction("books","readwrite"), w=writer.objectStore("books");
        w.put("B",1);
        let release=false;
        function keep(){w.count().onsuccess=()=>{if(!release)keep()}}
        keep();
        const blocked=db.transaction("books","readwrite");
        const pending=done(blocked).catch(()=>log.push("canceled"));
        blocked.abort();
        const read=db.transaction("books"), later=result(read.objectStore("books").get(1));
        const unrelated=db.transaction("notes");
        const txn=done(writer);
        const note=await result(unrelated.objectStore("notes").get(1));
        release=true;
        await Promise.all([txn,pending]);
        log.push(note,await later);
        db.close();return log;
    "#,
    );
    assert_eq!(got, json!([[true, true], "canceled", "ok", "B"]));
}

#[test]
fn indexed_db_requests_use_their_own_schema_revision_and_invalidate_index_reads() {
    let got = indexed_db_script(
        r#"
        const log=[];
        const db=await open(1,(d,t)=>{
          const s=d.createObjectStore("books");
          s.put({v:"A"},1);
          s.createIndex("first","v",{unique:true});
          const dup=s.put({v:"A"},2);
          dup.onerror=e=>{log.push(e.target.error.name);e.preventDefault()};
          s.deleteIndex("first");
          s.put({v:"A"},3);
          s.createIndex("second","v");
        });
        const t=db.transaction("books","readwrite"), s=t.objectStore("books");
        const ix=s.index("second");
        const before=ix.getAllKeys("A");
        s.put({v:"B"},1);
        const updated=ix.getAllKeys("A");
        s.delete(3);
        const after=ix.count("A");
        await done(t);
        log.push(before.result,updated.result,after.result);
        db.close();
        try{
          await open(2,(d,t)=>{
            const b=d.createObjectStore("temp");
            const ix=b.createIndex("k","x");
            b.name="changed";ix.name="kx";
            t.abort();log.push(b.name,ix.name);
          })
        }catch(e){log.push(e.name)}
        return log;
    "#,
    );
    assert_eq!(
        got,
        json!([
            "ConstraintError",
            [1, 3],
            [3],
            0,
            "changed",
            "kx",
            "AbortError"
        ])
    );
}

#[test]
fn serialized_message_queues_bypass_inherited_array_indices() {
    let result = json(&[
        "eval",
        "--html",
        "<!doctype html><body>",
        "--script",
        r#"
        (async()=>{
        const f=document.createElement("iframe");f.srcdoc="<script>onmessage=e=>parent.postMessage(e.data,'*')<\/script>";await new Promise(resolve=>{f.onload=resolve;document.body.appendChild(f)});let attempts=0,hints=[];
        Object.defineProperty(Object.prototype,'10',{configurable:true,set(v){attempts++;if(attempts<3)hints.push(String(v).slice(0,25))}});
        const list=Array.from({length:18},(_,i)=>({value:i}));
        let out;
        try{
         out=await new Promise(resolve=>{
           addEventListener('message',e=>resolve([e.data.length,e.data[10]?.value]),{once:true});
           f.contentWindow.postMessage(list,'*');
           setTimeout(()=>resolve(false),600);
         });
        }catch(e){out=e.message}
        delete Object.prototype['10'];return [attempts,out,hints];
        })()
    "#,
    ]);
    assert_eq!(result, json!([0, [18, 10], []]));
}

#[test]
fn idb_request_listeners_run_jobs_between_callbacks_without_closing_the_originating_transaction() {
    let result = indexed_db_script(
        r#"
        const db=await open(1,d=>d.createObjectStore("books"));
        const tx=db.transaction("books");
        const store=tx.objectStore("books"), events=[];
        const req=store.count();
        let other;
        req.addEventListener("success",()=>{
          events.push("first");
          other=db.transaction("books").objectStore("books");
          Promise.resolve().then(()=>{other.count();events.push("then")});
        });
        req.addEventListener("success",()=>{
          store.count();
          events.push("second");
          try{other.count()}catch(e){events.push(e.name)}
        });
        await done(tx);
        db.close();
        return events;
    "#,
    );
    assert_eq!(
        result,
        json!(["first", "then", "second", "TransactionInactiveError"])
    );
}

#[test]
fn detached_database_methods_are_bound_to_valid_local_receivers() {
    let got = indexed_db_script(
        r#"
        const child=document.createElement("iframe");
        await new Promise(resolve=>{child.onload=resolve;document.body.appendChild(child)});
        const holder=child.contentWindow;
        const get=holder.IDBObjectStore.prototype.get;
        const byIndex=holder.IDBIndex.prototype.getAllKeys;
        const proto=holder.IDBIndex.prototype;
        child.remove();
        const db=await open(1,d=>{
          const store=d.createObjectStore("books");
          store.createIndex("names","name");store.add({name:"beta"},7);
        });
        const store=db.transaction("books").objectStore("books");
        const first=result(get.call(store,7));
        const second=result(byIndex.call(store.index("names"),IDBKeyRange.only("beta")));
        let caught=false;try{void proto.get}catch(e){caught=true}
        const out=[(await first).name,await second,caught];
        db.close();
        return out;
    "#,
    );
    assert_eq!(got, json!(["beta", [7], true]));
}

#[test]
fn indexed_db_packet_reuse_survives_reordering_overwrites_and_overlapping_snapshots() {
    let got = indexed_db_script(
        r#"
        const db=await open(1,d=>{
          const a=d.createObjectStore("a");
          const b=d.createObjectStore("b");
          a.put("first","alpha");
          b.put({items:[1,2],blob:new Blob(["preserved"])},new Date(1));
          b.put(undefined,5);
        });
        const before=db.transaction("b");
        const store=before.objectStore("b"),old=store.get(new Date(1));
        let keep=true;
        function alive(){if(keep)store.count().onsuccess=alive}
        alive();
        const writer=db.transaction("a","readwrite"),a=writer.objectStore("a");
        a.delete("alpha");a.put("one",1);a.put("two",2);a.put("three",3);
        const log=[];
        await done(writer);
        const first=old.result;
        first.items[0]=123;
        keep=false;
        await done(before);
        const after=db.transaction("b");
        const q=after.objectStore("b").getAllRecords();
        await done(after);
        const rows=q.result;
        log.push(rows.length,rows[0].value===undefined,rows[1].primaryKey.getTime(),
          rows[1].value.items,await rows[1].value.blob.text());
        db.close();
        const upgraded=await open(2,(d,t)=>{
          d.deleteObjectStore("a");
          const b=t.objectStore("b");b.name="renamed";
          b.put("fresh",1);
        });
        const keys=await result(upgraded.transaction("renamed").objectStore("renamed").getAllKeys());
        log.push(keys[0],keys[1],keys[2].getTime());
        upgraded.close();return log;
    "#,
    );
    assert_eq!(got, json!([2, true, 1, [1, 2], "preserved", 1, 5, 1]));
}

#[test]
fn css_corners_share_their_contour_with_borders_shadows_and_clips() {
    let fixture = r#"<!doctype html><style>
  body{margin:0;background:white}
  div{position:absolute;top:16px;width:60px;height:60px;border-radius:20px;background:green}
  #a{left:16px;corner-shape:bevel;box-shadow:0 0 0 8px blue}
  #b{left:96px;corner-shape:scoop}
  #c{left:176px;corner-shape:notch}
  #d{left:256px;corner-shape:square squircle bevel superellipse(0)}
  #e{left:336px;corner-shape:bevel;border:6px solid purple;box-sizing:border-box}
  #f{left:416px;corner-shape:notch;clip-path:margin-box}
</style><div id=a></div><div id=b></div><div id=c></div><div id=d></div><div id=e></div><div id=f></div>"#;
    let bytes = run(&["screenshot", "--html", fixture, "--viewport", "490x93"]);
    let image = image::load_from_memory(&bytes).unwrap().to_rgb8();
    let pixel = |x, y| image.get_pixel(x, y).0;
    let white = [255, 255, 255];
    let green = [0, 128, 0];
    assert_eq!(pixel(10, 10), white);
    assert_eq!(pixel(42, 10), [0, 0, 255]);
    let [red, g, blue] = pixel(20, 20);
    assert!(red < 100 && red == g && blue == 255);
    assert_eq!(pixel(30, 30), green);
    assert_eq!(pixel(105, 25), white);
    assert_eq!(pixel(112, 32), green);
    assert_eq!(pixel(192, 32), white);
    assert_eq!(pixel(201, 41), green);
    assert_eq!(pixel(257, 17), green);
    assert_eq!(pixel(311, 20), green);
    assert_eq!(pixel(312, 72), white);
    assert_eq!(pixel(338, 18), white);
    assert_eq!(pixel(347, 27), [128, 0, 128]);
    assert_eq!(pixel(362, 36), green);
    assert_eq!(pixel(429, 29), white);
}

#[test]
fn geometry_copies_preserve_private_coordinates_aliases_and_list_identity() {
    let result = json(&[
        "eval",
        "--html",
        r#"<!doctype html><div id=item>text</div>"#,
        "--script",
        r#"
        (()=>{
        const seen=[];
        const values={get width(){seen.push("width");return -4},get x(){seen.push("x");return 9},
         get y(){seen.push("y");return 6},get height(){seen.push("height");return -2}};
        const r=DOMRectReadOnly.fromRect(values);
        const box=DOMRect.fromRect(r);
        const p=new DOMPoint(-0,3,Infinity,NaN);
        const q=DOMQuad.fromRect(box);
        const m=new DOMMatrix([1,2,3,4,5,6]);
        const quads=q.getBounds();
        for(const [item,key] of [[r,"x"],[p,"z"],[q,"p1"],[m,"a"]]){
          Object.defineProperty(item,key,{get(){throw Error("getter")}});
        }
        const copy=structuredClone([r,p,q,m]);
        const list=document.getElementById("item").getClientRects();
        list.item(0).x=123;
        return [seen,copy[0].left,copy[0].top,Object.is(copy[1].x,-0),copy[1].z===Infinity,
         Number.isNaN(copy[1].w),copy[2].p1.x,copy[3].a,quads.x,quads.width,list[0]===list.item(0),list[0].x,
         WebKitCSSMatrix===DOMMatrix,new DOMMatrix("none/**/").isIdentity,new DOMMatrix("rotate(124deg)").m33,
         Number.isNaN(new DOMRect(0,0,NaN,3).right)];
        })()
    "#,
    ]);
    assert_eq!(
        result,
        json!([
            ["height", "width", "x", "y"],
            5,
            4,
            true,
            true,
            true,
            9,
            1,
            5,
            4,
            true,
            123,
            true,
            true,
            1,
            true
        ])
    );
}

#[test]
fn matrix_construction_and_canvas_validation_follow_numeric_aliases() {
    let result = json(&[
        "eval",
        "--html",
        "<canvas></canvas>",
        "--script",
        r#"
        (()=>{
          const matrix=new DOMMatrix("scale(2) translateX(calc(2 * 2.5px)) translateY(5px)");
          const log=[matrix.a,matrix.e,matrix.f,new DOMMatrix(matrix).is2D];
          const ctx=document.querySelector("canvas").getContext("2d");
          const path=new Path2D();
          const invalid=action=>{try{action();return "ok"}catch(e){return e.name}};
          log.push(invalid(()=>ctx.setTransform({f:NaN,m42:NaN})));
          log.push(invalid(()=>path.addPath(new Path2D(),{f:NaN,m42:NaN})));
          log.push(invalid(()=>ctx.setTransform({f:NaN,m42:5})));
          log.push(invalid(()=>new DOMQuad(1)),invalid(()=>DOMRect.fromRect(10)));
          return log;
        })()
    "#,
    ]);
    assert_eq!(
        result,
        json!([
            2,
            10,
            10,
            true,
            "ok",
            "ok",
            "TypeError",
            "TypeError",
            "TypeError"
        ])
    );
}

#[test]
fn absolute_stretch_resolves_both_axes_before_transferring_an_aspect_ratio() {
    let html = r#"<!doctype html><style>
body{margin:0}
section{display:inline-block;position:relative;width:60px;height:60px;margin:10px;border:solid 2px}
.ar{aspect-ratio:1;min-width:20px;min-height:20px}
section>*{position:absolute;inset:5px 10px}
.text:before{display:block;content:'';width:100%;height:100%;aspect-ratio:1;min-width:20px;min-height:20px}
</style><body>"#;
    let get = |script: &str| json(&["eval", "--html", html, "--script", script]);
    let cases = get(r#"
        (()=>{
         const all=[];
         for(const root of ["horizontal-tb","vertical-rl"]){
           for(const mode of ["horizontal-tb","vertical-rl"]){
             for(const kind of ["ar","text","canvas"]){
               const row=[];
               for(const [justify,align] of [["start","start"],["stretch","start"],["start","stretch"],["stretch","stretch"]]){
                 const s=document.createElement('section'),n=document.createElement(kind==="canvas"?"canvas":"div");
                 s.style.writingMode=root;n.style.writingMode=mode;n.style.justifySelf=justify;n.style.alignSelf=align;
                 n.className=kind;
                 if(kind==="canvas"){n.width=10;n.height=10}
                 s.append(n);document.body.append(s);row.push(n);
               }
               all.push(row);
             }
           }
         }
         return all.map(r=>r.map(n=>n.offsetWidth+"x"+n.offsetHeight).join(" "));
        })()
    "#);
    assert_eq!(
        cases,
        json!([
            "20x20 40x40 50x50 40x50",
            "20x20 40x40 50x50 40x50",
            "10x10 40x40 50x50 40x50",
            "20x20 40x40 50x50 40x50",
            "20x20 40x40 50x50 40x50",
            "10x10 40x40 50x50 40x50",
            "20x20 50x50 40x40 40x50",
            "20x20 50x50 40x40 40x50",
            "10x10 50x50 40x40 40x50",
            "20x20 50x50 40x40 40x50",
            "20x20 50x50 40x40 40x50",
            "10x10 50x50 40x40 40x50"
        ])
    );
    let sizes = get(r#"
        (()=>{
         const out=[];
         for(const kind of ["div","canvas"])for(const dims of ["","width:24px","height:16px"])for(const align of ["auto","stretch","start","stretch start","start stretch"]){
          const c=document.createElement('section'),i=document.createElement(kind);
          if(kind==="canvas"){i.width=12;i.height=12}
          i.style.cssText="aspect-ratio:1;"+dims+";place-self:"+align;
          c.append(i); document.body.append(c);
          out.push(i.offsetWidth+"x"+i.offsetHeight);
         }
         return out;
        })()
    "#);
    assert_eq!(
        sizes,
        json!([
            "40x40", "40x50", "0x0", "50x50", "40x40", "24x24", "24x50", "24x24", "24x50", "24x24",
            "16x16", "40x16", "16x16", "16x16", "40x16", "12x12", "40x50", "12x12", "50x50",
            "40x40", "24x24", "24x50", "24x24", "24x50", "24x24", "16x16", "40x16", "16x16",
            "16x16", "40x16"
        ])
    );
}

#[test]
fn a_stretched_absolute_box_preserves_the_height_constraint_across_inline_content() {
    let got = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>
body{margin:0}
section{display:inline-block;position:relative;width:60px;height:60px;margin:10px;border:solid 2px}
.ar{aspect-ratio:1;min-width:20px;min-height:20px}
section>*{position:absolute;inset:5px 10px}
.text:before{display:block;content:'';width:100%;height:100%;aspect-ratio:1;min-width:20px;min-height:20px}
</style><body><section style="display:inline-block"><div class=text style="justify-self:start;align-self:stretch"></div></section><section style="display:inline-block"> <div class=text style="justify-self:start;align-self:stretch"></div> </section><section style="display:inline-block">
  <div class=text style="justify-self:start;align-self:stretch"></div>
  </section><section style="display:inline-block">x<div class=text style="justify-self:start;align-self:stretch"></div>x</section><section style="display:inline-block"><br><div class=text style="justify-self:start;align-self:stretch"></div><br></section>"#,
        "--script",
        r#"Array.from(document.querySelectorAll(".text"),n=>[n.offsetWidth,n.offsetHeight])"#,
    ]);
    assert_eq!(
        got,
        json!([[50, 50], [50, 50], [50, 50], [50, 50], [50, 50]])
    );
}

#[test]
fn balanced_fragment_results_match_the_full_tree_builder_and_recover_on_invalid_input() {
    let result = json(&[
        "eval",
        "--html",
        "<!doctype html><main></main>",
        "--script",
        r#"
        (async()=>{
          const main=document.querySelector("main"),template=document.createElement("template");
          const cases=[
            "text", "   <div></div>  ","<section><div lang='ja'>甲<span title='abc'>②</span></div></section>",
            "<div id='a' id='b'>x</div>","<span class=x>test&amp;test</span>",
            "<div>x\r\ny</div>","<div>one<div>two</div>","<section>1</span>",
            "<article class='abc' title='value>value'>a</article>","<span>hi\0</span>",
            "<div><svg><circle r='5'></circle></svg></div>","<main><br><em>ok</em></main>",
            "<div data-x='v' id='a'>x</div><span></span><div class='hello'>",
            "<section>inner</section>".repeat(100),
            "<div>".repeat(150)+"text"+"</div>".repeat(150)
          ];
          for(let i=0;i<32;i++)cases.push("<section data-i='"+i+"'><span class='a' aria-hidden=\"true\"> "+i+"</span><div>next</div></section>");
          for(const source of cases){
            template.innerHTML=source;main.innerHTML=source;
            if(main.innerHTML!==template.innerHTML)return [false,source];
          }
          const first=main.firstChild,changes=[];
          new MutationObserver(items=>changes.push(...items.map(r=>[r.removedNodes.length,r.addedNodes.length])))
            .observe(main,{childList:true});
          main.innerHTML="<div>A</div><div>B</div>";
          await Promise.resolve();
          return [true,first!==main.firstChild,first.isConnected,first.textContent,changes,main.textContent];
        })()
    "#,
    ]);
    assert_eq!(
        result,
        json!([true, true, false, " 31next", [[1, 2]], "AB"])
    );
}

#[test]
fn guarded_direct_calls_keep_argument_order_fallbacks_and_return_values() {
    let result = json(&[
        "eval",
        "--html",
        "<body>",
        "--script",
        r#"
        (()=>{
         const log=[];
         function id(x){return x}
         function field(x){return x.amount}
         function relation(a,b){return a==null ? b : a>=3 ? a+2 : a-2}
         function inc(x){return x+1}
         let n=0,expected=0;
         for(let i=0;i<64;i++){
           n+=relation(i%6,0);
           expected+=(i%6>=3?i%6+2:i%6-2);
         }
         log.push(n===expected,relation(null,"fallback"),relation(undefined,7),relation(document.all,"legacy"));
         const r={amount:3};
         for(let i=0;i<10;i++)field(r);
         Object.defineProperty(r,"amount",{get(){log.push("read");return 4}});
         log.push(field(r),field(Object.create({amount:9})));
         log.push(field(new Proxy(r,{get(t,k){log.push("proxy");return 6}})));
         log.push(inc({valueOf(){log.push("coerce");return 8}}));
         log.push(inc("a"),id(4,5),id()===undefined,id.call({},false),id.bind(null,123)());
         class C{}
         try{C()}catch(e){log.push(e.name)}
         const nested=inc(inc(inc(40)));
         return [log,nested,Reflect.apply(relation,null,[5,3]),new id({pass:true}).pass];
        })()
    "#,
    ]);
    assert_eq!(
        result,
        json!([
            [
                true,
                "fallback",
                7,
                "legacy",
                "read",
                4,
                9,
                "proxy",
                6,
                "coerce",
                9,
                "a1",
                4,
                true,
                false,
                123,
                "TypeError"
            ],
            43,
            7,
            true
        ])
    );
}

#[test]
fn reflected_constructors_are_data_properties_and_reading_author_descriptors_runs_no_script() {
    let result = json(&[
        "eval",
        "--html",
        "<!doctype html><body>",
        "--script",
        r#"
        (()=>{
          let seen=0;
          const expected=[];
          for(const name of ["DOMMatrix","DOMPoint","DOMRect","DOMRectReadOnly","IDBIndex","Node"]){
            const d=Reflect.getOwnPropertyDescriptor(self,name);
            expected.push(!!d && d.configurable && d.writable && !d.enumerable && !d.get &&
                d.value===self[name] && d.value===Object.getOwnPropertyDescriptor(self,name).value);
          }
          Object.defineProperty(self,"DOMQuad",{get(){seen++;return null},configurable:true});
          const desc=Object.getOwnPropertyDescriptor(self,"DOMQuad");
          const getter=Object.getOwnPropertyDescriptor(DOMPoint.prototype,"x");
          const mk=DOMMatrix.fromMatrix;
          const m=mk({a:3});
          return [expected,seen,typeof desc.get,getter.get.name,getter.set.name,
            getter.enumerable,m.a,m instanceof DOMMatrix,DOMMatrixReadOnly.length];
        })()
    "#,
    ]);
    assert_eq!(
        result,
        json!([
            [true, true, true, true, true, true],
            0,
            "function",
            "get x",
            "set x",
            true,
            3,
            true,
            0
        ])
    );
}

#[test]
fn affine_matrix_inversion_preserves_the_homogeneous_entries_and_small_nonzero_values() {
    let result = json(&[
        "eval",
        "--html",
        "<body>",
        "--script",
        r#"
        (()=>{
          const a=new DOMMatrix([1,-0.5,0.5,0, 0.5,2,-0.5,0, 0,0,1,0, 10,20,10,1]);
          const tiny=new DOMMatrix([1,0,0,1,1e-20,0]);
          const flat=new DOMMatrix().rotate(126).inverse();
          return [a.multiply(a.inverse()).isIdentity, tiny.isIdentity, tiny.inverse().e,
            flat.m33,flat.m44,flat.is2D,Number.isNaN(new DOMMatrix().scale(0).inverse().a)];
        })()
    "#,
    ]);
    assert_eq!(result, json!([true, false, -1e-20, 1, 1, true, true]));
}

#[test]
fn repeated_regexp_clones_preserve_slash_and_line_escapes() {
    let result = json(&[
        "eval",
        "--html",
        "<body>",
        "--script",
        r#"
        (()=>{
          const sources=["/","a/b","\\/","a\\/b","[/]","[\\/]","\\[a/b","\\\\/","x\ny","x\\\ny","\u2028","\u2029"];
          return sources.map(s=>{
            const re=new RegExp(s,"ig");re.lastIndex=4;
            const copy=structuredClone(structuredClone(re));
            return re.source===copy.source && re.flags===copy.flags && copy.lastIndex===0?copy.source:false;
          });
        })()
    "#,
    ]);
    assert_eq!(
        result,
        json!([
            r"\/", r"a\/b", r"\/", r"a\/b", "[/]", r"[\/]", r"\[a\/b", r"\\\/", r"x\ny", r"x\ny",
            r"\u2028", r"\u2029"
        ])
    );
}

#[test]
fn queued_microtasks_report_the_thrown_object_and_keep_draining_jobs() {
    let result = json(&[
        "eval",
        "--html",
        "<body>",
        "--script",
        r#"
        (async()=>{
          const value=new Error('microtask'), seen=[];
          addEventListener("error",e=>{
            seen.push(e.error===value,e.cancelable);
            e.preventDefault();
          },{once:true});
          queueMicrotask(()=>{throw value});
          queueMicrotask(()=>seen.push("next"));
          await Promise.resolve();
          return seen;
        })()
    "#,
    ]);
    assert_eq!(result, json!([true, true, "next"]));
}

#[test]
fn native_list_iterators_observe_mutations_and_custom_getters() {
    let result = json(&[
        "eval",
        "--html",
        r#"<div><i>a</i><i>b</i></div>"#,
        "--script",
        r#"
        (()=>{
            const root=document.querySelector('div');
            const list=root.querySelectorAll('i'), live=root.children, value=Array.prototype.values;
            const a=live[0],b=live[1],c=document.createElement('i');
            const iter=value.call(live);
            const results=[iter.next().value===a];
            root.append(c);a.remove();
            results.push(iter.next().value===c,iter.next().done);
            root.append(a);
            results.push(iter.next().done,[...list].map(x=>x===a?'a':'b').join(''),
                [...list.entries()].every(([i,n])=>list[i]===n),
                [...Array.prototype.keys.call(live)].join());
            const visits=[],custom=value.call(list);
            results.push(custom.next().value===a);
            Object.defineProperty(list,'length',{configurable:true,get(){visits.push(0);return 1}});
            results.push(custom.next().done,visits.length);
            delete list.length;
            const proto=Object.getPrototypeOf(live);
            const desc=Object.getOwnPropertyDescriptor(proto,'length');
            const each=value.call(live);
            results.push(each.next().value===b);
            Object.defineProperty(proto,'length',{configurable:true,get(){visits.push(1);return 1}});
            try{results.push(each.next().done,visits.join())}
            finally{Object.defineProperty(proto,'length',desc)}
            const reads=[];
            const proxy=new Proxy(list,{get(t,k){reads.push(String(k));return Reflect.get(t,k,t)}});
            results.push([...value.call(proxy)].length,reads.join());
            return results;
        })()
    "#,
    ]);
    assert_eq!(
        result,
        json!([
            true,
            true,
            true,
            true,
            "ab",
            true,
            "0,1,2",
            true,
            true,
            1,
            true,
            true,
            "0,1",
            2,
            "length,0,length,1,length"
        ])
    );
}

#[test]
fn weak_reference_accepts_local_and_well_known_symbols_only() {
    let result = json(&[
        "eval",
        "--html",
        r#"<body>"#,
        "--script",
        r#"
        (()=>{
            const sym=Symbol('token'),values=[Symbol(),sym,Symbol.iterator,Symbol.for('token')];
            return values.map(s=>{try{const ref=new WeakRef(s);return ref.deref()===s&&ref.deref()===s}
            catch(e){return e.name}});
        })()
    "#,
    ]);
    assert_eq!(result, json!([true, true, true, "TypeError"]));
}

#[test]
fn direct_local_writes_preserve_failed_conversions_and_nested_returns() {
    let result = json(&[
        "eval",
        "--html",
        r#"<body>"#,
        "--script",
        r#"
        (()=>{
            function compute(){
                var a=3,b=5,c=a;
                a=b; b=c;
                const observations=[a,b];
                const throwing={get value(){throw 42}};
                try{a=throwing.value;}catch(e){observations.push(e,a)}
                try{b=({valueOf(){throw 9}})+b}catch(e){observations.push(e,b)}
                const list=[1,2,3];
                let sum=0, n=0, item;
                for(let i=0;i<list.length;i++){item=list[i];sum=sum+item;n++}
                const immutable=1;
                try{immutable=3}catch(e){observations.push(e.name)}
                const own={width:17};let alias=own;alias=alias.width;
                return [observations,sum,n,alias];
            }
            function call(x){return x+4}
            function run(n){try{return call(n)}finally{n=3}}
            function* gen(){yield run(4);return run(5)}
            class Base {constructor(v){this.value=v}}
            class Valid extends Base {constructor(v){super(v);return undefined}}
            class Invalid extends Base {constructor(){super(1);return 2}}
            let rejected;
            try{new Invalid}catch(e){rejected=e.name}
            const it=gen();
            return [compute(),new Valid(4).value,rejected,it.next().value,it.next().value,
                Array.from([1,2],call),run(8)];
        })()
    "#,
    ]);
    assert_eq!(
        result,
        json!([
            [[5, 3, 42, 5, 9, 3, "TypeError"], 6, 3, 17],
            4,
            "TypeError",
            8,
            9,
            [5, 6],
            12
        ])
    );
}

#[test]
fn attrs_support_inherited_node_operations_and_clone_a_live_detached_copy() {
    let result = json(&[
        "eval",
        "--html",
        r#"<body>"#,
        "--script",
        r#"
        (()=>{
          const doc=document.implementation.createHTMLDocument('doc'), div=doc.createElement('div');
          const a=doc.createAttributeNS('urn:t','x:key'), b=doc.createAttributeNS('urn:t','y:key');
          const before=a.lookupNamespaceURI('xml');
          a.value=b.value='original';
          div.setAttributeNodeNS(a);
          const c=Node.prototype.cloneNode.call(a,true);
          const d=document.importNode(c);
          a.value='changed';
          return [a.isSameNode(a), a.isSameNode(c), c.isEqualNode(b),a.isEqualNode(c),
            a.contains(a),div.contains(a),c.value,d.name,c.ownerElement===null,d.ownerDocument===document,
            a.baseURI===doc.baseURI, before,a.lookupNamespaceURI('xml'),div.lookupPrefix('http://www.w3.org/XML/1998/namespace'),
            a.getRootNode()===a,a.hasChildNodes(),a.isConnected, a.isDefaultNamespace('http://www.w3.org/1999/xhtml'),
            a.childNodes===a.childNodes,a.childNodes.length];
        })()
    "#,
    ]);
    assert_eq!(
        result,
        json!([
            true,
            false,
            true,
            false,
            true,
            false,
            "original",
            "x:key",
            true,
            true,
            true,
            null,
            "http://www.w3.org/XML/1998/namespace",
            null,
            true,
            false,
            false,
            true,
            true,
            0
        ])
    );
}

#[test]
fn empty_id_and_token_validation_follow_dom_order() {
    let result = json(&[
        "eval",
        "--html",
        r#"<body>"#,
        "--script",
        r#"
        (()=>{
            const root=document.createDocumentFragment(), a=document.createElement("div");
            root.appendChild(a);a.id="";
            const check=(x,y)=>{try{return a.classList.replace(x,y)}catch(e){return e.name}};
            return [root.getElementById(""),check(" ",""),check(""," "),check("a ","b"),check("a","b")];
        })()
    "#,
    ]);
    assert_eq!(
        result,
        json!([
            null,
            "SyntaxError",
            "SyntaxError",
            "InvalidCharacterError",
            false
        ])
    );
}

#[test]
fn stationary_corner_animation_keeps_the_same_pixels() {
    let capture = |extra: &str| {
        let html = format!(
            "<!doctype html><style>@keyframes still{{from{{corner-shape:round}}}}div{{width:100px;height:100px;background:green;border-radius:50px;{extra}}}</style><div></div>"
        );
        run(&["screenshot", "--html", &html, "--viewport", "128x128"])
    };
    let plain = capture("");
    assert!(plain == capture("animation:still 1s steps(1,start) paused"));
    assert!(plain != capture("corner-shape:bevel"));
}

#[test]
fn xml_parsing_keeps_live_namespace_declarations_and_cdata() {
    let result = json(&[
        "eval",
        "--html",
        r#"<body>"#,
        "--script",
        r#"
        (()=>{
            const source='<a xmlns="urn:a" title="first" xmlns:p="urn:p" p:b="1" xmlns:w="urn:w">'+
                '<p:c w:b="2" xmlns:q="urn:q" other="z"><![CDATA[foo]]></p:c><q xmlns=""/></a>';
            const doc=new DOMParser().parseFromString(source,'application/xml');
            const a=doc.documentElement;
            const names=node=>[...node.attributes].map(attr=>attr.name);
            const x=a.firstChild;
            return [a.namespaceURI,names(a),a.lookupPrefix('urn:p'),a.lookupNamespaceURI('p'),
              a.attributes[2].namespaceURI,a.attributes[2].prefix,x.namespaceURI,names(x),
              x.firstChild.lookupPrefix('urn:q'),x.getAttributeNS('urn:w','b'),x.firstChild.data,
              a.lastChild.namespaceURI,a.lastChild.lookupNamespaceURI(null)];
        })()
    "#,
    ]);
    assert_eq!(
        result,
        json!([
            "urn:a",
            ["xmlns", "xmlns:p", "xmlns:w", "title", "p:b"],
            "p",
            "urn:p",
            "http://www.w3.org/2000/xmlns/",
            "xmlns",
            "urn:p",
            ["xmlns:q", "w:b", "other"],
            "q",
            "2",
            "foo",
            null,
            null
        ])
    );
}

#[test]
fn replacements_preserve_original_neighbor_records_and_separate_self_removal() {
    let result = json(&[
        "eval",
        "--html",
        r#"<body>"#,
        "--script",
        r#"
        (()=>{
          function change(index,source) {
            const root=document.createElement('div');
            root.innerHTML='<b id=a></b><i id=b></i><u id=c></u>';
            const o=new MutationObserver(()=>{});
            o.observe(root,{childList:true});
            const all=[...root.children];root.replaceChild(all[source],all[index]);
            return o.takeRecords().map(r=>[[...r.removedNodes].map(n=>n.id).join(),
                 [...r.addedNodes].map(n=>n.id).join(),r.previousSibling?.id||'',r.nextSibling?.id||''].join(':'));
          }
          return [change(1,0), change(1,1), change(1,2),change(0,2),change(2,0)];
        })()
    "#,
    ]);
    assert_eq!(
        result,
        json!([
            ["a:::b", "b:a::c"],
            ["b::a:c", ":b:a:c"],
            ["c::b:", "b:c:a:"],
            ["c::b:", "a:c::b"],
            ["a:::b", "c:a:b:"]
        ])
    );
}

#[test]
fn mutation_delivery_respects_creation_order_for_a_reversed_batch() {
    let result = json(&[
        "eval",
        "--html",
        r#"<body>"#,
        "--script",
        r#"
        (async()=>{
            const order=[],a=document.createElement('i'),b=document.createElement('u');
            const first=new MutationObserver(()=>order.push(1));
            const last=new MutationObserver(()=>order.push(2));
            last.observe(b,{attributes:true});first.observe(a,{attributes:true});
            b.id="b";a.id="a";await Promise.resolve();
            return order;
        })()
    "#,
    ]);
    assert_eq!(result, json!([1, 2]));
}

#[test]
fn normalize_notifies_each_append_before_removing_its_source() {
    let result = json(&[
        "eval",
        "--html",
        r#"<body>"#,
        "--script",
        r#"
        (()=>{
            const root=document.createElement('div');
            root.append('a','b','','c','');
            const original=[...root.childNodes],range=document.createRange();
            range.selectNodeContents(original[3]);
            const o=new MutationObserver(()=>{});
            o.observe(root,{childList:true,subtree:true,characterData:true,characterDataOldValue:true});
            root.normalize();
            const records=o.takeRecords().map(x=>x.type==='characterData'?'add '+x.oldValue:
              'remove '+original.indexOf(x.removedNodes[0]));
            return [root.textContent,root.childNodes.length,range.toString(),range.startOffset,records];
        })()
    "#,
    ]);
    assert_eq!(
        result,
        json!([
            "abc",
            1,
            "c",
            2,
            [
                "add a", "remove 1", "remove 2", "add ab", "remove 3", "remove 4"
            ]
        ])
    );
}

#[test]
fn rebuilding_a_list_preserves_measurement_text_ownership_and_paint() {
    let style = r#"<style>body{margin:0;color:#080;font:16px/20px sans-serif}
       .dense{width:80px}.big{font-size:24px;letter-spacing:2px}
       .red{color:red;text-align:right}.caps{text-transform:uppercase}
       .space{white-space:pre}.initial::first-letter{font-size:30px}</style>"#;
    let after = r#"<div class=red>Blue sky</div><div class=dense>Long wrapping text</div><div class=big>North</div><div class=caps>South</div><div class=space>  spaced  text</div><div class=initial>Initial</div><div>East</div><div>East</div>"#;
    let before = "<div>North</div><div>East</div><div>Initial</div><div>South</div><div>Blue sky</div><div>Long wrapping text</div><div>spaced text</div>";
    let mutating = format!(
        r#"{style}<main>{before}</main><script>
        const host=document.querySelector('main'), old=host.firstChild;
        void host.offsetHeight;
        host.innerHTML='{after}';
        old.style.color='orange';
        void host.offsetHeight;
        const cells=host.querySelectorAll('div');
        const range=new Range();
        range.selectNodeContents(cells[1]);
        if (old.isConnected || range.getClientRects().length<2 || cells[2].textContent!=='North')
            host.replaceChildren('invalid output');
        </script>"#
    );
    let render = |html: &str| {
        let png = run(&["screenshot", "--html", html, "--viewport", "260x290"]);
        image::load_from_memory(&png).unwrap().to_rgba8()
    };
    let expected = render(&format!("{style}<main>{after}</main>"));
    assert!(expected.pixels().any(|p| p[0] > 180 && p[1] < 90));
    assert_eq!(render(&mutating), expected);
}

#[test]
fn event_dictionaries_observe_prototype_mutations_traps_and_order() {
    let result = json(&[
        "eval",
        "--html",
        r#"<main><span></span></main>"#,
        "--script",
        r#"
        (()=>{
            const order=[], proto={
              get cancelable(){order.push(this===options?'owner':'wrong');this.detail=23;return true}
            };
            const options={
              get bubbles(){order.push('bubbles');Object.setPrototypeOf(this,proto);return true},
              detail:0
            };
            const ev=new CustomEvent('seen',options);
            const reads=[];
            const proxy=new Proxy({detail:22},{get(t,k,r){reads.push(String(k));return Reflect.get(t,k,r)}});
            const ev2=new CustomEvent('seen',proxy);
            const opt=Object.create(new Proxy({bubbles:true,detail:9},{get(t,k,r){return Reflect.get(t,k,r)}}));
            const ev3=new CustomEvent('seen',opt);
            let caught='';
            try{new Event('seen',{get composed(){throw new SyntaxError('composed')}})}catch(e){caught=e.name}
            const log=[],root=document.querySelector('main');
            const child=root.firstChild;
            root.addEventListener('seen',e=>log.push([e.detail,e.target===child,e.currentTarget===root]),{once:true});
            child.dispatchEvent(ev);child.dispatchEvent(ev3);
            return [order,ev.cancelable,ev.detail,reads,ev2.detail,ev3.bubbles,ev3.detail,caught,log];
        })()
    "#,
    ]);
    assert_eq!(
        result,
        json!([
            ["bubbles", "owner"],
            true,
            23,
            ["bubbles", "cancelable", "composed", "detail"],
            22,
            true,
            9,
            "SyntaxError",
            [[23, true, true]]
        ])
    );
}

#[test]
fn direct_text_replacement_keeps_ranges_observers_documents_and_script_hooks() {
    let result = json(&[
        "eval",
        "--html",
        r#"<body>"#,
        "--script",
        r#"
        (()=>{
           const host=document.createElement("SECTION");
           const records=new MutationObserver(()=>{});records.observe(host,{childList:true,subtree:true});
           const edge=document.createRange();edge.setStart(host,0);edge.collapse(true);
           host.textContent='abc';const old=host.firstChild;
           document.body.append(host);
           const live=document.createRange();live.setStart(old,1);live.setEnd(old,2);
           host.textContent='next';const current=host.firstChild;
           const detached=[old.textContent,old.parentNode===null,live.startContainer===host,live.startOffset,
             edge.startContainer===host,edge.startOffset,current!==old];
           host.textContent='';
           const log=records.takeRecords().map(r=>[r.addedNodes[0]?.data||'',r.removedNodes[0]?.data||'']);
           const foreign=document.implementation.createHTMLDocument('child');
           const div=foreign.createElement('div');div.textContent='other';
           const script=document.createElement('script');
           document.body.appendChild(script);
           script.text='self.newScriptValue=17';
           return [host.localName,detached,log,div.firstChild.ownerDocument===foreign,self.newScriptValue];
        })()
    "#,
    ]);
    assert_eq!(
        result,
        json!([
            "section",
            ["abc", true, true, 0, true, 0, true],
            [["abc", ""], ["next", "abc"], ["", "next"]],
            true,
            17
        ])
    );
}

#[test]
fn inherited_setters_recheck_mutated_owners_proxies_and_new_own_fields() {
    let result = json(&[
        "eval",
        "--html",
        r#"<body>"#,
        "--script",
        r#"
        (()=>{
        "use strict";
        const a={},mid=Object.create(a),p=Object.create(mid),o=Object.create(p),log=[];
        function store(obj,value){obj.foo=value}
        function set1(x){log.push(['a',x,this===o]);}
        function set2(x){log.push(['b',x,this===o]);if(x===4)Object.defineProperty(this,'foo',{value:41,writable:true,configurable:true});}
        Object.defineProperty(a,"foo",{set:set1,configurable:true});
        store(o,1);store(o,2);
        Object.defineProperty(a,"foo",{set:set2,configurable:true});
        store(o,3);store(o,4);store(o,5);log.push(o.foo);delete o.foo;
        Object.defineProperty(mid,"foo",{set:set1,configurable:true});
        store(o,6);delete mid.foo;
        store(o,7);
        Object.setPrototypeOf(p,new Proxy(mid,{set(t,k,v,r){log.push(['proxy',v,r===o]);return true;}}));
        store(o,8);
        Object.setPrototypeOf(p,mid);
        store(o,9);
        Object.defineProperty(a,'foo',{get(){return 3},set:undefined,configurable:true});
        try{store(o,10)}catch(e){log.push(e.name)}
        return log;
        })()
    "#,
    ]);
    assert_eq!(
        result,
        json!([
            ["a", 1, true],
            ["a", 2, true],
            ["b", 3, true],
            ["b", 4, true],
            5,
            ["a", 6, true],
            ["b", 7, true],
            ["proxy", 8, true],
            ["b", 9, true],
            "TypeError"
        ])
    );
}

#[test]
fn positioned_controls_stretch_with_opposing_insets_while_images_retain_natural_size() {
    let result = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>body{margin:0}article{position:relative;width:150px;height:100px}article>*{position:absolute;margin:0;box-sizing:border-box;inset:3px;width:auto;height:auto;}</style><article><input type=text><input type=button><input type=checkbox><input type=radio><input type=image><input type=color><input type=date><input type=range><input type=search><input type=file><img><canvas width=40 height=30></canvas><select><option>A</option></select><textarea></textarea><progress></progress><meter></meter></article>"#,
        "--script",
        r#"
        [...document.querySelectorAll('article>*')].map(e=>[e.type||e.localName,e.offsetWidth,e.offsetHeight])
    "#,
    ]);
    assert_eq!(
        result,
        json!([
            ["text", 144, 94],
            ["button", 144, 94],
            ["checkbox", 144, 94],
            ["radio", 144, 94],
            ["image", 144, 94],
            ["color", 144, 94],
            ["date", 144, 94],
            ["range", 144, 94],
            ["search", 144, 94],
            ["file", 144, 94],
            ["img", 0, 0],
            ["canvas", 40, 30],
            ["select-one", 144, 94],
            ["textarea", 144, 94],
            ["progress", 144, 94],
            ["meter", 144, 94]
        ])
    );
}

#[test]
fn indexed_numeric_loops_preserve_view_bounds_conversion_and_traps() {
    let result = json(&[
        "eval",
        "--html",
        r#"<body>"#,
        "--script",
        r#"
        (()=>{
           function update(view,n,i=1){view[i]=n;return view[i]}
           const arrays=[Int8Array, Uint8Array, Uint8ClampedArray, Int16Array, Uint16Array, Int32Array,Uint32Array,Float32Array,Float64Array];
           const conversions=arrays.map(Type=>{
               const all=new Type(4),v=all.subarray(1,3);
               const x=update(v,-257),y=update(v,65538);
               update(v,7,5);
               return [x,y,all[0],all[3],v[5]===undefined];
           });
           let value=9,count=0;
           const invalid={valueOf(){count++;throw new Error('stop')}};
           try{value+=invalid}catch{}
           const clamped=new Uint8ClampedArray(3);
           update(clamped,2.5);
           let big;
           try{update(new BigInt64Array(2),4)}catch(e){big=e.name}
           const trace=[],proxy=new Proxy(new Int32Array(4),{
             set(t,k,v){trace.push('write');t[k]=v;return true},
             get(t,k){trace.push('read');return t[k]}
           });
           const wrote=update(proxy,51);
           let sum=0,scale=13;
           const bytes=new Uint8Array(16);
           for(let i=0;i<bytes.length;i++){sum+=i*scale;bytes[i]=sum&255;}
           let f=4n;f+=3n;f*=f;
           return [conversions,value,count,clamped[1],big,trace,wrote,bytes[15],sum,String(f)];
        })()
    "#,
    ]);
    assert_eq!(
        result,
        json!([
            [
                [-1, 2, 0, 0, true],
                [255, 2, 0, 0, true],
                [0, 255, 0, 0, true],
                [-257, 2, 0, 0, true],
                [65279, 2, 0, 0, true],
                [-257, 65538, 0, 0, true],
                [4_294_967_039u32, 65538, 0, 0, true],
                [-257, 65538, 0, 0, true],
                [-257, 65538, 0, 0, true]
            ],
            9,
            1,
            2,
            "TypeError",
            ["write", "read"],
            51,
            24,
            1560,
            "49"
        ])
    );
}

#[test]
fn imported_rules_follow_prior_layer_order_before_inline_scripts() {
    let result = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>
@layer low, high;
@import "data:text/css,p%7Bcolor%3Ared%7D" layer(high);
@import "data:text/css,p%7Bcolor%3Ablue%7D" layer(low);
</style><p>a</p><script>self.readAtParse=getComputedStyle(document.querySelector('p')).color</script>"#,
        "--script",
        r#"
        [self.readAtParse,getComputedStyle(document.querySelector('p')).color]
    "#,
    ]);
    assert_eq!(result, json!(["rgb(255, 0, 0)", "rgb(255, 0, 0)"]));
}

#[test]
fn scoped_import_respects_start_and_end_boundaries() {
    let result = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>@import "data:text/css,.x%7Bpadding-left%3A11px%7D" scope((.start) to (.stop));</style><main class=start><div class=x>a</div><aside class=stop><div class=x>b</div></aside></main><div class=x>c</div>"#,
        "--script",
        r#"
        [...document.querySelectorAll('.x')].map(x=>getComputedStyle(x).paddingLeft)
    "#,
    ]);
    assert_eq!(result, json!(["11px", "0px", "0px"]));
}

#[test]
fn conditional_imports_reject_late_rules_and_keep_media_constraints() {
    let result = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>@import "data:text/css,p%7Bmargin-left%3A15px%7D" supports(display:block) screen;
@import "data:text/css,p%7Bmargin-left%3A31px%7D" print;
p{padding-top:3px}
@import "data:text/css,p%7Bmargin-left%3A50px%7D";
</style><p>a</p>"#,
        "--script",
        r#"
        getComputedStyle(document.querySelector('p')).marginLeft
    "#,
    ]);
    assert_eq!(result, json!("15px"));
}

#[test]
fn fragment_updates_fire_popstate_before_queued_hash_changes() {
    let result = json(&[
        "eval",
        "--html",
        r#"<body>"#,
        "--script",
        r##"
        (async()=>{
           const list=[],base=history.length;
           window.onpopstate=e=>list.push(["pop",location.hash,e.state,e.isTrusted,e.cancelable]);
           window.onhashchange=e=>list.push(["hash",new URL(e.oldURL).hash,new URL(e.newURL).hash]);
           location.hash="one";
           location.hash="one";
           const mark=list.length;
           location.hash="two";
           const count=list.length;
           location.hash="";
           const empty=[location.href.endsWith("#"),list.length];
           await new Promise(resolve=>setTimeout(resolve,30));
           return [list,mark,count,empty,history.length-base];
        })()
    "##,
    ]);
    assert_eq!(
        result,
        json!([
            [
                ["pop", "#one", null, true, false],
                ["pop", "#two", null, true, false],
                ["pop", "", null, true, false],
                ["hash", "", "#one"],
                ["hash", "#one", "#two"],
                ["hash", "#two", ""]
            ],
            1,
            2,
            [true, 3],
            3
        ])
    );
}

#[test]
fn repeated_link_clicks_preserve_history_length_and_avoid_duplicate_hash_changes() {
    let result = json(&[
        "eval",
        "--html",
        r#"<a href='#foo'>foo</a>"#,
        "--script",
        r##"
        (async()=>{
            const events=[],begin=history.length;
            window.onpopstate=e=>events.push(["pop",e.state,location.hash]);
            onhashchange=e=>events.push(["hash",new URL(e.newURL).hash]);
            location.hash="";const empty=location.href;
            location.hash="#";const pound=location.href;
            location.hash="#foo";const a=events.length;
            history.replaceState(77,"");
            document.querySelector("a").click();
            const after=[events.length,history.state,history.length-begin];
            location.hash="#foo";
            await new Promise(resolve=>setTimeout(resolve,40));
            return [empty,pound,a,after,events];
        })()
    "##,
    ]);
    assert_eq!(
        result,
        json!([
            "about:blank",
            "about:blank",
            1,
            [2, 77, 1],
            [
                ["pop", null, "#foo"],
                ["pop", null, "#foo"],
                ["hash", "#foo"]
            ]
        ])
    );
}

#[test]
fn import_rules_keep_independent_live_children_and_unlink_removed_sheets() {
    let result = json(&[
        "eval",
        "--html",
        r###"<!doctype html><style>@import url("data:text/css,p%7Bcolor%3Ared%7D");
@import url("data:text/css,p%7Bcolor%3Ared%7D") screen;</style><p>color</p>"###,
        "--script",
        r###"
        (()=>{
           const main=document.querySelector('style').sheet,p=document.querySelector('p');
           const color=()=>getComputedStyle(p).color;
           const a=main.cssRules[0],b=main.cssRules[1];
           const child=b.styleSheet;
           const out=[a.type,a.constructor.name,a instanceof CSSRule,child!==a.styleSheet,
             child===b.styleSheet,child.ownerRule===b,child.parentStyleSheet===main,
             child.ownerNode===null,b.media===b.media,b.media.mediaText,
             child.cssRules.length,color()];
           child.insertRule('p{color:green}',child.cssRules.length);
           out.push(color(),a.styleSheet.cssRules.length,child.cssRules.length);
           main.deleteRule(1);
           out.push(child.parentStyleSheet===null,b.parentStyleSheet===null,main.cssRules.length,color());
           try {main.insertRule("body{}",0)}catch(e){out.push(e.name)}
           return out;
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            3,
            "CSSImportRule",
            true,
            true,
            true,
            true,
            true,
            true,
            true,
            "screen",
            1,
            "rgb(255, 0, 0)",
            "rgb(0, 128, 0)",
            1,
            2,
            true,
            true,
            1,
            "rgb(255, 0, 0)",
            "HierarchyRequestError"
        ])
    );
}

#[test]
fn cssom_import_insertions_preserve_the_parent_and_constructed_sheet_rules() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (()=>{
            const el=document.createElement('style');document.head.appendChild(el);
            const sheet=el.sheet, spec='@import url("data:text/css,") layer(theme) screen;';
            const at=sheet.insertRule(spec);
            const r=sheet.cssRules[at], c=r.styleSheet;
            let rejected='';
            try{new CSSStyleSheet().insertRule(spec)}catch(e){rejected=e.name}
            return [at, r.layerName, r.media.mediaText, c.parentStyleSheet===sheet,c.ownerRule===r,rejected];
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([0, "theme", "screen", true, true, "SyntaxError"])
    );
}

#[test]
fn media_and_page_assignments_forward_to_the_live_declaration_objects() {
    let result = json(&[
        "eval",
        "--html",
        r###"<!doctype html><style>@import url("data:text/css,p%7Bcolor%3Ared%7D") print; @page :first {margin-top:2px}</style><p>Hello</p>"###,
        "--script",
        r###"
        (()=>{
        const [imported,page]=document.styleSheets[0].cssRules,p=document.querySelector("p");
        const media=imported.media;
        const out=[getComputedStyle(p).color,media.mediaText];
        imported.media="screen";
        out.push(getComputedStyle(p).color,media===imported.media,media.mediaText);
        page.style="margin-top: 10px;";
        out.push(page.constructor.name,page.selectorText,page.style.cssText,page.style===page.style);
        page.selectorText=":left";
        out.push(page.selectorText);
        return out;})()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            "rgb(0, 0, 0)",
            "print",
            "rgb(255, 0, 0)",
            true,
            "screen",
            "CSSPageRule",
            ":first",
            "margin-top: 10px;",
            true,
            ":left"
        ])
    );
}

#[test]
fn custom_upgrades_still_invalidate_defined_style_and_geometry() {
    let result = json(&[
        "eval",
        "--html",
        r###"<!doctype html><style>counter-box{display:block;height:10px}counter-box:defined{height:24px}</style><counter-box></counter-box><div></div>"###,
        "--script",
        r###"
        (()=>{
           class CounterBox extends HTMLElement{}
           const box=document.querySelector('counter-box'), normal=document.querySelector('div');
           const current=()=>[box.matches(':defined'),box.offsetHeight,normal.matches(':defined')];
           const first=current();
           customElements.define('counter-box',CounterBox);
           return [first,current(),box instanceof CounterBox];
        })()
    "###,
    ]);
    assert_eq!(result, json!([[false, 10, true], [true, 24, true], true]));
}

#[test]
fn repeated_dom_reads_follow_text_attribute_and_node_identity_changes() {
    let result = json(&[
        "eval",
        "--html",
        r###"<div id=sample data-key=before><span>initial</span></div>"###,
        "--script",
        r###"
        (()=>{
            const box=document.getElementById("sample"), span=box.firstChild;
            function read(name){return [box.getAttribute(name),box.textContent]}
            const seen=[read('data-key'),read('data-key')];
            box.dataset.key="after";
            span.firstChild.data="changed";
            seen.push(read('DATA-KEY'));
            const attr=box.getAttributeNode('data-key');
            attr.value='from-node';seen.push(read('data-key'));
            box.removeAttribute('data-key');
            seen.push(read('data-key'),read('data-key'));
            let n=0;
            const key={toString(){box.setAttribute('data-key',String(++n));span.textContent='step'+n;return 'data-key'}};
            seen.push(read(key),read(key));
            span.remove();seen.push(read('data-key'));
            box.appendChild(span);seen.push(read('data-key'));
            const original=Element.prototype.getAttribute;
            Object.defineProperty(box,'getAttribute',{value(){return 'patched'},configurable:true});
            seen.push(read('data-key'),original.call(box,'data-key'));
            const second=box.cloneNode(true);
            second.setAttribute('data-key','clone');second.lastChild.textContent='copy';
            seen.push(original.call(box,'data-key'),second.getAttribute('data-key'),box.textContent,second.textContent);
            return seen;
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            ["before", "initial"],
            ["before", "initial"],
            ["after", "changed"],
            ["from-node", "changed"],
            [null, "changed"],
            [null, "changed"],
            ["1", "step1"],
            ["2", "step2"],
            ["2", ""],
            ["2", "step2"],
            ["patched", "step2"],
            "2",
            "2",
            "clone",
            "step2",
            "copy"
        ])
    );
}

#[test]
fn literal_bitwise_operations_keep_conversions_branch_order_and_result_values() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (()=>{
          function branch(x){
             const out=[];
             if(x&2)out.push(1);
             if(!(x&2))out.push(2);
             if((x&7)===0)out.push(3);
             if((x&7)!=0)out.push(4);
             if((x&0)==0 && (x&1)!==0)out.push(5);
             return [out.join(),(x&6)||13,x|4,x^1,x<<35,x>>33,x>>>1];
          }
          const calls=[];
          const obj={valueOf(){calls.push('convert');return 3}};
          const log=[];
          for(const input of [0,2,-1,1.9,"5",null,undefined,NaN]){
             const k=branch(input),rhs=[2,6,4,1,35,33,1];
             if(k[1]!==((input&rhs[1])||13)||k[2]!== (input|rhs[2])||
                k[3]!== (input^rhs[3]) || k[4]!== (input<<rhs[4]) ||
                k[5]!== (input>>rhs[5]) || k[6]!== (input>>>rhs[6])) throw Error('numeric mismatch');
             log.push(k[0]);
          }
          const converted=branch(obj);
          function probe(x){if(x&0)return 1;return 0}
          for(const bad of [2n,Symbol(),{valueOf(){throw new RangeError()}}]){
             try{probe(bad)}catch(e){log.push(e.name)}
          }
          return [log,calls.length,converted];
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            [
                "2,3",
                "1,4",
                "1,4,5",
                "2,4,5",
                "2,4,5",
                "2,3",
                "2,3",
                "2,3",
                "TypeError",
                "TypeError",
                "RangeError"
            ],
            12,
            ["1,4,5", 2, 7, 2, 24, 1, 1]
        ])
    );
}

#[test]
fn document_named_reads_preserve_override_order_accessors_and_user_proxies() {
    let result = json(&[
        "eval",
        "--html",
        r###"<title>local</title><body>"###,
        "--script",
        r###"
        (()=>{
         const f=document.createElement("form"), original=document.createElement;
         const out=[typeof original,document.alpha===undefined];
         f.name='createElement';document.body.appendChild(f);
         out.push(document.createElement===f);
         f.name='alpha';
         out.push(document.alpha===f, document.createElement===original,original.call(document,"B").localName);
         f.remove();
         let reads=0;
         Object.defineProperty(document,"alpha",{get(){reads++;return 203},configurable:true});
         out.push(document.alpha,document.alpha,reads);
         delete document.alpha;
         const events=[];
         const proxy=new Proxy(document,{get(t,k){events.push(String(k));return Reflect.get(t,k,t)}});
         out.push(proxy.title,events.join(),document.alpha===undefined);
         return out;
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            "function", true, true, true, true, "b", 203, 203, 2, "local", "title", true
        ])
    );
}

#[test]
fn contextual_scripts_run_once_on_connection_and_inner_html_remains_inert() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body><main></main>"###,
        "--script",
        r###"
        (()=>{
          const pos=document.createRange(),box=document.querySelector('main');
          pos.selectNodeContents(box);
          window.trace=[];
          const fragment=pos.createContextualFragment('<section><script>trace.push("range")<\/script></section>');
          const script=fragment.firstChild.firstChild;
          const out=[script.async,trace.length];
          box.appendChild(fragment);
          out.push(trace.join());
          script.remove();box.appendChild(script);
          box.innerHTML='<script>trace.push("html")<\/script>';
          out.push(trace.join());
          const another=pos.createContextualFragment('<template><script>trace.push("template")<\/script></template>');
          box.appendChild(another);
          out.push(trace.join());return out;
        })()
    "###,
    ]);
    assert_eq!(result, json!([true, 0, "range", "range", "range"]));
}

#[test]
fn cssom_repeated_values_respect_priority_order_and_noop_mutations() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (()=>{
        const node=document.createElement('div'),s=node.style;
        s.cssText='color:red; width:4px; margin-left:8px; margin-inline-start:6px';
        document.body.appendChild(node);s.setProperty('color','red','important');
        const o=new MutationObserver(()=>{});
        o.observe(node,{attributes:true,attributeOldValue:true});
        s.color='blue'; const a=[s.color,s.getPropertyPriority("color"),s[0],o.takeRecords().length];
        s.color='blue'; a.push(o.takeRecords().length);
        s.setProperty("color","blue","important");a.push(s.color,s.getPropertyPriority("color"),o.takeRecords().length);
        s.setProperty("color","blue"); a.push(s.getPropertyPriority("color"),s[0],o.takeRecords().length);
        s.marginLeft="8px";a.push(s[2],s[3],getComputedStyle(node).marginLeft,o.takeRecords().length);
        s.setProperty('width','','bad'); a.push(s.width);
        s.color='   '; a.push(s.color);
        const b=document.createElement('b'); b.style.color='blue'; b.style.width='3px'; b.style.color='red'; b.style.color='blue';
        a.push(b.style.color,b.style.width,s.width);
        return a;
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            "blue",
            "",
            "color",
            1,
            0,
            "blue",
            "important",
            1,
            "",
            "color",
            1,
            "margin-inline-start",
            "margin-left",
            "8px",
            1,
            "4px",
            "blue",
            "blue",
            "3px",
            "4px"
        ])
    );
}

#[test]
fn form_event_constructors_read_dictionaries_in_order_and_keep_subclass_identity() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (()=>{
        const order=[],btn=document.createElement('button'),data=new FormData();
        data.append("key","one");
        class Addition extends FormDataEvent {}
        const e=new Addition("entry",{
        get bubbles(){order.push(1);return true},get cancelable(){order.push(2);return false},
        get composed(){order.push(3);return true},get formData(){order.push(4);return data}
        });
        const s=new SubmitEvent("send",{submitter:btn,cancelable:true});
        let seen=false;btn.addEventListener("send",v=>{seen=v===s&&v.submitter===btn;v.preventDefault()});
        const errors=[];
        for(const f of [()=>new SubmitEvent('send',{submitter:document}),()=>new FormDataEvent('bad'),()=>new FormDataEvent('bad',{formData:{}}),()=>SubmitEvent('send')]) {
        try{f()}catch(err){errors.push(err.name)}}
        return [order,e instanceof Addition,e instanceof Event,e.formData===data,e.bubbles,e.cancelable,e.composed,e.isTrusted,e.formData.get("key"),new SubmitEvent("send").submitter,btn.dispatchEvent(s),seen,SubmitEvent.length,FormDataEvent.length,errors];
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            [1, 2, 3, 4],
            true,
            true,
            true,
            true,
            false,
            true,
            false,
            "one",
            null,
            false,
            true,
            1,
            2,
            ["TypeError", "TypeError", "TypeError", "TypeError"]
        ])
    );
}

#[test]
fn default_flow_styles_and_heading_margins_are_visible_to_script() {
    let result = json(&[
        "eval",
        "--html",
        r###"<!doctype html><div style='text-indent:100px'><table></table></div><h4></h4><h5></h5><h6></h6><hr><search></search><slot></slot>"###,
        "--script",
        r###"
        (()=>{const read=(el,key)=>getComputedStyle(document.querySelector(el))[key];return [read('table','textIndent'),read('h4','marginTop'),read('h5','marginBottom'),read('h6','marginTop'),read('search','unicodeBidi'),read('hr','unicodeBidi'),read('slot','display')]})().map((v,i)=>i>=1&&i<=3?Math.round(parseFloat(v)):v)
    "###,
    ]);
    assert_eq!(
        result,
        json!(["0px", 21, 22, 25, "isolate", "isolate", "contents"])
    );
}

#[test]
fn only_event_handler_attributes_create_inline_listeners() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body><div id="source" oncustom="trace.push('custom')" onflash="trace.push('flash')" onclick="trace.push('click')" onwebkitanimationstart="trace.push('legacy')" onfocusin="trace.push('focusin')" onwheel="trace.push('wheel')" onhashchange="trace.push('hashchange')"></div></body>"###,
        "--script",
        r###"
        (()=>{
        const tgt=document.getElementById("source");
        const out=window.trace=[];
        for(const type of ["custom","flash","click","webkitAnimationStart","focusin","wheel","hashchange"]){
          tgt.addEventListener(type,()=>out.push("listen:"+type));
          tgt.dispatchEvent(new Event(type,{bubbles:true}));
        }
        tgt.setAttribute("onother","trace.push('bad')");
        tgt.dispatchEvent(new CustomEvent("other"));
        return out;
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            "listen:custom",
            "listen:flash",
            "click",
            "listen:click",
            "legacy",
            "listen:webkitAnimationStart",
            "focusin",
            "listen:focusin",
            "wheel",
            "listen:wheel",
            "listen:hashchange"
        ])
    );
}

#[test]
fn awaited_script_results_are_not_truncated_by_the_console_formatter() {
    let data = json(&[
        "eval",
        "--html",
        "<body>",
        "--script",
        r#"Promise.resolve({text:'a'.repeat(19990)+'🌱'.repeat(11000),
            rows:Array.from({length:3000},(_,i)=>[i,'row '+i]),end:42n})"#,
    ]);
    assert_eq!(data["text"], "a".repeat(19990) + &"🌱".repeat(11000));
    let rows = data["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 3000);
    for (i, row) in rows.iter().enumerate() {
        assert_eq!(*row, json!([i, format!("row {i}")]));
    }
    assert_eq!(data["end"], "42");
}

#[test]
fn distinct_relative_css_urls_and_non_html_slot_styles_are_observable() {
    let result = json(&[
        "eval",
        "--html",
        r###"<!doctype html><style>.probe{}</style><div></div>"###,
        "--script",
        r###"
        (()=>{
        const style=document.querySelector("div").style;
        const rule=document.styleSheets[0].cssRules[0].style;
        const input=(s,prop)=>{
         s.width="10px";s.setProperty(prop,'url(a)');s.color="blue";s.setProperty(prop,'url(b)');
         const out=[s.getPropertyValue(prop),s[1],s.color,s.width];
         s.setProperty(prop,'url(a)',"important");
         out.push(s.getPropertyValue(prop),s.getPropertyPriority(prop));
         return out;
        };
        const svg=document.createElementNS("http://www.w3.org/2000/svg","slot"),slot=document.createElement('slot');
        document.body.append(svg,slot);
        return [input(style,'background-image'),input(rule,'mask-image'),getComputedStyle(svg).display,getComputedStyle(slot).display];
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            [
                "url(\"b\")",
                "background-image",
                "blue",
                "10px",
                "url(\"a\")",
                "important"
            ],
            [
                "url(\"b\")",
                "mask-image",
                "blue",
                "10px",
                "url(\"a\")",
                "important"
            ],
            "inline",
            "contents"
        ])
    );
}

#[test]
fn table_cells_share_the_first_baseline_when_align_content_requests_it() {
    let result = json(&[
        "eval",
        "--html",
        r###"<!doctype html><style>td{padding:0;height:50px;font:10px/10px sans-serif}td+td{font:20px/20px sans-serif}#a td{vertical-align:baseline}#b td{align-content:baseline}#c td{vertical-align:bottom;align-content:baseline}</style><body><table id="a"><tr><td><div>top<br>bottom</div></td><td><div>top<br>bottom</div></td></tr></table><table id="b"><tr><td><div>top<br>bottom</div></td><td><div>top<br>bottom</div></td></tr></table><table id="c"><tr><td><div>top<br>bottom</div></td><td><div>top<br>bottom</div></td></tr></table>"###,
        "--script",
        r###"
        (()=>{const shifts=['a','b','c'].map(id=>[...document.querySelectorAll('#'+id+' div')].map(e=>e.offsetTop));return [shifts[0][0]===shifts[2][0],shifts[0][0]>0,shifts[0][0]===shifts[1][0],shifts[0][1]===shifts[1][1]]})()
    "###,
    ]);
    assert_eq!(result, json!([true, true, true, true]));
}

#[test]
fn detached_node_wrapper_cleanup_preserves_observable_script_state() {
    let result = json(&[
        "eval",
        "--html",
        r###"<main></main>"###,
        "--script",
        r###"
        (async()=>{
        const wraps = new WeakMap(), group = new WeakSet();
        class Boxed extends class {constructor(node){return node}}{
          #code=42;
          static get(node){return node.#code;}
        }
        const parent=document.querySelector('main');
        let weak,first,list,style,other,raised=0;
        function prepare(){
          parent.innerHTML='<article><span></span></article>'.repeat(12);
          list=parent.querySelectorAll('article'); first=list[0]; first.tag=7;
          const expando=list[1];Object.defineProperty(expando,'token',{value:8});
          list[2][5]='indexed';
          Object.setPrototypeOf(list[3],Object.assign(Object.create(HTMLElement.prototype),{v:9}));
          Object.preventExtensions(list[4]);new Boxed(list[5]);
          wraps.set(list[6],'weak key');group.add(list[7]);weak=new WeakRef(list[8]);
          style=list[9].style;style.marginLeft='3px';
          other=list[10].firstElementChild;other.addEventListener('check',()=>raised++);
          const sym=Symbol.for('private');list[11][sym]=10;
          parent.replaceChildren();
        }
        prepare();
        for(let j=0;j<3;j++){
          for(let i=0;i<2600;i++){
            const tmp=document.createElement('div');tmp.textContent='tmp '+i;
          }
          await new Promise(done=>setTimeout(done,0));
        }
        other.dispatchEvent(new Event("check"));parent.append(...list);
        return [list[0]===first,first.tag,list[1].token,list[2][5],list[3].v,Object.isExtensible(list[4]),
          Boxed.get(list[5]),wraps.get(list[6]),group.has(list[7]),weak.deref()===list[8],style===list[9].style,
          list[9].style.marginLeft,other.parentNode===list[10],raised,list[11][Symbol.for('private')],parent.childElementCount];
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            true, 7, 8, "indexed", 9, false, 42, "weak key", true, true, true, "3px", true, 1, 10,
            12
        ])
    );
}

#[test]
fn detached_node_cache_releases_unobserved_wrappers_without_losing_native_ids() {
    let out = Command::new(env!("CARGO_BIN_EXE_crowser"))
        .env("CATPAW_RENDER_STATS", "1")
        .args([
            "eval",
            "--html",
            "<main></main>",
            "--script",
            r#"
        (async()=>{
          const a=document.querySelector("main");
          a.innerHTML="<p>record</p>".repeat(2600);
          const held=a.querySelectorAll("p");
          for(let i=0;i<held.length;i++)held[i].className="kept";
          a.replaceChildren();
          await new Promise(done=>setTimeout(done,0));
          return [held.length,held[79].textContent,held[2599].className];
        })()
        "#,
        ])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        serde_json::from_slice::<Value>(&out.stdout).unwrap(),
        json!([2600, "record", "kept"])
    );
    let log = String::from_utf8_lossy(&out.stderr);
    let released = log
        .lines()
        .filter_map(|s| s.strip_prefix("[render] node wrappers "))
        .any(|stats| {
            let fields: Vec<_> = stats.split_ascii_whitespace().collect();
            let after: usize = fields[0].parse().unwrap();
            let before: usize = fields[3].trim_end_matches(',').parse().unwrap();
            before > after + 1000
        });
    assert!(released, "{log}");
}

#[test]
fn repeated_strings_keep_code_units_coercion_order_and_tail_lengths() {
    let result = json(&[
        "eval",
        "--html",
        "<body>",
        "--script",
        r#"
    (()=>{
        const order=[];
        const repeated=String.prototype.repeat.call({toString(){order.push(1);return 'aΔ'}},
          {valueOf(){order.push(2);return 5.2}});
        const lengths=[0,1,2,3,5,7,8,15,65,199,1234];
        const values=['a','abc','éß','🌳𝄞','中a','\ud83d','\ude00x'];
        let n=0;
        for(const value of values)for(const times of lengths) {
          let actual=value.repeat(times), expected='';
          for(let i=0;i<times;i++)expected+=value;
          if(actual!==expected||actual.length!==times*value.length)throw Error("repeat mismatch");
          ++n;
        }
        const long='å🌳'.repeat(200003);
        return [order,repeated,n,long.length,long.slice(-6)];
    })()"#,
    ]);
    assert_eq!(result, json!([[1, 2], "aΔaΔaΔaΔaΔ", 77, 600009, "å🌳å🌳"]));
}

#[test]
fn property_caches_follow_absent_paths_shape_changes_getters_and_exotic_prototypes() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (()=>{
        function read(o){return o.optional}
        function write(o,v){o.a=v;return o.a}
        const root=Object.create(null), p=Object.create(root), child=Object.create(p);
        const call=()=>{const v=read(child);return v===undefined?'absent':v};
        const out=[call(),call()];root.optional=1;out.push(call());root.optional=2;out.push(call());
        delete root.optional;out.push(call());
        let effects=0;
        Object.defineProperty(p,'optional',{configurable:true,get(){return ++effects}});
        out.push(call(),call(),effects);
        delete p.optional;out.push(call());
        const proxy=new Proxy({}, {get(){return ++effects}}); Object.setPrototypeOf(root,proxy);
        out.push(call(),call(),effects);
        const a={a:1},b={x:0,a:1};let sum=0;
        for(let i=0;i<2500;i++)sum+=write(i%2?a:b,i);
        out.push(sum,a.a,b.a);
        Object.defineProperty(a,"a",{get(){return 77},set(v){this.mark=v},configurable:true});
        out.push(write(a,12),a.mark,write(b,9));
        let big={};for(let i=0;i<200;i++)big['field'+i]=i;
        for(let i=0;i<40;i++)read(big);
        big.optional='late';out.push(read(big));delete big.optional;out.push(String(read(big)));
        const plain=Object.create(null);
        const miss=x=>x.dead;
        out.push(String(miss(plain)),String(miss(plain)));plain.dead=5;out.push(miss(plain));
        return out
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            "absent",
            "absent",
            1,
            2,
            "absent",
            1,
            2,
            2,
            "absent",
            3,
            4,
            4,
            3123750,
            2499,
            2498,
            77,
            12,
            9,
            "late",
            "undefined",
            "undefined",
            "undefined",
            5
        ])
    );
}

#[test]
fn literal_switch_keeps_strict_keys_default_fallthrough_and_nonliteral_order() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (()=>{
        const out=[];
        function pick(x){
         let ans='';
         switch(x) {
          case 0:ans+='zero';break;case 1:ans+='one';
          case 2:ans+='two';break;default:ans+='other';
          case 3:ans+='three';break;case "2":ans+='string';break;
          case 2:ans+='second';break;case 'α':ans+='unicode';break;
          case '2':ans+='duplicate';break;case 4:ans+='four';
         }
         return ans;
        }
        for(const v of [-0,1,2,'2',3,4,NaN,1.1,2n,true,null,'α',{valueOf(){throw 1}}])out.push(pick(v));
        function noDefault(x){switch(x){case 'a':case 'b':case 'c':case 'd':case 'e':case 'f':return x;case 'g':return 3;} return 'none'}
        out.push(noDefault('g'),noDefault('c'),noDefault(false));
        let n=0;switch(1){case 0:break;case (++n):n+=2;break;case 1:case 2:case 3:case 4:n+=10;break;}
        out.push(n);
        for(let i=0;i<6;i++){
          switch(i){case 0:case 2:continue;case 1:out.push('one');break;case 3:case 4:out.push(i);break;case 5:out.push('last');}
          out.push('break');
        }
        return out;
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            "zero",
            "onetwo",
            "two",
            "string",
            "three",
            "four",
            "otherthree",
            "otherthree",
            "otherthree",
            "otherthree",
            "otherthree",
            "unicode",
            "otherthree",
            3,
            "c",
            "none",
            3,
            "one",
            "break",
            3,
            "break",
            4,
            "break",
            "last",
            "break"
        ])
    );
}

#[test]
fn disposable_stacks_capture_methods_move_resources_and_preserve_suppression() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (() => {
          const log = [], source = new DisposableStack(), old = { [Symbol.dispose]() {
            log.push(this === old ? 'old' : 'wrong'); throw 'outer';
          }};
          const same = source.use(old) === old;
          old[Symbol.dispose] = () => log.push('new');
          const value = source.adopt(6, v => { log.push(v); throw undefined; });
          source.defer(() => { log.push('inner'); throw 'first'; });
          const live = source.move();
          const disposed = [source.disposed, live.disposed];
          let error;
          try { live[Symbol.dispose](); } catch(e) { error = e; }
          live.dispose();
          try { source.defer(9); } catch(e) { log.push(e.name); }
          try { DisposableStack.prototype.dispose.call({}); } catch(e) { log.push(e.name); }
          const custom = SuppressedError(2, 3, {toString(){return 'example'}}, {cause:'ignore'});
          return [same, value, disposed, live.disposed, log, error instanceof SuppressedError,
            error.error, error.suppressed.error === undefined, error.suppressed.suppressed,
            custom instanceof Error, custom.message, custom.error, custom.suppressed, 'cause' in custom,
            Object.keys(custom), DisposableStack.prototype.dispose === DisposableStack.prototype[Symbol.dispose]];
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            true,
            6,
            [true, false],
            true,
            ["inner", 6, "old", "ReferenceError", "TypeError"],
            true,
            "outer",
            true,
            "first",
            true,
            "example",
            2,
            3,
            false,
            [],
            true
        ])
    );
}

#[test]
fn async_stack_awaits_in_reverse_order_and_does_not_assimilate_sync_return() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (async () => {
          const out = [], stack = new AsyncDisposableStack();
          stack.use(null);
          stack.use({[Symbol.dispose](){out.push("sync");return {then(){throw "unexpected";}}}});
          stack.adopt(12, async x => {out.push(x); await 0; out.push(-x); throw 'second';});
          stack.use({[Symbol.asyncDispose](){out.push('called'); return Promise.reject('first');}});
          const moved = stack.move(), promise = moved[Symbol.asyncDispose]();
          out.push(moved.disposed, stack.disposed);
          try {await promise;} catch(e) {out.push(e instanceof SuppressedError, e.error, e.suppressed);}
          await moved.disposeAsync();
          const rejected = AsyncDisposableStack.prototype.disposeAsync.call(new DisposableStack());
          try {await rejected;}catch(e) {out.push(e.name);}
          return out;
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            "called",
            true,
            true,
            12,
            -12,
            "sync",
            true,
            "second",
            "first",
            "TypeError"
        ])
    );
}

#[test]
fn disposable_method_getters_can_reenter_and_move_the_original_stack() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (() => {
          const log = [], holder = new DisposableStack();
          let moved;
          holder.use({get [Symbol.dispose]() {
            moved = holder.move();
            return function(){log.push('moved');};
          }});
          moved.dispose();
          const a = new DisposableStack();
          a.defer(() => {a.dispose(); log.push(a.disposed);});
          a.dispose();
          return log;
        })()
    "###,
    ]);
    assert_eq!(result, json!(["moved", true]));
}

#[test]
fn iterator_disposal_forwards_return_without_exposing_the_result() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (async () => {
          const log = [], iterator = (function*(){try {yield 2;} finally {log.push(3);}})();
          log.push(iterator.next().value);
          const a = iterator[Symbol.dispose]();
          const async = (async function*(){try {yield 4;} finally {await 1; log.push(5);}})();
          log.push((await async.next()).value);
          const b = await async[Symbol.asyncDispose]();
          try {await async[Symbol.asyncDispose].call({return(){throw 'oops'}});} catch(e) {log.push(e);}
          return [a === undefined, b === undefined, log];
        })()
    "###,
    ]);
    assert_eq!(result, json!([true, true, [2, 3, 4, 5, "oops"]]));
}

#[test]
fn custom_paper_accepts_css_lengths_including_px_before_a_separator() {
    for size in [
        "5in 3in",
        "  5in   3in ",
        "360pt x 216pt",
        "480px 288px",
        "480pxx288px",
        "480x288",
    ] {
        let bytes = run(&[
            "pdf",
            "--html",
            "<p>Page</p>",
            "--paper",
            size,
            "--margin",
            "0.5in",
            "--print-background",
        ]);
        let body = String::from_utf8_lossy(&bytes);
        assert!(body.contains("/MediaBox [0 0 360 216]"), "{size}");
    }
}

#[test]
fn frame_constructors_use_the_same_intrinsics_as_their_dynamic_functions() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (() => {
          const frame = document.body.appendChild(document.createElement("iframe"));
          const child = frame.contentWindow;
          const NewTarget = new child.Function();
          NewTarget.prototype = undefined;
          const mismatches = [];
          for (const name of ["AsyncDisposableStack","DisposableStack","SuppressedError","EvalError",
                "FinalizationRegistry","WeakRef","Proxy","Iterator","Atomics","Temporal","SharedArrayBuffer"]) {
            const intrinsic = child.Function("return " + name)();
            if (intrinsic === window[name] || intrinsic !== child[name]) mismatches.push(name);
          }
          for (const name of ["DisposableStack","AsyncDisposableStack","SuppressedError","EvalError"]) {
            const value = Reflect.construct(window[name], [], NewTarget);
            if (Object.getPrototypeOf(value) !== child[name].prototype) mismatches.push("proto " + name);
          }
          return mismatches;
        })()
    "###,
    ]);
    assert_eq!(result, json!([]));
}

#[test]
fn json_parsing_handles_latin1_utf16_and_extreme_exponents_without_widening() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (() => {
          const values=[];
          for(const letter of ['é','Ω','\ud800']) {
            const source = '[{"'+letter+'":-0,"text":"'+letter+'\\u00ff","r":1.2e+4},'
              +'{"'+letter+'":-123456789,"text":"escaped\\tline","r":9999999999}]';
            const parsed = JSON.parse(source);
            const tokens = [];
            JSON.parse(source,(k,v,context)=>{ if (k==='r') tokens.push(context.source);return v; });
            values.push(Object.is(parsed[0][letter],-0), parsed[0].text === letter+'ÿ',
              parsed[1][letter],parsed[1].text==='escaped\tline',parsed[0].r, parsed[1].r, tokens);
            if (!['01','-','-01','2.e2','1e','1e-','0e2e','1.2.3','2 '+letter].every(n=>{
              try { JSON.parse('{"'+letter+'":'+n+'}');return false; } catch(e) {return e instanceof SyntaxError;}
            })) return false;
          }
          return [values, JSON.parse('1.' + '2'.repeat(100)) === Number('1.'+'2'.repeat(100)),
            JSON.parse('{"Ω":1e400}').Ω === Infinity,Object.is(JSON.parse('{"Ω":-1e-400}').Ω,-0)];
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            [
                true,
                true,
                -123456789,
                true,
                12000,
                9999999999_i64,
                ["1.2e+4", "9999999999"],
                true,
                true,
                -123456789,
                true,
                12000,
                9999999999_i64,
                ["1.2e+4", "9999999999"],
                true,
                true,
                -123456789,
                true,
                12000,
                9999999999_i64,
                ["1.2e+4", "9999999999"]
            ],
            true,
            true,
            true
        ])
    );
}

#[test]
fn dense_index_updates_keep_coercion_receiver_and_object_rest_keys() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (() => {
          const out = [], dense=[100,2,3], typed = new Uint8Array([255,3]);
          const key={ [Symbol.toPrimitive](){ out.push('convert');return '1'; }};
          dense[key] += 4;
          const before = dense[1]++;
          typed[0] += 1;
          typed[1] *= 3;
          const {[1]:one,...rest}=dense;
          out.push(before,one,Object.keys(rest),typed[0],typed[1]);
          const base=[3,5,7];
          const receiver={__proto__:base, add(i,v){super[i] += v;}};
          receiver.add(0, 5);
          out.push(base[0],receiver[0],Object.hasOwn(receiver,0));
          const trace=[];
          const proxy=new Proxy([9],{
            get(a,k){trace.push(['get',typeof k,k]);return a[k];},
            set(a,k,v){trace.push(['set',typeof k,k]);a[k]=v;return true;}
          });
          proxy[0] += 2;
          const frozen=Object.freeze([99]);
          try{(function(){'use strict';frozen[0]++;})()}catch(e){out.push(e.name);}
          const a=[1], alias=a;
          a[0] += (Object.defineProperty(alias,0,{value:10,writable:false}),2);
          out.push(a[0],trace);
          return out;
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            "convert",
            6,
            7,
            ["0", "2"],
            0,
            9,
            3,
            8,
            true,
            "TypeError",
            10,
            [["get", "string", "0"], ["set", "string", "0"]]
        ])
    );
}

#[test]
fn document_creation_errors_use_the_child_views_own_constructors() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (() => {
          const a = document.body.appendChild(document.createElement('iframe'));
          const b = document.body.appendChild(document.createElement('iframe'));
          let error;
          try {a.contentDocument.createElement('1foo');} catch(e) {error = e;}
          const win = a.contentWindow, C = win.DOMException, Other = b.contentWindow.DOMException;
          const quota = new win.QuotaExceededError('full', {quota:30,requested:40});
          let attr, root;
          try {a.contentDocument.createAttribute('bad name');} catch(e){attr=e;}
          try {document.createAttribute('bad name');} catch(e){root=e;}
          return [C !== DOMException, C !== Other, C === win.DOMException,
              Object.getPrototypeOf(C.prototype) === win.Error.prototype,
              error instanceof C, error instanceof win.Error, error instanceof DOMException, error.code,
              attr instanceof C, attr.name, root instanceof DOMException, root instanceof C,
              C.INVALID_CHARACTER_ERR,C.prototype.DATA_CLONE_ERR,quota instanceof C,quota.quota,quota.requested];
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            true,
            true,
            true,
            true,
            true,
            true,
            false,
            5,
            true,
            "InvalidCharacterError",
            true,
            false,
            5,
            25,
            true,
            30,
            40
        ])
    );
}

#[test]
fn wide_bytecode_operands_keep_jumps_handlers_and_suspended_frames_aligned() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (() => {
          const fields=[], declarations=[], names=[];
          for (let i=0;i<440;++i) {
            fields.push("target.field"+i+"="+i+";");
            declarations.push("let local"+i+"="+i+";");
            names.push("local"+i);
          }
          const generate = Function("return function* (key) { const target={};" +
            declarations.join("") + fields.join("") +
            "try {const all=["+names.join(",")+"]; if(key<0) throw new Error('early');"+
            "yield all[key]+target.field439; return local253+local254+local255+local439;}" +
            "catch(e){yield e.message;return 0;}finally{yield target.field301;}}")();
          const a=generate(325), b=generate(-1);
          return [a.next().value,b.next().value,a.next().value,b.next().value,
            a.next().value,b.next().value,a.next().done,b.next().done];
        })()
    "###,
    ]);
    assert_eq!(result, json!([764, "early", 301, 301, 1201, 0, true, true]));
}

#[test]
fn frame_references_keep_identity_across_registry_sweeps_and_round_trips() {
    let result = json(&[
        "eval",
        "https://example.test/",
        "--html",
        r###"<body>
        <iframe id="child" srcdoc="<script>
          self.values=[];
          self.accept = (o) => {values.push(o);return o;};
          self.at = i => values[i];
          self.make = n => ({value:n,plus(k){return this.value+k;}});
        </script>"></iframe>"###,
        "--wait-function",
        "typeof child.contentWindow.accept === 'function'",
        "--script",
        r###"(() => {
            const peer = child.contentWindow, inputs=[], imports=[];
            for(let i=0;i<640;++i) {
                const item={index:i};
                inputs.push(item);
                if(peer.accept(item)!==item) return 'round trip';
                const other=peer.make(i);
                imports.push(other);
                if(peer.accept(other)!==other) return 'identity';
            }
            for(const i of [0,1,5,253,254,255,511,512,639]) {
                if(peer.at(2*i)!==inputs[i] || peer.at(2*i+1)!==imports[i]) return 'wrong object';
                if(imports[i].plus(9)!==i+9) return 'wrong receiver';
            }
            return [inputs.length,imports.length,imports[639]===imports[638],peer.at(0).index];
        })()"###,
    ]);
    assert_eq!(result, json!([640, 640, false, 0]));
}

#[test]
fn lazy_element_properties_do_not_invoke_page_descriptor_wrappers() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (() => {
          let calls=[];
          const define = Object.defineProperty;
          Object.defineProperty=(target,key,desc)=>{calls.push(key);return define(target,key,desc)};
          const script=document.createElement("script");
          script.fetchPriority="HIGH";
          const image=document.createElement("img");
          image.crossOrigin="anonymous";
          return [script.fetchPriority,image.crossOrigin,calls];
        })()
    "###,
    ]);
    assert_eq!(result, json!(["high", "anonymous", []]));
}

#[test]
fn relative_time_uses_localized_units_parts_and_observable_option_order() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (() => {
          const seen=[], opts=new Proxy({numeric:'always'}, {get(o,k){seen.push(k);return o[k];}});
          const f = new Intl.RelativeTimeFormat("en",opts);
          const pieces=f.formatToParts(12345.125,"minutes");
          const es=new Intl.RelativeTimeFormat("es",{numeric:"auto"});
          const errors=[];
          for(const op of [()=>Intl.RelativeTimeFormat(),()=>f.format(NaN,"day"),()=>f.format(1,"hoursX"),
            ()=>Intl.RelativeTimeFormat.prototype.format.call({},1,"year"),
            ()=>new Intl.RelativeTimeFormat("en",{style:"digital"})]) {
            try {op()} catch(e){errors.push(e.name)}
          }
          return [seen,f.format(-0,"day"), f.format(2,"days"),es.format(-1,"day"),
             f.resolvedOptions().numberingSystem, f.resolvedOptions().numeric, f.resolvedOptions().style,
             pieces.map(p=>p.type),pieces.map(p=>p.value).join('')===f.format(12345.125,"minute"),
             pieces.every(p=>p.type==="literal"?!("unit"in p):p.unit==="minute"),errors];
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            ["localeMatcher", "numberingSystem", "style", "numeric"],
            "0 days ago",
            "in 2 days",
            "ayer",
            "latn",
            "always",
            "long",
            [
                "literal", "integer", "group", "integer", "decimal", "fraction", "literal"
            ],
            true,
            true,
            [
                "TypeError",
                "RangeError",
                "RangeError",
                "TypeError",
                "RangeError"
            ]
        ])
    );
}

#[test]
fn duration_options_precision_and_validation_follow_the_unit_sequence() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (() => {
          const d = new Intl.DurationFormat("en", {style:"digital",fractionalDigits:3});
          const values={hours:1,minutes:2,seconds:3,microseconds:456789};
          const seen=[];
          const text=d.format(new Proxy(values,{get(o,k){seen.push(k);return o[k];}}));
          const parts=d.formatToParts(values);
          const choices=d.resolvedOptions();
          const errors=[];
          for(const input of [{},{minutes:0.2},{years:2**32},{days:-2,hours:3},{seconds:2**53},"not-a-duration",null]){
            try{d.format(input);}catch(e){errors.push(e.name);}
          }
          try{new Intl.DurationFormat("en",{hours:"numeric",minutes:"long"});}catch(e){errors.push(e.name);}
          return [seen,text,parts.map(x=>x.value).join("")===text,choices.minutes,
             choices.hoursDisplay,choices.fractionalDigits,errors];
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            [
                "days",
                "hours",
                "microseconds",
                "milliseconds",
                "minutes",
                "months",
                "nanoseconds",
                "seconds",
                "weeks",
                "years"
            ],
            "1:02:03.456",
            true,
            "2-digit",
            "always",
            3,
            [
                "TypeError",
                "RangeError",
                "RangeError",
                "RangeError",
                "RangeError",
                "RangeError",
                "TypeError",
                "RangeError"
            ]
        ])
    );
}

#[test]
fn relative_numbering_and_duration_unit_parts_preserve_locale_fallback() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (() => {
          const r=new Intl.RelativeTimeFormat("en-u-nu-arab",{numberingSystem:"invalid"});
          const o=r.resolvedOptions();
          const n=new Intl.NumberFormat("en",{style:"unit",unit:"minute",unitDisplay:"long"});
          const d=new Intl.DurationFormat("en",{style:"long"});
          return [Object.keys(o),o.locale,o.numberingSystem,r.format(3,"days"),
            new Intl.RelativeTimeFormat("en",{numberingSystem:"unknown-abc"}).resolvedOptions().numberingSystem,
            n.format(3),n.formatToParts(3).map(p=>[p.type,p.value]),
            d.formatToParts({minutes:3}).map(p=>[p.type,p.value,p.unit])];
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            ["locale", "style", "numeric", "numberingSystem"],
            "en-u-nu-arab",
            "arab",
            "in ٣ days",
            "latn",
            "3 minutes",
            [["integer", "3"], ["literal", " "], ["unit", "minutes"]],
            [
                ["integer", "3", "minute"],
                ["literal", " ", "minute"],
                ["unit", "minutes", "minute"]
            ]
        ])
    );
}

#[test]
fn time_formatting_localizes_currency_and_accepts_temporal_values() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (() => {
          const d=new Intl.DurationFormat('en',{style:'digital',fractionalDigits:3});
          const f=new Intl.DurationFormat('en',{style:'short'});
          const usd=new Intl.NumberFormat('en-US',{style:'currency',currency:'USD'});
          const jpy=new Intl.NumberFormat('ja',{style:'currency',currency:'JPY'});
          const large=f.format({nanoseconds:100000000000000000000});
          const codes=Intl.supportedValuesOf("currency");
          const digits=Intl.supportedValuesOf("numberingSystem");
          return [d.format("PT2H1.56S"),d.format({hours:1234}),
            f.format(Temporal.Duration.from('P1D'))===f.format({days:1}),large.includes('100,000,000,000,000,000,000'),
            codes.includes("USD"),digits.includes("latn"),digits.includes("arab"),
            new Set(codes).size===codes.length,usd.format(5.5),jpy.resolvedOptions().maximumFractionDigits,
            usd.formatToParts(5.5).map(p=>p.value).join("")===usd.format(5.5)];
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            "2:00:01.560",
            "1234:00:00.000",
            true,
            true,
            true,
            true,
            true,
            true,
            "$5.50",
            0,
            true
        ])
    );
}

#[test]
fn promise_keyed_results_are_ordered_and_keep_symbols_without_inheriting_then() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (async () => {
          const token=Symbol("item"), calls=[];
          const data=Object.create({inherited:4});
          Object.defineProperties(data, {
            visible:{enumerable:true,get(){calls.push("read");return Promise.resolve("yes")}},
            hidden:{get(){throw Error("not enumerable")}},
            ["__proto__"]:{value:2,enumerable:true},
            [token]:{value:3,enumerable:true},
          });
          const result=await Promise.allKeyed(data);
          const settled=await Promise.allSettledKeyed({a:Promise.reject(1), b:2});
          let invalid, reason;
          try{await Promise.allKeyed(null)}catch(e){invalid=e instanceof TypeError}
          try{await Promise.allSettledKeyed({get first(){throw 9}})}catch(e){reason=e}
          return [calls, Object.getPrototypeOf(result)===null, Reflect.ownKeys(result).map(String),
            result.visible,result.__proto__,result[token], Object.getPrototypeOf(settled)===null,
            settled.a.status,settled.a.reason,settled.b.status,settled.b.value,invalid,reason];
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            ["read"],
            true,
            ["visible", "__proto__", "Symbol(item)"],
            "yes",
            2,
            3,
            true,
            "rejected",
            1,
            "fulfilled",
            2,
            true,
            9
        ])
    );
}

#[test]
fn promise_try_resolves_same_constructor_after_callback_and_propagates_getter_errors() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (async () => {
          const order=[];
          class Sub extends Promise {
            constructor(f){order.push("construct");super(f)}
          }
          const first=Sub.resolve("a");
          order.length=0;
          const same=Sub.try(()=>{order.push("same");return first});
          const other=Sub.try((x,y)=>{order.push("call");return x+y},1,2);
          const log=order.slice();
          const bad=Promise.resolve(4);
          Object.defineProperty(bad,"constructor",{get(){throw 5}});
          let getter,rejected;
          try{Promise.try(()=>bad)}catch(e){getter=e}
          try{await Promise.try(()=>{throw 6})}catch(e){rejected=e}
          return [same===first,other instanceof Sub,log,await other,getter,rejected];
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([true, true, ["same", "call", "construct"], 3, 5, 6])
    );
}

#[test]
fn error_brand_is_independent_of_prototype_and_pause_ignores_arguments() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (() => {
          const e=new RangeError();
          Object.setPrototypeOf(e,null);
          const fake=Object.create(Error.prototype);
          const hostile={valueOf(){throw 1}, toString(){throw 2}};
          return [Error.isError(e),Error.isError(new AggregateError([])),Error.isError(fake),
            Error.isError(new Proxy(e,{})),Error.isError(null),Atomics.pause(hostile)===undefined,
            Atomics.pause(-1)===undefined,Atomics.pause.length];
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([true, true, false, false, false, true, true, 0])
    );
}

#[test]
fn data_view_metadata_tracks_bounds_while_reads_keep_throwing() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (() => {
          const b=new ArrayBuffer(8,{maxByteLength:32});
          const fixed=new DataView(b,2,4), tracked=new DataView(b,3);
          const state=()=>[fixed.byteLength,fixed.byteOffset,tracked.byteLength,tracked.byteOffset];
          const result=[state()];
          b.resize(4); result.push(state());
          try{fixed.getInt8(0)}catch(e){result.push(e.name)}
          b.resize(2); result.push(state());
          b.resize(11); result.push(state());
          b.transfer(); result.push(state());
          try{tracked.setInt8(0,1)}catch(e){result.push(e.name)}
          try{Object.getOwnPropertyDescriptor(DataView.prototype,"byteLength").get.call({})}
          catch(e){result.push(e.name)}
          return result;
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            [4, 2, 5, 3],
            [0, 0, 1, 3],
            "TypeError",
            [0, 0, 0, 0],
            [4, 2, 8, 3],
            [0, 0, 0, 0],
            "TypeError",
            "TypeError"
        ])
    );
}

#[test]
fn immutable_slices_have_independent_storage_and_transfer_copies_or_moves_bytes() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (() => {
          class Buffer extends ArrayBuffer { static get [Symbol.species](){throw 1} }
          const b=new Buffer(4,{maxByteLength:12});
          new Uint8Array(b).set([2,3,4,5]);
          const snap=b.sliceToImmutable(-3,-1);
          new Uint8Array(b)[1]=9;
          const larger=b.transferToImmutable(6);
          const small=new Uint8Array([3,4]).buffer.transferToImmutable(1);
          const empty=new ArrayBuffer(0).sliceToImmutable(0,0);
          const results=[snap.constructor===ArrayBuffer, snap.immutable, snap.resizable,
            Array.from(new Uint8Array(snap)),snap.slice(0).immutable, snap.sliceToImmutable().immutable,
            b.detached, b.immutable, larger.immutable, larger.maxByteLength, Array.from(new Uint8Array(larger)),
            Array.from(new Uint8Array(small)),empty.immutable];
          for(const f of [()=>snap.transfer(),()=>snap.transferToFixedLength(),()=>snap.transferToImmutable(),
            ()=>snap.resize(5),()=>ArrayBuffer.prototype.sliceToImmutable.call({})]){
            try{f();results.push("miss")}catch(e){results.push(e.name)}
          }
          return results;
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            true,
            true,
            false,
            [3, 4],
            false,
            true,
            true,
            false,
            true,
            6,
            [2, 9, 4, 5, 0, 0],
            [3],
            true,
            "TypeError",
            "TypeError",
            "TypeError",
            "TypeError",
            "TypeError"
        ])
    );
}

#[test]
fn immutable_view_assignments_property_descriptors_and_rejected_stores_do_not_coerce() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (() => {
          const b=new Uint8Array([12, 19, 7]).buffer.transferToImmutable();
          const a=new Uint8Array(b),view=new DataView(b);
          let hits=0; const val={valueOf(){hits++;return 0}};
          const desc=Object.getOwnPropertyDescriptor(a,"0");
          const accepted=[Reflect.set(a,0,val),Reflect.set(a,-1,5),Reflect.set(a,1,5,{}),
            Reflect.defineProperty(a,0,{value:12}),Reflect.defineProperty(a,0,{value:268}),
            Reflect.defineProperty(a,0,{writable:true}),Reflect.defineProperty(a,0,{value:val})];
          a[0]=2;
          const errors=[];
          for(const op of [()=>{"use strict"; a[0]=7},()=>a.set([],val),()=>a.sort(()=>{hits++}),
              ()=>a.reverse(),()=>a.copyWithin(val,0),()=>a.fill(val),()=>view.setUint8(val,val),
              ()=>Atomics.store(a,val,val),()=>Atomics.add(a,val,val),()=>Atomics.compareExchange(a,val,val,val)]) {
            try{op();errors.push(false)}catch(e){errors.push(e instanceof TypeError)}
          }
          a.extra=1;
          return [[desc.writable,desc.configurable,desc.enumerable,desc.value],accepted,errors,hits,
            view.getUint8(1),Atomics.load(a,1),Array.from(a),a.extra,a.subarray(1).buffer===b,
            a.slice().buffer.immutable,a.map(x=>x+1)[0],Object.isFrozen(Object.freeze(a))];
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            [false, false, true, 12],
            [false, false, false, true, false, false, false],
            [true, true, true, true, true, true, true, true, true, true],
            0,
            19,
            19,
            [12, 19, 7],
            1,
            true,
            false,
            13,
            true
        ])
    );
}

#[test]
fn immutable_storage_validates_species_and_list_before_writes() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (() => {
          const fixed=new Uint8Array([7,8]).buffer.transferToImmutable();
          const numbers=new Uint8Array(fixed),b=new ArrayBuffer(2);
          class Readonly {constructor(){return numbers}}
          class Source extends Uint8Array {static get [Symbol.species](){return Readonly}}
          class BadBuffer extends ArrayBuffer {static get [Symbol.species](){return class {constructor(){return fixed}}}}
          const mutable=new ArrayBuffer(8,{maxByteLength:16});
          const errors=[];let called=0;
          for(const op of [()=>new Source(2).map(()=>called++),()=>new Source(2).slice(),
              ()=>new BadBuffer(2).slice(),()=>Uint8Array.from.call(Readonly,[1]),()=>Uint8Array.of.call(Readonly,1),
              ()=>mutable.sliceToImmutable({valueOf(){mutable.resize(2);return 0}},5),
              ()=>structuredClone([b,fixed],{transfer:[b,fixed]})]) {
            try{op();errors.push(false)}catch(e){errors.push(e.name)}
          }
          return [errors,called,b.detached,Array.from(numbers)];
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            [
                "TypeError",
                "TypeError",
                "TypeError",
                "TypeError",
                "TypeError",
                "RangeError",
                "DataCloneError"
            ],
            0,
            false,
            [7, 8]
        ])
    );
}

#[test]
fn uint8array_encodings_validate_alphabet_padding_and_non_ascii_code_units() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (() => {
          const values=Uint8Array.fromHex("00fBff09");
          const URL={alphabet:"base64url",omitPadding:true};
          const encoded=values.toBase64(URL);
          const strict={lastChunkHandling:"strict"};
          let results=[values.toHex(),encoded,values.toBase64(),Uint8Array.fromBase64(encoded,URL).toHex(),
              Uint8Array.fromBase64(" Z g =\n=").toHex(),Uint8Array.fromBase64("Zh==").toHex(),
              Uint8Array.fromBase64("Zm8=",strict).toHex(),values.subarray(1,3).toHex()];
          for(const run of [()=>Uint8Array.fromBase64("Zh==",strict),()=>Uint8Array.fromBase64("Zg",strict),
              ()=>Uint8Array.fromBase64("AA+/=",URL),()=>Uint8Array.fromBase64("A\vA=="),
              ()=>Uint8Array.fromHex("0\ud800"),()=>Uint8Array.fromHex(new String("ff")),
              ()=>values.toBase64({alphabet:{toString(){return "base64"}}}),
              ()=>Uint8Array.prototype.toHex.call(new Uint8ClampedArray(3))]){
            try{run();results.push("missing")}catch(e){results.push(e.name)}
          }
          return results;
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            "00fbff09",
            "APv_CQ",
            "APv/CQ==",
            "00fbff09",
            "66",
            "66",
            "666f",
            "fbff",
            "SyntaxError",
            "SyntaxError",
            "SyntaxError",
            "SyntaxError",
            "SyntaxError",
            "TypeError",
            "TypeError",
            "TypeError"
        ])
    );
}

#[test]
fn uint8array_streamed_decode_tracks_complete_input_and_preserves_partial_output() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (() => {
          const bytes=new Uint8Array(7).fill(9), view=bytes.subarray(1,5);
          const a=view.setFromBase64(" YW Jj  ZHU= ");
          const b=view.setFromBase64(" YW Jj  Zg= ",{lastChunkHandling:"stop-before-partial"});
          const c=view.setFromBase64(" YW Jj  Zg== ");
          const after=bytes.toHex();
          let hex,base;
          try{view.setFromHex("Af9aZ1")}catch(e){hex=e.name}
          const partial=bytes.toHex();
          try{view.setFromBase64("QUJD!")}catch(e){base=e.name}
          const target=new Uint8Array(1);
          const d=target.setFromHex("ABxx");
          return [[a.read,a.written],[b.read,b.written],[c.read,c.written],after,hex,partial,
            base,bytes.toHex(),[d.read,d.written],target.toHex()];
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            [6, 3],
            [6, 3],
            [13, 4],
            "09616263660909",
            "SyntaxError",
            "09af9a63660909",
            "SyntaxError",
            "09414243660909",
            [2, 1],
            "ab"
        ])
    );
}

#[test]
fn uint8array_codecs_use_native_views_and_recheck_after_options() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (() => {
          const buffer=new ArrayBuffer(8,{maxByteLength:16}), a=new Uint8Array(buffer,1);
          const opts={get alphabet(){buffer.resize(3);return "base64"}};
          const result=a.setFromBase64("Zm8=",opts);
          const shared=new Uint8Array(new SharedArrayBuffer(3));
          shared.setFromHex("616263");
          const immutable=new Uint8Array(a.buffer.sliceToImmutable(1));
          const errors=[];let called=0;
          for(const operation of [()=>immutable.setFromBase64("",{get alphabet(){called++}}),
              ()=>immutable.setFromHex(""),()=>a.toBase64({get omitPadding(){buffer.transfer();return true}})]){
            try{operation();errors.push(false)}catch(e){errors.push(e.name)}
          }
          return [result,shared.toBase64(),immutable.toHex(),called,errors];
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([{"read":4,"written":2},"YWJj","666f",0,["TypeError","TypeError","TypeError"]])
    );
}

#[test]
fn resize_requires_a_resizable_buffer_before_observing_length() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (() => {
          let calls=0;
          const length={valueOf(){calls++;return 3}};
          const buffer=new ArrayBuffer(1,{maxByteLength:4});
          const errors=[];
          for (const b of [new ArrayBuffer(1), buffer.sliceToImmutable()]) {
            try{b.resize(length)}catch(e){errors.push(e.name)}
          }
          buffer.resize(length);
          return [calls,buffer.byteLength,errors];
        })()
    "###,
    ]);
    assert_eq!(result, json!([1, 3, ["TypeError", "TypeError"]]));
}

#[test]
fn webassembly_memory_growth_detaches_fixed_views_and_preserves_resizable_identity() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (() => {
          const m=new WebAssembly.Memory({initial:1,maximum:4}), p=65536;
          const one=m.buffer, first=new Uint8Array(one);
          first[7]=45;
          const out=[one===m.buffer,m.grow(1),one.detached,m.buffer.byteLength,new Uint8Array(m.buffer)[7]];
          const second=m.buffer, dynamic=m.toResizableBuffer();
          out.push(second.detached, dynamic.resizable, dynamic.maxByteLength, m.grow(1), dynamic===m.buffer);
          dynamic.resize(p*4);
          out.push(dynamic.byteLength,m.type().minimum);
          for(const op of [()=>m.grow(1),()=>dynamic.resize(p),()=>dynamic.transfer(),
              ()=>new WebAssembly.Memory({initial:0}).toResizableBuffer()]){
            try{op();out.push(false)}catch(e){out.push(e.name)}
          }
          const before=new ArrayBuffer(1);
          try{structuredClone(0,{transfer:[before,m.buffer]})}catch(e){out.push(e.name,before.detached)}
          const fixed=m.toFixedLengthBuffer();
          out.push(dynamic.detached, fixed.resizable,new Uint8Array(fixed)[7],m.grow(0),fixed.detached);
          return out;
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            true,
            1,
            true,
            131072,
            45,
            true,
            true,
            262144,
            2,
            true,
            262144,
            4,
            "RangeError",
            "RangeError",
            "TypeError",
            "TypeError",
            "DataCloneError",
            false,
            true,
            false,
            45,
            4,
            true
        ])
    );
}

#[test]
fn shared_webassembly_memory_retains_aliases_and_page_alignment() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (() => {
          const m=new WebAssembly.Memory({shared:true,initial:1,maximum:4});
          const a=m.buffer,v=new Int32Array(a);
          const result=[a.constructor.name,Object.isFrozen(a),a.growable,m.grow(1),a.byteLength,m.buffer.byteLength];
          Atomics.store(v,2,9);
          const b=m.toResizableBuffer(),w=new Int32Array(b);
          result.push(b.growable,w[2],b.maxByteLength,b===m.toResizableBuffer());
          w[2]=7;b.grow(3*65536);
          result.push(v[2],b.byteLength,m.buffer===b);
          try{b.grow(3*65536+1)}catch(e){result.push(e.name)}
          const c=m.toFixedLengthBuffer();
          b.grow(4*65536);
          result.push(c.byteLength,m.buffer.byteLength,v[2]);
          return result;
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            "SharedArrayBuffer",
            true,
            false,
            1,
            65536,
            131072,
            true,
            9,
            262144,
            true,
            7,
            196608,
            true,
            "RangeError",
            196608,
            262144,
            7
        ])
    );
}

#[test]
fn webassembly_tables_and_globals_enforce_value_and_address_types() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (() => {
          const table=new WebAssembly.Table({initial:2n, maximum:4n, element:"anyfunc",address:"i64"});
          const other=new WebAssembly.Table({initial:0,maximum:1,element:"externref"});
          const token={};
          const out=[table.get(1n),table.grow(2n)===2n,table.length===4n,other.grow(1,token),other.get(0)===token];
          const a=new WebAssembly.Global({value:"i32",mutable:true},0x100000001);
          const b=new WebAssembly.Global({value:"i64"},4n);
          out.push(a.value,a.valueOf(),b.value===4n);
          a.value=4.7;out.push(a.value);
          for(const op of [()=>table.get(1),()=>table.set(0n,()=>{}),()=>table.grow(1n),
              ()=>{b.value=0n},()=>new WebAssembly.Global({value:"i64"},5),
              ()=>new WebAssembly.Memory({shared:true,initial:0})]){
            try{op();out.push(false)}catch(e){out.push(e.name)}
          }
          return out;
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            null,
            true,
            true,
            0,
            true,
            1,
            1,
            true,
            4,
            "TypeError",
            "TypeError",
            "RangeError",
            "TypeError",
            "TypeError",
            "TypeError"
        ])
    );
}

#[test]
fn wasm_validates_memory64_and_executes_vector_operations() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (() => {
          const head=[0,97,115,109,1,0,0,0];
          const m=new Uint8Array([...head,5,3,1,4,1]);
          const simd=new Uint8Array([...head,1,5,1,96,0,1,127,3,2,1,0,7,5,1,1,102,0,0,
            10,25,1,23,0,253,12,42,...Array(15).fill(0),253,27,0,11]);
          const instance=new WebAssembly.Instance(new WebAssembly.Module(simd));
          const table=new WebAssembly.Table({element:"anyfunc",initial:1});
          table.set(0,instance.exports.f);
          return [WebAssembly.validate(m),WebAssembly.validate(simd),
                  WebAssembly.validate(simd.subarray(0,simd.length-1)),table.get(0)()];
        })()
    "###,
    ]);
    assert_eq!(result, json!([true, true, false, 42]));
}

#[test]
fn text_codecs_restrict_shared_input_and_output_to_their_views() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (() => {
          const mem=new WebAssembly.Memory({initial:1,maximum:2,shared:true});
          const all=new Uint8Array(mem.buffer);all.fill(42,1019,1032);
          const view=new Uint8Array(mem.buffer,1020,8), source="abc🍵z";
          const r=new TextEncoder().encodeInto(source,view);
          const dec=new TextDecoder("utf-8",{fatal:true});
          const bytes=new SharedArrayBuffer(1);
          new Uint8Array(bytes)[0]=65;
          const decoded=dec.decode(new DataView(mem.buffer,1020,8));
          const one=dec.decode(view.subarray(0,5),{stream:true}),two=dec.decode(view.subarray(5));
          const attrs=Object.getOwnPropertyDescriptor(self,"TextEncoderStream");
          return [r.read,r.written,all[1019],all[1028],decoded,one,two,dec.decode(bytes),
           typeof attrs.value,attrs.writable,attrs.enumerable,
           Object.getOwnPropertyDescriptor(TextDecoderStream.prototype,"fatal").enumerable];
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            6, 8, 42, 42, "abc🍵z", "abc", "🍵z", "A", "function", true, false, true
        ])
    );
}

#[test]
fn wasm_callbacks_resume_after_reentry_and_keep_thrown_values() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (() => {
          const bytes=Uint8Array.of(0,97,115,109,1,0,0,0,1,6,1,96,1,127,1,127,
            2,7,1,1,101,1,120,0,0,3,2,1,0,7,5,1,1,102,0,1,
            10,11,1,9,0,32,0,16,0,65,3,106,11);
          const m=new WebAssembly.Module(bytes),seen=[],token=new RangeError("author");
          let api=new WebAssembly.Instance(m,{e:{x(n){
            seen.push(n);
            if(n<0) throw token;
            return n===0 ? 1 : api.exports.f(n-1)+1;
          }}});
          const result=[api.exports.f(2),seen];
          try{api.exports.f(-1)}catch(e){result.push(e===token)}
          result.push(api.exports.f(0));
          try{new WebAssembly.Instance(m,{e:{x:3}})}catch(e){result.push(e instanceof WebAssembly.LinkError)}
          try{new WebAssembly.Instance(m,{get e(){throw token}})}catch(e){result.push(e===token)}
          return result;
        })()
    "###,
    ]);
    assert_eq!(result, json!([12, [2, 1, 0, -1, 0], true, 4, true, true]));
}

#[test]
fn wasm_numeric_global_imports_and_exports_retain_live_state() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (() => {
          const bytes=Uint8Array.of(0,97,115,109,1,0,0,0,1,5,1,96,0,1,127,
            2,8,1,1,101,1,103,3,127,0,3,2,1,0,6,6,1,127,1,65,4,11,
            7,9,2,1,102,0,0,1,103,3,1,10,9,1,7,0,35,0,35,1,106,11);
          const m=new WebAssembly.Module(bytes);
          const {f,g}=new WebAssembly.Instance(m,{e:{g:new WebAssembly.Global({value:"i32"},5)}}).exports;
          const out=[f(),g.value,g instanceof WebAssembly.Global,g.type()];
          g.value=8.5;out.push(f(),g.valueOf());
          const other=new WebAssembly.Instance(m,{e:{g:11}}).exports;
          out.push(other.f(),g.value);
          return out;
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([9,4,true,{"mutable":true,"value":"i32"},13,8,15,8])
    );
}

#[test]
fn wasm_preserves_lookup_and_validation_for_unused_reference_signatures() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (() => {
          const bytes=Uint8Array.of(0,97,115,109,1,0,0,0,
              1,9,2,96,1,110,0,96,0,1,127,2,7,1,1,101,1,120,0,0,
              3,2,1,1,7,5,1,1,102,0,1,10,6,1,4,0,65,42,11);
          const m=new WebAssembly.Module(bytes),seen=[];
          const result=new WebAssembly.Instance(m,{e:{get x(){seen.push("get");return v=>seen.push(v)}}});
          const out=[WebAssembly.validate(bytes),result.exports.f(),seen,WebAssembly.Module.imports(m)];
          try{new WebAssembly.Instance(m,{e:{x:25}})}catch(e){out.push(e instanceof WebAssembly.LinkError)}
          const invalid=bytes.slice();invalid[invalid.length-3]=0x42;
          out.push(WebAssembly.validate(invalid));
          try{new WebAssembly.Module(invalid)}catch(e){out.push(e instanceof WebAssembly.CompileError)}
          return out;
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([true,42,["get"],[{"name":"x","module":"e","kind":"function"}],true,false,true])
    );
}

#[test]
fn wasm_distinguishes_stack_exhaustion_from_guest_runtime_traps() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (() => {
          const prefix=[0,97,115,109,1,0,0,0,1,4,1,96,0,0,3,2,1,0,7,5,1,1,102,0,0];
          const results=[];
          for (const body of [[10,6,1,4,0,16,0,11],[10,5,1,3,0,0,11]]) {
            const m=new WebAssembly.Module(Uint8Array.from([...prefix,...body]));
            try{new WebAssembly.Instance(m).exports.f()}catch(e){results.push([e instanceof RangeError,e instanceof WebAssembly.RuntimeError])}
          }
          return results;
        })()
    "###,
    ]);
    assert_eq!(result, json!([[true, false], [false, true]]));
}

#[test]
fn wasm_exports_and_imports_share_memory_across_calls_growth_and_data_segments() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (() => {
          function sec(id,...body){return [id,body.length,...body]}
          function body(...b){return [b.length+2,0,...b,11]}
          function make(imported) {
            const header=[0,97,115,109,1,0,0,0];
            const types=sec(1,3,96,0,1,127,96,1,127,0,96,1,127,1,127);
            const funcs=sec(3,3,0,1,2);
            const imports=imported ? sec(2,1,1,101,1,109,2,1,1,3) : [];
            const memory=imported ? [] : sec(5,1,1,1,3);
            const exports=sec(7,4,1,109,2,0,1,114,0,0,1,119,0,1,1,103,0,2);
            const code=sec(10,3,...body(65,0,45,0,0),...body(65,0,32,0,58,0,0),...body(32,0,64,0));
            const data=imported ? [] : sec(11,1,0,65,0,11,1,11);
            return new WebAssembly.Module(Uint8Array.from([...header,...types,...imports,...funcs,...memory,...exports,...code,...data]));
          }
          const one=new WebAssembly.Instance(make(false)).exports;
          const mem=one.m,first=mem.buffer,bytes=new Uint8Array(first);
          const two=new WebAssembly.Instance(make(true),{e:{m:mem}}).exports;
          const out=[mem instanceof WebAssembly.Memory,mem===two.m,bytes[0],one.r(),two.r()];
          bytes[0]=3;out.push(two.r());two.w(22);out.push(one.r(),bytes[0]);
          out.push(one.g(1),first.detached,mem.buffer.byteLength,two.r());
          const dynamic=mem.toResizableBuffer();
          out.push(mem.grow(1),dynamic===mem.buffer,two.g(1),two.r(),one.r());
          try{new WebAssembly.Instance(make(true),{e:{m:new WebAssembly.Memory({initial:0})}})}
          catch(e){out.push(e instanceof WebAssembly.LinkError)}
          return out;
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            true, true, 11, 11, 11, 3, 22, 22, 1, true, 131072, 22, 2, true, -1, 22, 22, true
        ])
    );
}

#[test]
fn wasm_host_callbacks_observe_partial_memory_writes_and_can_replace_them() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (() => {
          const bytes=Uint8Array.of(0,97,115,109,1,0,0,0,1,8,2,96,0,0,96,0,1,127,
            2,7,1,1,101,1,120,0,0,3,2,1,1,5,4,1,1,1,2,7,9,2,1,109,2,0,1,102,0,1,
            10,18,1,16,0,65,0,65,19,58,0,0,16,0,65,0,45,0,0,11);
          const mod=new WebAssembly.Module(bytes);
          const seen=[];
          const api=new WebAssembly.Instance(mod,{e:{x(){
            const a=new Uint8Array(api.exports.m.buffer);
            seen.push(a[0]);a[0]=54;
          }}});
          return [api.exports.f(),seen,new Uint8Array(api.exports.m.buffer)[0]];
        })()
    "###,
    ]);
    assert_eq!(result, json!([54, [19], 54]));
}

#[test]
fn wasm_to_wasm_calls_preserve_float_bits_and_reject_type_mismatches() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (() => {
          const header=[0,97,115,109,1,0,0,0];
          const source=Uint8Array.of(...header,1,5,1,96,0,1,125,3,2,1,0,7,5,1,1,102,0,0,
            10,9,1,7,0,67,69,35,161,127,11);
          const reader=Uint8Array.of(...header,1,9,2,96,0,1,125,96,0,1,127,
            2,7,1,1,101,1,102,0,0,3,2,1,1,7,5,1,1,114,0,1,10,7,1,5,0,16,0,188,11);
          const first=new WebAssembly.Instance(new WebAssembly.Module(source));
          const m=new WebAssembly.Module(reader);
          const second=new WebAssembly.Instance(m,{e:first.exports});
          let rejected=false;
          try{new WebAssembly.Instance(m,{e:{f:second.exports.r}})}catch(e){rejected=e instanceof WebAssembly.LinkError}
          return [second.exports.r(),rejected,Number.isNaN(first.exports.f())];
        })()
    "###,
    ]);
    assert_eq!(result, json!([2141266757, true, true]));
}

#[test]
fn locale_info_uses_preferences_region_overrides_and_fresh_arrays() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (() => {
          const gb=new Intl.Locale("en-GB");
          const us=new Intl.Locale("en-US"), fr=new Intl.Locale("fr-CA");
          const thai=new Intl.Locale("th-TH"), de=new Intl.Locale("de");
          const fw=new Intl.Locale("en-GB-u-fw-thu",{firstDayOfWeek:0,hourCycle:"h24"});
          const x=gb.getWeekInfo(); x.weekend.length=0;
          return [gb.getWeekInfo(),us.getWeekInfo().firstDay,fr.getHourCycles(),gb.getHourCycles(),
            new Intl.Locale("en-GB-u-rg-uszzzz").getHourCycles(),fw.firstDayOfWeek,fw.getWeekInfo().firstDay,
            fw.hourCycle,fw.getHourCycles(),thai.getCalendars().includes("buddhist"),
            de.getCollations().includes("phonebk"),us.getTimeZones().includes("America/New_York"),
            gb.getTimeZones().includes("Europe/London"),de.getTimeZones()===undefined,
            new Intl.Locale("en-u-nu-arab").getNumberingSystems(),
            new Intl.Locale("ar").getTextInfo().direction,
            new Intl.Locale("ar-Latn").getTextInfo().direction,
            new Intl.Locale("en-Brai").getTextInfo().direction===undefined];
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([{"firstDay":1,"weekend":[6,7]},7,["h23"],["h23"],["h12"],"sun",7,"h24",["h24"],true,true,true,true,true,["arab"],"rtl","ltr",true])
    );
}

#[test]
fn locale_info_observes_option_order_calendar_aliases_and_receiver_checks() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (() => {
          const calls=[];
          const obj=new Intl.Locale("und",{get collation(){calls.push("co")},get firstDayOfWeek(){calls.push("fw");return "FRI"},
            get hourCycle(){calls.push("hc");return "h24"}});
          const result=[calls,obj.firstDayOfWeek,obj.hourCycle,new Intl.Locale("und").maximize().baseName,
             new Intl.Locale("en-u-ca-islamicc").calendar,
             new Intl.Locale("en",{calendar:"ethiopic-amete-alem"}).calendar];
          try{new Intl.Locale("en",{firstDayOfWeek:8})}catch(e){result.push(e.name)}
          try{Intl.Locale.prototype.getTimeZones.call({region:"US"})}catch(e){result.push(e.name)}
          return result;
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            ["co", "fw", "hc"],
            "fri",
            "h24",
            "en-Latn-US",
            "islamic-civil",
            "ethioaa",
            "RangeError",
            "TypeError"
        ])
    );
}

#[test]
fn locale_retains_long_primary_languages_and_reports_numbering_preferences() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (() => {
         const l=new Intl.Locale("ABCdefgh-Latn-CA-u-nu-arab");
         const other=new Intl.Locale(l,{language:"EXAMPLE"});
         const out=[l.language,l.baseName,l.toString(),other.toString(),l.getTextInfo().direction,
             new Intl.Locale("abcdefgh").maximize().script===undefined,
             new Intl.Locale("abcdefgh").getTextInfo().direction===undefined,
             Intl.getCanonicalLocales([l,"abcdefgh-Latn-CA-u-nu-arab","ABCDEF"]),
             new Intl.Locale("hi").getNumberingSystems(),new Intl.Locale("ar").getNumberingSystems(),
             new Intl.Locale("ar-SA").getNumberingSystems()];
         try{new Intl.Locale("xxxx")}catch(e){out.push(e.name)}
         return out;
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            "abcdefgh",
            "abcdefgh-Latn-CA",
            "abcdefgh-Latn-CA-u-nu-arab",
            "example-Latn-CA-u-nu-arab",
            "ltr",
            true,
            true,
            ["abcdefgh-Latn-CA-u-nu-arab", "abcdef"],
            ["latn", "deva"],
            ["latn", "arab"],
            ["arab"],
            "RangeError"
        ])
    );
}

#[test]
fn display_names_use_language_region_script_and_localized_field_data() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (() => {
         const of=(type,code,language="en",options={})=>new Intl.DisplayNames(language,{type,...options}).of(code);
         const region=of("region","us");
         const dateName=of("dateTimeField","month","fr");
         const currency=of("currency","usd");
         const calendar=of("calendar","gregory");
         const names=new Intl.DisplayNames("de",{type:"language",languageDisplay:"standard"});
         return [region,of("script","latn"),of("language","fr"),dateName,currency,calendar,
          of("calendar","islamicc")===of("calendar","islamic-civil"),
          of("calendar","nonknown"),of("currency","ZZA","en",{fallback:"none"})===undefined,
          Object.keys(names.resolvedOptions()),names.resolvedOptions().languageDisplay,names.of("en-US").includes("Englisch")];
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            "United States",
            "Latin",
            "French",
            "mois",
            "US Dollar",
            "Gregorian Calendar",
            true,
            "nonknown",
            true,
            ["locale", "style", "type", "fallback", "languageDisplay"],
            "standard",
            true
        ])
    );
}

#[test]
fn display_names_validate_before_fallback_and_observe_option_order() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (() => {
         const seen=[];
         const opts=new Proxy({type:"region"},{get(o,key){seen.push(String(key));return o[key]}});
         const d=new Intl.DisplayNames("en",opts);
         const result=[seen,d.resolvedOptions().languageDisplay===undefined];
         for(const f of [
           ()=>new Intl.DisplayNames("en",{}),
           ()=>new Intl.DisplayNames("en",{type:"language"}).of("en-US-u-ca-gregory"),
           ()=>d.of("USA"),()=>new Intl.DisplayNames("en",{type:"script"}).of("abc"),
           ()=>new Intl.DisplayNames("fr",{type:"currency"}).of("US1"),
           ()=>new Intl.DisplayNames("es",{type:"dateTimeField"}).of("dow"),
           ()=>Intl.DisplayNames.prototype.of.call({},"US")
         ]){
           try{f();result.push(false)}catch(e){result.push(e.name)}
         }
         return result;
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            [
                "localeMatcher",
                "style",
                "type",
                "fallback",
                "languageDisplay"
            ],
            true,
            "TypeError",
            "RangeError",
            "RangeError",
            "RangeError",
            "RangeError",
            "RangeError",
            "TypeError"
        ])
    );
}

#[test]
fn supported_values_match_currency_names_and_canonical_unicode_extensions() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (() => {
         const c=Intl.supportedValuesOf("currency"), tz=Intl.supportedValuesOf("timeZone");
         const names=new Intl.DisplayNames("en",{type:"currency",fallback:"none"});
         return [c.length>200,c.includes("ADP"),typeof names.of("ADP"),tz.includes("Etc/GMT-1"),tz.includes("Etc/GMT+12"),
           Intl.getCanonicalLocales(["de-u-ks-primary","zh-u-tz-cnckg","en-u-ms-imperial","und-t-m0-names"])];
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            true,
            true,
            "string",
            true,
            true,
            [
                "de-u-ks-level1",
                "zh-u-tz-cnsha",
                "en-u-ms-uksystem",
                "und-t-m0-prprname"
            ]
        ])
    );
}

#[test]
fn stream_compression_decodes_across_views_split_inputs_and_empty_chunks() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (async()=>{
         async function pipe(stream, chunks) {
           const reader=stream.readable.getReader(),writer=stream.writable.getWriter();
           const reading=(async()=>{
             const parts=[];let size=0;
             for (;;) {
               const {value,done}=await reader.read();if(done)break;
               if(!(value instanceof Uint8Array))throw Error("not a byte view");
               parts.push(value);size+=value.length;
             }
             const out=new Uint8Array(size);let offset=0;
             for(const value of parts){out.set(value,offset);offset+=value.length}
             return out;
           })();
           for (const chunk of chunks) await writer.write(chunk);
           await writer.close();
           return reading;
         }
         const results=[];
         const text="split € and 🐈 ".repeat(40);
         const bytes=new TextEncoder().encode(text);
         for(const f of ["deflate","deflate-raw","gzip","brotli"]){
           const encoded=await pipe(new CompressionStream(f),[new Uint8Array(0),bytes.subarray(0,9),new DataView(bytes.buffer,9)]);
           const decoded=await pipe(new DecompressionStream(f),[encoded.slice(0,1).buffer,encoded.subarray(1,4),encoded.subarray(4)]);
           results.push([encoded.length>0&&encoded.length<bytes.length,new TextDecoder().decode(decoded)===text]);
         }
         return results;
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([[true, true], [true, true], [true, true], [true, true]])
    );
}

#[test]
fn compression_rejects_corruption_and_extra_members_after_delivering_valid_prefix() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (async()=>{
         const compressed=Uint8Array.fromHex("789ccb48cdc9c90700062c0215");
         async function unpack(bytes){
           const stream=new DecompressionStream("deflate");
           const writer=stream.writable.getWriter(), reader=stream.readable.getReader();
           let value="";
           const output=(async()=>{
             try{for(;;){
               const {done,value:part}=await reader.read();if(done)return [value,"ok"];
               value+=new TextDecoder().decode(part);
             }}catch(e){return [value,e.name]}
           })();
           try{await writer.write(bytes);await writer.close()}catch(e){}
           return await output;
         }
         const ok=await unpack(compressed);
         const extra=await unpack(Uint8Array.of(...compressed,1));
         const short=await unpack(compressed.subarray(0,9));
         const bad=compressed.slice();bad[bad.length-1]^=1;
         const corrupt=await unpack(bad);
         const type=[];
         for(const f of [()=>new DecompressionStream("GZIP"),()=>new CompressionStream(),()=>CompressionStream("gzip"),
                         ()=>Object.getOwnPropertyDescriptor(CompressionStream.prototype,"readable").get.call(new DecompressionStream("gzip"))]){
           try{f();type.push(false)}catch(e){type.push(e.name)}
         }
         return [ok,extra,short[1],corrupt[1],type];
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            ["hello", "ok"],
            ["hello", "TypeError"],
            "TypeError",
            "TypeError",
            ["TypeError", "TypeError", "TypeError", "TypeError"]
        ])
    );
}

#[test]
fn transferred_decoder_chunks_do_not_emit_spurious_text() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (async()=>{
         const b=new ArrayBuffer(3),view=new Uint8Array(b,1,1);
         b.transfer();
         const d=new TextDecoderStream();
         const writer=d.writable.getWriter(), reader=d.readable.getReader();
         const pending=reader.read();
         await writer.write(view);await writer.write(b);
         await writer.write(Uint8Array.of(90));await writer.close();
         const result=await pending;
         return [result.value,(await reader.read()).done,new TextDecoder().decode(view)];
        })()
    "###,
    ]);
    assert_eq!(result, json!(["Z", true, ""]));
}

#[test]
fn number_format_nonfinite_inputs_use_locale_parts_and_observe_conversion_once() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (() => {
         const nf=new Intl.NumberFormat("en-US",{signDisplay:"always"});
         const calls=[];
         const n={[Symbol.toPrimitive](hint){calls.push(hint);return "not a number"}};
         return [nf.format(n),calls,nf.format(-Infinity),nf.format(Infinity),nf.format(-0),nf.format(0),
           nf.formatToParts(-Infinity),new Intl.NumberFormat("en").format("987654321987654321"),
           new Intl.NumberFormat("en",{style:"percent"}).format(.252),
           new Intl.NumberFormat("de").format(NaN),Infinity.toLocaleString("de")];
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!(["+NaN",["number"],"-∞","+∞","-0","+0",[{"type":"minusSign","value":"-"},{"type":"infinity","value":"∞"}],"987,654,321,987,654,321","25%","NaN","∞"])
    );
}

#[test]
fn scientific_engineering_and_percent_parts_reassemble_the_formatted_value() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (() => {
         const sci=new Intl.NumberFormat("en",{notation:"scientific"});
         const eng=new Intl.NumberFormat("en",{notation:"engineering"});
         const huge=new Intl.NumberFormat("de",{notation:"scientific",maximumFractionDigits:2});
         const pct=new Intl.NumberFormat("tr",{style:"percent"});
         const a=eng.formatToParts(.000345);
         return [sci.format(.000345),eng.format(.000345),sci.format(0),eng.format(45678),
          huge.format(9.99999),a.map(x=>x.type),a.map(x=>x.value).join(""),pct.format(.5),
          pct.formatToParts(.5).map(p=>p.type),123n.toLocaleString('en',{style:'percent'})];
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            "3.45E-4",
            "345E-6",
            "0E0",
            "45.678E3",
            "1E1",
            [
                "integer",
                "exponentSeparator",
                "exponentMinusSign",
                "exponentInteger"
            ],
            "345E-6",
            "%50",
            ["percentSign", "integer"],
            "12,300%"
        ])
    );
}

#[test]
fn localized_number_ranges_preserve_precision_and_mark_sources() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (() => {
         const nf=new Intl.NumberFormat("en-US",{style:"currency",currency:"USD",maximumFractionDigits:0});
         const dec=new Intl.NumberFormat("en");
         const errors=[];
         for(const args of [[undefined,2],[2,NaN],[2,"a"]]){
            try{dec.formatRange(...args)}catch(e){errors.push(e.name)}
         }
         return [nf.format(3.1),nf.formatRange(3,5),nf.formatRange(2.9,3.1),
           nf.formatRangeToParts(3,5).map(x=>x.source),
           nf.formatRangeToParts(1,1).map(x=>x.type),
           dec.formatRange("987654321987654321","987654321987654322"),errors];
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            "$3",
            "$3 – $5",
            "~$3",
            ["startRange", "startRange", "shared", "endRange", "endRange"],
            ["approximatelySign", "currency", "integer"],
            "987,654,321,987,654,321–987,654,321,987,654,322",
            ["TypeError", "RangeError", "RangeError"]
        ])
    );
}

#[test]
fn legacy_format_receivers_survive_reentrant_native_calls_without_affecting_construction() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (() => {
         const out=[];
         for(const C of [Intl.NumberFormat,Intl.DateTimeFormat]){
           const x=Object.create(C.prototype), y=Object.create(C.prototype);
           const opts={get localeMatcher(){C.call(y,"en");try{C.call(y,"en")}catch(e){} return "lookup"}};
           const own=C.call(x,"en",opts);
           const symbol=Object.getOwnPropertySymbols(x)[0];
           const desc=Object.getOwnPropertyDescriptor(x,symbol);
           out.push([x===own,x.resolvedOptions().locale,typeof x.format,symbol.description,
                     desc.enumerable,desc.configurable,desc.writable,desc.value instanceof C,
                     new C("en")!==x, Object.getOwnPropertySymbols(y).length]);
         }
         return out;
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            [
                true,
                "en",
                "function",
                "IntlLegacyConstructedSymbol",
                false,
                false,
                false,
                true,
                true,
                1
            ],
            [
                true,
                "en",
                "function",
                "IntlLegacyConstructedSymbol",
                false,
                false,
                false,
                true,
                true,
                1
            ]
        ])
    );
}

#[test]
fn decimal_rounding_increment_keeps_its_power_of_ten() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (()=>[1,2,5,10,20,25,50,100,200,250,500,1000,2000,2500,5000].map(roundingIncrement =>
            new Intl.NumberFormat("en",{maximumFractionDigits:0,roundingIncrement}).resolvedOptions().roundingIncrement))()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            1, 2, 5, 10, 20, 25, 50, 100, 200, 250, 500, 1000, 2000, 2500, 5000
        ])
    );
}

#[test]
fn significant_rounding_recomputes_the_decimal_exponent_after_carry() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (() => {
         const nf=new Intl.NumberFormat("en",{useGrouping:false,minimumSignificantDigits:3,maximumSignificantDigits:3});
         return [.0009999,.09999,.9999,9.999,99.99,999.9,999999.9,9.994].map(nf.format);
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            "0.00100", "0.100", "1.00", "10.0", "100", "1000", "1000000", "9.99"
        ])
    );
}

#[test]
fn accounting_delimiters_and_compact_abbreviations_are_distinct_parts() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (() => {
         const nf=new Intl.NumberFormat("en-US",{style:"currency",currency:"USD",currencySign:"accounting"});
         const compact=new Intl.NumberFormat("de-DE",{notation:"compact"});
         return [nf.formatToParts(-3).map(x=>x.type),nf.format(-3),compact.formatToParts(987654321).map(x=>x.type)];
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            [
                "literal", "currency", "integer", "decimal", "fraction", "literal"
            ],
            "($3.00)",
            ["integer", "literal", "compact"]
        ])
    );
}

#[test]
fn navigation_history_entry_identity_state_and_disposal_follow_native_history() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (()=> {
          const n=navigation,start=n.currentEntry,events=[];
          n.onnavigate=e=>events.push([e.navigationType,e.canIntercept,e.hashChange,e.isTrusted]);
          n.oncurrententrychange=e=>events.push([e.navigationType,e.from.index,n.currentEntry.index]);
          start.ondispose=()=>events.push("dispose");
          const state={nested:{v:3}};
          n.updateCurrentEntry({state});
          state.nested.v=4;
          const first=start.getState();first.nested.v=5;
          const value=start.getState().nested.v;
          history.replaceState({k:1},"","#r");
          const r=n.currentEntry;
          history.pushState({k:2},"","#p");
          const p=n.currentEntry;
          return [n instanceof Navigation,p instanceof NavigationHistoryEntry,value,
            start.key===r.key,start.id!==r.id,r.key!==p.key,start.index,n.entries()[1]===p,n.canGoBack,n.canGoForward,
            history.state.k,p.getState()===undefined,p.url===location.href,events];
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            true,
            true,
            3,
            true,
            true,
            true,
            -1,
            true,
            true,
            false,
            2,
            true,
            true,
            [
                [null, 0, 0],
                ["replace", true, false, true],
                ["replace", -1, 0],
                "dispose",
                ["push", true, false, true],
                ["push", 0, 1]
            ]
        ])
    );
}

#[test]
fn navigation_interception_commits_state_and_waits_for_handlers() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (async()=>{
         const first=navigation.currentEntry, log=[],info={a:1};
         const hold=Promise.withResolvers();
         navigation.onnavigate=e=>{
           log.push(e.info===info,e.destination.getState().v,e.destination.sameDocument,e.hashChange);
           e.intercept({handler:()=>{log.push("run");return hold.promise}});
         };
         navigation.oncurrententrychange=e=>log.push(e.from===first);
         navigation.onnavigatesuccess=()=>log.push("success");
         const result=navigation.navigate("#one",{state:{v:5},info});
         const next=await result.committed;
         log.push(next.index,navigation.transition.from===first,location.hash,next.getState().v);
         hold.resolve();
         log.push((await result.finished)===next,navigation.transition===null);
         return log;
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            true, 5, true, true, true, "run", 1, true, "#one", 5, "success", true, true
        ])
    );
}

#[test]
fn navigation_cancellation_and_traversal_preserve_cursor_and_state() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (async()=>{
         const n=navigation,a=n.currentEntry;
         const b=await n.navigate("#b",{state:2}).finished;
         const log=[];
         n.onnavigate=e=>{if(e.info===5){e.signal.onabort=()=>log.push("aborted");e.preventDefault()}};
         const canceled=n.navigate("#not",{info:5});
         for(const p of [canceled.committed,canceled.finished]){
          try{await p}catch(e){log.push(e.name)}
         }
         log.push(n.currentEntry===b,location.hash);
         const result=await n.back().finished;
         log.push(result===a,n.canGoForward,n.canGoBack);
         const again=await n.traverseTo(b.key).finished;
         log.push(again===b,again.getState(),location.hash);
         return log;
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            "aborted",
            "AbortError",
            "AbortError",
            true,
            "#b",
            true,
            true,
            false,
            true,
            2,
            "#b"
        ])
    );
}

#[test]
fn navigation_precommit_redirects_and_rejections_do_not_commit_stale_entries() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (async()=>{
         const n=navigation,before=n.currentEntry;
         n.onnavigate=e=>e.intercept({precommitHandler(controller){
           if(e.info===1)throw new Error("blocked");
           controller.redirect("#redirected",{state:3});
         }});
         const cancelled=n.navigate("#blocked",{info:1});
         let reason;
         try{await cancelled.finished}catch(e){reason=e.message}
         const same=before===n.currentEntry;
         const result=await n.navigate("#old",{info:2}).finished;
         return [reason,same,location.hash,result.getState(),n.entries().length];
        })()
    "###,
    ]);
    assert_eq!(result, json!(["blocked", true, "#redirected", 3, 2]));
}

#[test]
fn canceled_traversal_leaves_the_joint_cursor_and_entry_snapshot_unchanged() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (async()=>{
         const n=navigation;
         const a=n.currentEntry;
         const b=await n.navigate("#b",{state:"b"}).finished;
         const c=await n.navigate("#c",{state:"c"}).finished;
         let destination;
         n.onnavigate=e=>{destination=e.destination;e.preventDefault()};
         let error;
         try{await n.back().finished}catch(e){error=e.name}
         const out=[n.currentEntry===c,error,destination.key===b.key,destination.index];
         n.onnavigate=null;
         const back=await n.back().finished;
         out.push(back===b,location.hash,back.getState());
         await n.navigate("#other",{history:"replace"}).finished;
         out.push(destination.index,(await n.back().finished)===a);
         return out;
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([true, "AbortError", true, 1, true, "#b", "b", -1, true])
    );
}

#[test]
fn navigation_native_fragment_state_reload_and_link_source_are_observable() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (async()=>{
         const n=navigation;
         const a=document.createElement("a");
         a.href="#section";document.body.append(a);
         n.updateCurrentEntry({state:{q:5}});
         const out=[];
         n.onnavigate=e=>{
          out.push([e.navigationType,e.destination.getState()?.q,e.sourceElement===a,e.hashChange]);
          if(e.navigationType==="reload") e.intercept();
         };
         n.oncurrententrychange=e=>out.push(e.navigationType);
         a.click();
         await Promise.resolve();
         out.push(n.currentEntry.getState().q);
         location.reload();
         await Promise.resolve();
         out.push(n.currentEntry.index);
         return out;
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            ["push", 5, true, true],
            "push",
            5,
            ["reload", 5, false, false],
            "reload",
            1
        ])
    );
}

#[test]
fn peer_history_results_and_promises_use_the_frame_prototypes() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body><iframe srcdoc="<script>window.base={answer:42};window.custom=Object.create(base);window.bare=Object.create(null)</script>"></iframe>"###,
        "--script",
        r###"
        (() => {
         const w=document.querySelector("iframe").contentWindow,n=w.navigation;
         const obj=n.back();
         const custom=w.custom;
         return [Object.getPrototypeOf(obj)===w.Object.prototype,
           obj.committed instanceof w.Promise,obj.finished instanceof w.Promise,
           n.currentEntry instanceof w.NavigationHistoryEntry,n instanceof w.Navigation,
           Object.getPrototypeOf(custom)===w.base, Object.getPrototypeOf(w.bare)===null];
        })()
    "###,
    ]);
    assert_eq!(result, json!([true, true, true, true, true, true, true]));
}

#[test]
fn scheduler_priorities_delay_and_yield_keep_ready_tasks_in_order() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (async()=>{
         const log=[];
         const c=new TaskController({priority:"background"});
         const t=scheduler.postTask(async()=>{
           log.push(1);
           await scheduler.yield();log.push(2);
           await scheduler.yield();log.push(3);
         },{signal:c.signal});
         const normal=scheduler.postTask(()=>{log.push(5);return 8});
         const high=scheduler.postTask(()=>log.push(4),{priority:"user-blocking"});
         const low=scheduler.postTask(()=>log.push(6),{priority:"background"});
         c.setPriority("user-blocking");
         await Promise.all([t,normal,high,low]);
         const start=performance.now();
         await scheduler.postTask(()=>log.push(7),{delay:8});
         return [log,await normal,performance.now()-start>=8, c.signal instanceof TaskSignal,
           c.signal instanceof AbortSignal,c instanceof AbortController];
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([[1, 2, 3, 4, 5, 6, 7], 8, true, true, true, true])
    );
}

#[test]
fn scheduler_priority_propagation_and_abort_preserve_identity_and_reentrant_errors() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (async()=>{
         const c=new TaskController(),other=new AbortController(),log=[];
         const derived=TaskSignal.any([other.signal],{priority:c.signal});
         c.signal.onprioritychange=e=>{
           log.push([e.previousPriority,c.signal.priority,e.isTrusted]);
           try{c.setPriority("user-visible")}catch(e){log.push(e.name)}
         };
         derived.addEventListener("prioritychange",e=>log.push([e.previousPriority,e.target===derived]));
         c.setPriority("background");c.setPriority("background");
         const sentinel={id:4};
         const task=scheduler.postTask(()=>log.push("canceled"),{signal:derived});
         other.abort(sentinel);
         try{await task}catch(e){log.push(e===sentinel)}
         try{await scheduler.postTask(()=>{throw sentinel})}catch(e){log.push(e===sentinel)}
         const d=new TaskController();
         try{await scheduler.postTask(()=>d.abort(sentinel),{signal:d.signal})}catch(e){log.push(e===sentinel)}
         return [log,derived.priority,c.signal.aborted,derived.aborted];
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            [
                ["user-visible", "background", true],
                "NotAllowedError",
                ["user-visible", true],
                true,
                true,
                true
            ],
            "background",
            false,
            true
        ])
    );
}

#[test]
fn web_locks_share_readers_and_queue_writers_before_later_readers() {
    let result = json(&[
        "eval",
        "https://demo.test/",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (async()=>{
         const manager=navigator.locks,start=Promise.withResolvers(),release=Promise.withResolvers(),order=[];
         const first=manager.request("resource",{mode:"shared"},lock=>{
           order.push([lock.name,lock.mode,lock instanceof Lock]);start.resolve();return release.promise
         });
         const other=manager.request("resource",{mode:"shared"},()=>{order.push("read")});
         const writer=manager.request("resource",()=>{order.push("write");return 41});
         const after=manager.request("resource",{mode:"shared"},()=>order.push("last"));
         await Promise.all([start.promise,other]);
         const before=await manager.query();
         const none=await manager.request("resource",{ifAvailable:true},lock=>lock===null);
         release.resolve();
         const answer=await writer;
         await Promise.all([first,after]);
         return [manager===navigator.locks,manager instanceof LockManager,
            before.held.length,before.pending.map(t=>t.mode),before.held[0].clientId===before.pending[0].clientId,
            none,answer,order,(await manager.query()).held.length];
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            true,
            true,
            1,
            ["exclusive", "shared"],
            true,
            true,
            41,
            [["resource", "shared", true], "read", "write", "last"],
            0
        ])
    );
}

#[test]
fn web_locks_release_on_rejection_steal_and_abort_remove_only_their_ticket() {
    let result = json(&[
        "eval",
        "https://demo.test/",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (async()=>{
         const locks=navigator.locks,start=Promise.withResolvers(),held=Promise.withResolvers(),log=[];
         const owner=locks.request("db",()=>{start.resolve();return held.promise});
         await start.promise;
         const c=new AbortController(),stop={};
         const blocked=locks.request("db",{signal:c.signal},()=>log.push("unexpected"));
         c.abort(stop);
         try{await blocked}catch(e){log.push(e===stop)}
         const replacement=locks.request("db",{steal:true},()=>log.push("replacement"));
         try{await owner}catch(e){log.push(e.name)}
         await replacement;
         held.resolve("late");
         try{await locks.request("db",()=>{throw stop})}catch(e){log.push(e===stop)}
         log.push(await locks.request("db",()=>"again"));
         for(const args of [["-reserved",{}],["db",{mode:"shared",steal:true}],["db",{signal:c.signal,ifAvailable:true}]]){
           try{await locks.request(...args,()=>1)}catch(e){log.push(e.name)}
         }
         const status=await locks.query();
         return [log.includes("replacement"),log.includes("AbortError"),log.filter(x=>x===true).length,
           log.includes("unexpected"),log.includes("again"),log.filter(x=>x==="NotSupportedError").length,
           status.held.length,status.pending.length];
        })()
    "###,
    ]);
    assert_eq!(result, json!([true, true, 2, false, true, 3, 0, 0]));
}

#[test]
fn web_locks_are_shared_with_same_origin_workers() {
    let result = json(&[
        "eval",
        "https://demo.test/",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (async()=>{
         const url=URL.createObjectURL(new Blob(['onmessage=()=>navigator.locks.request("same",{ifAvailable:true},item=>postMessage(item===null))']));
         const worker=new Worker(url);
         const blocked=await navigator.locks.request("same",()=>new Promise(resolve=>{
           worker.onmessage=e=>resolve(e.data);worker.postMessage("query")
         }));
         worker.terminate();URL.revokeObjectURL(url);
         return [blocked,(await navigator.locks.query()).held.length];
        })()
    "###,
    ]);
    assert_eq!(result, json!([true, 0]));
}

#[test]
fn cookie_store_tracks_document_changes_and_separates_expired_entries() {
    let result = json(&[
        "eval",
        "https://demo.test/folder/test",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (async()=>{
         const log=[];
         const check=Promise.withResolvers();
         cookieStore.onchange=e=>{
           log.push([e instanceof CookieChangeEvent,e.isTrusted,e.changed.map(x=>x.name),e.deleted.map(x=>x.name)]);
           if(log.length===3)check.resolve();
         };
         await cookieStore.set({name:"mode",value:"dark"});
         const value=await cookieStore.get("mode");
         value.value="modified snapshot";
         const original=await cookieStore.get({url:location.href,name:"mode"});
         document.cookie="color=blue; Path=/; Secure";
         const list=(await cookieStore.getAll()).map(x=>[x.name,x.value]);
         await cookieStore.delete("mode");
         await check.promise;
         return [cookieStore instanceof CookieStore,original.value,list,await cookieStore.get("mode"),log];
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            true,
            "dark",
            [["mode", "dark"], ["color", "blue"]],
            null,
            [
                [true, true, ["mode"], []],
                [true, true, ["color"], []],
                [true, true, [], ["mode"]]
            ]
        ])
    );
}

#[test]
fn cookie_store_validates_cookie_scope_and_input_before_mutation() {
    let result = json(&[
        "eval",
        "https://demo.test/folder/test",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (async()=>{
         const errors=[];
         for(const op of [()=>cookieStore.set("a=b","c"),()=>cookieStore.set("x","value; extra"),
            ()=>cookieStore.set({name:"x",value:"a",path:"relative"}),
            ()=>cookieStore.set({name:"x",value:"b",domain:"other.test"}),
            ()=>cookieStore.getAll({url:"https://other.test/"}),
            ()=>cookieStore.get(),()=>cookieStore.set("test","x".repeat(4096)),
            ()=>cookieStore.set({name:"x",value:"b",domain:".demo.test"}),
            ()=>cookieStore.set({name:"x",value:"b",expires:1,maxAge:3})]){
            try{await op();errors.push("none")}catch(e){errors.push(e.name)}
         }
         return [errors,document.cookie];
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            [
                "TypeError",
                "TypeError",
                "TypeError",
                "TypeError",
                "TypeError",
                "TypeError",
                "TypeError",
                "TypeError",
                "TypeError"
            ],
            ""
        ])
    );
}

#[test]
fn idle_work_yields_to_timers_and_honors_cancellation() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        new Promise(resolve=>{
         const order=[];
         const lost=requestIdleCallback(()=>order.push("cancelled"));
         cancelIdleCallback(lost);
         requestIdleCallback(d=>{
           order.push(d instanceof IdleDeadline,d.didTimeout,d.timeRemaining()<=50);
           setTimeout(()=>order.push("timer2"),0);
           order.push(d.timeRemaining()===0);
           requestIdleCallback(()=>resolve(order));
         });
         setTimeout(()=>order.push("timer1"),0);
        })
    "###,
    ]);
    assert_eq!(result, json!(["timer1", true, false, true, true, "timer2"]));
}

#[test]
fn busy_script_forces_idle_timeout_once_with_no_remaining_budget() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        new Promise(resolve=>{
         const t=performance.now();
         requestIdleCallback(d=>resolve([d.didTimeout,d.timeRemaining(),performance.now()-t>=1]),{timeout:1});
         while(performance.now()-t<2){}
        })
    "###,
    ]);
    assert_eq!(result, json!([true, 0, true]));
}

#[test]
fn trusted_types_are_distinct_native_values_with_policy_arguments() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (()=>{
         const p=trustedTypes.createPolicy("sample",{createHTML:(x,y)=>x+y,createScript:()=>null,createScriptURL:s=>s});
         const html=p.createHTML("plain"," text");
         const script=p.createScript("unused");
         const url=p.createScriptURL("/asset.js");
         return [p.name,p instanceof TrustedTypePolicy,html instanceof TrustedHTML,
             String(html),JSON.stringify(html),trustedTypes.isHTML(html),trustedTypes.isScript(html),
             trustedTypes.isScript(script),String(script),trustedTypes.isScriptURL(url),
             trustedTypes.emptyHTML===trustedTypes.emptyHTML,trustedTypes.defaultPolicy,
             trustedTypes.getAttributeType("SCRIPT","src"),trustedTypes.getPropertyType("iframe","srcdoc")];
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            "sample",
            true,
            true,
            "plain text",
            "\"plain text\"",
            true,
            false,
            true,
            "",
            true,
            true,
            null,
            "TrustedScriptURL",
            "TrustedHTML"
        ])
    );
}

#[test]
fn trusted_types_enforce_document_policy_and_route_plain_input_to_default() {
    let result = json(&[
        "eval",
        "--html",
        r###"<!doctype html><head><meta http-equiv="Content-Security-Policy" content="trusted-types editor default; require-trusted-types-for 'script'"></head><body><div id="output"></div>"###,
        "--script",
        r###"
        (()=>{
         const el=document.getElementById("output");
         const errors=[];
         for(const attempt of [
            ()=>{el.innerHTML="raw"},
            ()=>trustedTypes.createPolicy("other"),
            ()=>{document.createElement("iframe").srcdoc="raw"},
            ()=>{document.createElement("script").src="/asset.js"}
         ])try{attempt();errors.push("miss")}catch(e){errors.push(e.name)}
         const editor=trustedTypes.createPolicy("editor",{createHTML:text=>"<b>"+text+"</b>"});
         el.innerHTML=editor.createHTML("approved");
         const first=el.innerHTML;
         let args;
         const d=trustedTypes.createPolicy("default",{createHTML:(s,type,sink)=>{args=[s,type,sink];return "approved text"}});
         el.innerHTML="hello";
         return [errors,first,el.textContent,d===trustedTypes.defaultPolicy,args];
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            ["TypeError", "TypeError", "TypeError", "TypeError"],
            "<b>approved</b>",
            "approved text",
            true,
            ["hello", "TrustedHTML", "Element innerHTML"]
        ])
    );
}

#[test]
fn trusted_type_policy_reports_failed_assignments_and_permits_policy_output() {
    let result = json(&[
        "eval",
        "--html",
        r###"<!doctype html><head><meta http-equiv="Content-Security-Policy" content="trusted-types editor default; require-trusted-types-for 'script'"></head><body><div id="output"></div>"###,
        "--script",
        r###"
        new Promise(resolve=>{
         const p=trustedTypes.createPolicy("editor",{createHTML:x=>x});
         const element=document.getElementById("output");
         element.innerHTML=p.createHTML("original");
         document.addEventListener("securitypolicyviolation",event=>{
           resolve([element.textContent,event.disposition,event.effectiveDirective,event.blockedURI,event.sample]);
         },{once:true});
         try{element.innerHTML="plain value"}catch{}
        })
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            "original",
            "enforce",
            "require-trusted-types-for",
            "trusted-types-sink",
            "Element innerHTML|plain value"
        ])
    );
}

#[test]
fn trusted_script_compilation_rejects_plain_or_modified_sources() {
    // Exercise authored script under the response policy. The final
    // inspection only reads back the recorded result.
    let result = json(&[
        "eval",
        "--html",
        r###"<!doctype html><meta http-equiv="Content-Security-Policy" content="require-trusted-types-for 'script'"><body><script>
        window.recorded = (()=>{
         const errors=[];
         const checked=f=>{try{f();errors.push("none")}catch(e){errors.push(e.name)}};
         checked(()=>eval("1+1"));
         checked(()=>new Function("return 1"));
         const p=trustedTypes.createPolicy("values",{createScript:s=>s});
         const first=eval(p.createScript("1+1"));
         const second=new Function(p.createScript("return 3"))();
         const sinks=[];
         trustedTypes.createPolicy("default",{createScript:(s,kind,sink)=>{sinks.push(sink);return "changed"}});
         checked(()=>eval("4"));
         checked(()=>new Function("return 5"));
         return [errors,first,second,sinks];
        })();
        </script>"###,
        "--script",
        "window.recorded",
    ]);
    assert_eq!(
        result,
        json!([
            ["EvalError", "EvalError", "EvalError", "EvalError"],
            2,
            3,
            ["eval", "Function"]
        ])
    );
}

#[test]
fn ordinary_eval_keeps_nonstring_identity_and_compiles_branded_scripts() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (()=>{
         const ordinary={};
         const p=trustedTypes.createPolicy("arithmetic",{createScript:s=>s});
         return [eval(ordinary)===ordinary,eval(p.createScript("3*7")),eval(trustedTypes.emptyScript)===undefined];
        })()
    "###,
    ]);
    assert_eq!(result, json!([true, 21, true]));
}

#[test]
fn date_time_ranges_share_locale_fields_and_format_parts_in_source_order() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (()=>{
         const fmt=new Intl.DateTimeFormat("en-US",{month:"short",year:"numeric",day:"numeric",timeZone:"UTC"});
         const a=Date.UTC(2022,0,3),b=Date.UTC(2022,0,8);
         const parts=fmt.formatRangeToParts(a,b);
         const first=fmt.resolvedOptions();
         first.year="wrong";
         return [fmt.formatRange(a,a)===fmt.format(a),
            fmt.formatRange(a,b)===parts.map(x=>x.value).join(""),
            parts.filter(x=>x.type!=="literal").map(x=>[x.value,x.source]),
            fmt.formatRangeToParts(b,b).every(x=>x.source==="shared"),
            fmt.resolvedOptions().year,fmt.resolvedOptions().hourCycle===undefined];
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            true,
            true,
            [
                ["Jan", "shared"],
                ["3", "startRange"],
                ["8", "endRange"],
                ["2022", "shared"]
            ],
            true,
            "numeric",
            true
        ])
    );
}

#[test]
fn date_time_ranges_preserve_wall_time_and_reject_conflicting_types() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (()=>{
         const format=new Intl.DateTimeFormat("en-US",{timeZone:"America/New_York"});
         const date=new Temporal.PlainDate(2020,1,3),datetime=date.toPlainDateTime();
         const time=new Temporal.PlainTime(15,3,2);
         const h=new Intl.DateTimeFormat("en-US",{hour:"2-digit",hourCycle:"h23",timeZone:"America/New_York"});
         const errors=[];
         for(const op of [()=>format.formatRange(0),()=>format.formatRange(0,NaN),
            ()=>format.formatRange(date,datetime),()=>h.format(date),()=>format.format(new Temporal.ZonedDateTime(0n,"UTC"))]){
           try{op();errors.push("none")}catch(e){errors.push(e.name)}
         }
         return [format.format(date),h.format(datetime),h.format(time),h.format(new Temporal.Instant(0n)),errors];
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            "1/3/2020",
            "00",
            "15",
            "19",
            [
                "TypeError",
                "RangeError",
                "TypeError",
                "TypeError",
                "TypeError"
            ]
        ])
    );
}

#[test]
fn date_range_uses_primitive_conversion_once_and_only_offers_calendar_brand_to_real_instances() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (()=>{
         let count=0;
         const fmt=new Intl.DateTimeFormat("fr-FR",{timeZone:"UTC"});
         const x={valueOf(){count++;return 0}};
         const y={valueOf(){count++;return 86400000}};
         const parts=fmt.formatRangeToParts(x,y);
         const raw=parts.map(p=>p.value).join("");
         const f=Object.create(Intl.DateTimeFormat.prototype);
         let type;
         try{fmt.formatRange.call(f,0,2)}catch(e){type=e.name}
         return [count,raw===fmt.formatRange(0,86400000),parts.some(p=>p.source==="startRange"),
           parts.some(p=>p.source==="endRange"),type,fmt.resolvedOptions().timeZone];
        })()
    "###,
    ]);
    assert_eq!(result, json!([2, true, true, true, "TypeError", "UTC"]));
}

#[test]
fn intl_date_boundaries_keep_calendar_days_and_explicit_zone_aliases() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (()=>{
         const f=new Intl.DateTimeFormat("en-US",{timeZone:"UTC"});
         const edges=[-8640000000000000,8640000000000000];
         const years=edges.map(n=>f.formatToParts(n).find(p=>p.type==="year").value);
         const aliases=["Etc/UTC","Etc/GMT","GMT"].map(timeZone=>new Intl.DateTimeFormat("en-US",{timeZone}).resolvedOptions().timeZone);
         let invalid;
         try{f.format(edges[1]+1)}catch(e){invalid=e.name}
         return [years,aliases,invalid,f.format(new Temporal.PlainDate(275760,9,13)).includes("275760")];
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            ["271822", "275760"],
            ["Etc/UTC", "Etc/GMT", "GMT"],
            "RangeError",
            true
        ])
    );
}

#[test]
fn shared_slots_keep_writes_getters_and_inherited_values_distinct_after_many_shapes() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (()=>{
         "use strict";
         const read=x=>x.data.answer;
         function write(x,n){x.data.answer=n;return read(x)}
         const rows=Array.from({length:20},(_,i)=>({data:{["tag"+i]:i,answer:i}}));
         for(let i=0;i<rows.length;i++)if(write(rows[i],i*7)!==i*7)throw Error("slot");
         const a=rows[0],b=rows[1];
         for(let i=0;i<100;i++)write(i%2?a:b,i);
         const results=[read(a),read(b)];
         let held=20;
         Object.defineProperty(a.data,"answer",{get(){return held},set(v){held=v+2},configurable:true});
         results.push(write(a,5),read(a),read(b));
         delete b.data.answer;
         Object.setPrototypeOf(b.data,{answer:40});
         results.push(read(b),write(b,60));
         Object.freeze(b.data);
         try{write(b,80)}catch(e){results.push(e.name)}
         results.push(read(b),held);
         return results;
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([99, 98, 7, 7, 98, 40, 60, "TypeError", 60, 7])
    );
}

#[test]
fn chained_reads_restart_at_the_current_frame_after_reentry_and_exceptions() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (()=>{
         const log=[];
         function read(o){return o.left.middle.right}
         const obj={left:{middle:{right:1}}};
         const input={get left(){
           log.push(read(obj));
           return {get middle(){log.push(2);throw 3}};
         }};
         for(let i=0;i<50;i++)read(obj);
         try{read(input)}catch(e){log.push(e)}
         obj.left.middle.right=4;
         log.push(read(obj));
         const proxy=new Proxy(obj.left,{get(target,k){log.push(k);return target[k]}});
         log.push(read({left:proxy}));
         return log;
        })()
    "###,
    ]);
    assert_eq!(result, json!([1, 2, 3, 4, "middle", 4]));
}

#[test]
fn editor_tracks_scoped_modes_and_non_formatting_queries() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (()=>{
         const other=document.implementation.createHTMLDocument("");
         const check=()=>[document.queryCommandState("StyleWithCSS"),document.queryCommandValue("defaultParagraphSeparator")];
         const before=check();
         const changes=[document.execCommand("styleWithCSS",false,true),document.execCommand("defaultparagraphseparator",false,"p")];
         const after=check();
         const fields=["delete","insertText","nonesuch"].map(key=>[document.queryCommandIndeterm(key),document.queryCommandState(key),document.queryCommandValue(key)]);
         return [before,changes,after,fields,other.queryCommandValue("defaultParagraphSeparator"),
          other.queryCommandState("styleWithCSS"),document.execCommand("defaultParagraphSeparator",false,"table")];
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            [false, "div"],
            [true, true],
            [true, "p"],
            [[false, false, ""], [false, false, ""], [false, false, ""]],
            "div",
            false,
            false
        ])
    );
}

#[test]
fn editing_commands_read_mixed_selection_and_preserve_both_sides_of_a_toggle() {
    let result = json(&[
        "eval",
        "--html",
        r###"<!doctype html><div contenteditable><b>abcd</b>ef</div>"###,
        "--script",
        r###"
        (()=>{
         const root=document.querySelector("div"),s=getSelection();
         s.selectAllChildren(root);
         const before=[document.queryCommandIndeterm("bold"),document.queryCommandState("bold")];
         const b=root.firstChild.firstChild;
         s.setBaseAndExtent(b,1,b,3);
         const ok=document.execCommand("bold");
         return [before,ok,document.queryCommandState("bold"),s.toString(),root.innerHTML,root.textContent];
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            [true, false],
            true,
            false,
            "bc",
            "<b>a</b>bc<b>d</b>ef",
            "abcdef"
        ])
    );
}

#[test]
fn editor_css_formatting_and_future_typing_follow_the_caret() {
    let result = json(&[
        "eval",
        "--html",
        r###"<!doctype html><div contenteditable>abcd</div>"###,
        "--script",
        r###"
        (()=>{
         const root=document.querySelector("div"),s=getSelection();
         s.setBaseAndExtent(root.firstChild,1,root.firstChild,3);
         document.execCommand("styleWithCSS",false,true);
         const ok=document.execCommand("italic");
         const state=document.queryCommandState("italic");
         const styled=root.querySelector("span")?.style.fontStyle;
         s.collapse(root.lastChild,1);
         document.execCommand("bold");
         const next=document.queryCommandState("bold");
         document.execCommand("insertText",false,"!");
         return [ok,state,styled,next,root.textContent,document.queryCommandState("bold")];
        })()
    "###,
    ]);
    assert_eq!(result, json!([true, true, "italic", true, "abcd!", true]));
}

#[test]
fn editor_block_and_list_mutations_report_the_live_document() {
    let result = json(&[
        "eval",
        "--html",
        r###"<!doctype html><div contenteditable><p>test</p></div>"###,
        "--script",
        r###"
        (()=>{
         const root=document.querySelector("div"),s=getSelection();
         const text=root.querySelector("p").firstChild;
         s.setBaseAndExtent(text,0,text,4);
         const before=document.queryCommandValue("formatBlock");
         const ok=document.execCommand("formatBlock",false,"<h2>");
         const title=document.queryCommandValue("formatBlock");
         document.execCommand("insertOrderedList");
         const ordered=document.queryCommandState("insertOrderedList");
         const list=root.innerHTML;
         document.execCommand("insertOrderedList");
         return [before,ok,title,ordered,list,root.textContent,document.queryCommandState("insertOrderedList")];
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            "p",
            true,
            "h2",
            true,
            "<ol><li>test</li></ol>",
            "test",
            false
        ])
    );
}

#[test]
fn editor_color_and_font_queries_derive_values_from_local_selection() {
    let result = json(&[
        "eval",
        "--html",
        r###"<!doctype html><div contenteditable>test<span style="color: red">red</span></div>"###,
        "--script",
        r###"
        (()=>{
         const root=document.querySelector("div"),s=getSelection();
         const select=n=>s.setBaseAndExtent(n,0,n,n.length);
         select(root.firstChild);
         const size=document.queryCommandValue("fontSize");
         const ok=document.execCommand("fontSize",false,"5");
         const larger=document.queryCommandValue("fontSize");
         select(root.lastChild.firstChild);
         const color=document.queryCommandValue("foreColor");
         s.selectAllChildren(root);
         return [size,ok,larger,color,document.queryCommandIndeterm("foreColor")];
        })()
    "###,
    ]);
    assert_eq!(result, json!(["3", true, "5", "rgb(255, 0, 0)", true]));
}

#[test]
fn sticky_regexp_keeps_context_indices_and_resets_last_index_on_a_miss() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (()=>{
         const s="aX éxé";
         const sticky=/(?<=(é))(?<letter>x)(?=é)/dy;
         sticky.lastIndex=4;
         const match=sticky.exec(s);
         const end=sticky.lastIndex;
         sticky.lastIndex=1;
         const miss=sticky.exec(s);
         const line=/^X/my;line.lastIndex=1;
         const word=/\bX/y;word.lastIndex=1;
         const global=/é/g;global.lastIndex=1;
         return [match.index,match[1],match.groups.letter,end,match.indices[1],match.indices.groups.letter,
            miss===null,sticky.lastIndex,line.test(s),word.test(s),global.exec(s).index];
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([4, "é", "x", 5, [3, 4], [4, 5], true, 0, false, false, 3])
    );
}

#[test]
fn regexp_utf16_sticky_and_global_honor_unicode_code_point_boundaries() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (()=>{
         const text="A😀B";
         const point=/./uy, unit=/./y;
         point.lastIndex=unit.lastIndex=2;
         const p=point.exec(text),u=unit.exec(text);
         const tail=/(?<=😀)B/uy;tail.lastIndex=3;
         const unpaired=/\uD800/y;unpaired.lastIndex=1;
         const edge=/$/y;edge.lastIndex=text.length;
         return [p[0],p.index,point.lastIndex,u[0].charCodeAt(0),u.index,tail.exec(text)[0],
           unpaired.test("z\uD800"),edge.exec(text).index,edge.lastIndex];
        })()
    "###,
    ]);
    assert_eq!(result, json!(["😀", 1, 3, 56832, 2, "B", true, 4, 4]));
}

#[test]
fn sticky_scanning_handles_ordinary_tokens_gaps_and_backreferences() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (()=>{
         const text="café 203 café!";let pos=0;
         const token=/([a-zé]+)|([0-9]+)|(\s+)/iy;
         const names=[];
         while(pos<text.length){
           token.lastIndex=pos;
           const match=token.exec(text);
           if(!match)break;
           names.push(match[0]);pos=token.lastIndex;
         }
         const twice=/(é)\1/iy;twice.lastIndex=2;
         return [names,token.lastIndex,pos,twice.exec("zzÉéé")[0]];
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([["café", " ", "203", " ", "café"], 0, 13, "Éé"])
    );
}

#[test]
fn discarded_sequences_preserve_coercions_short_circuiting_and_completion() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (()=>{
         const events=[];
         const fn=v=>{events.push(v);return v};
         function work(a,b,c){
           a&&(fn("left"),fn("right")),b||(fn("or"),fn("again")),c??fn("nullish");
           a?fn("yes"):fn("no");
           return (fn(4),fn(5),6);
         }
         const n=work(true,false,0);
         const m=work(false,true,null);
         let error;
         try{(fn("before"),undeclaredForTest,fn("unreachable"))}catch(e){error=e.name}
         return [events,n,m,error];
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            [
                "left", "right", "or", "again", "yes", 4, 5, "nullish", "no", 4, 5, "before"
            ],
            6,
            6,
            "ReferenceError"
        ])
    );
}

#[test]
fn discarded_field_assignments_keep_receiver_snapshots_and_accessor_order() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (()=>{
         const log=[];
         const target={set data(x){log.push(["set",x])}};
         const other={};
         let holder=target;
         const source={get data(){holder=other;log.push("get");return 7}};
         function setLocal(dest,src){
           dest.data=src.data,dest.sum=src.value+1,dest.done=true;
           return dest;
         }
         function setOuter(){holder.data=source.data,holder.next=3}
         setOuter();
         const local=setLocal(target,{get data(){log.push("local");return 9},value:11});
         let original=5;
         function fails(){throw 1}
         function assign(x){try{x=fails(),x=10}catch{}return x}
         function assignNew(x){try{x=new fails(),x=2}catch{}return x}
         return [log,other,local.sum,local.done,assign(original),assignNew(original)];
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([["get",["set",7],"local",["set",9]],{"next":3},12,true,5,5])
    );
}

#[test]
fn discarded_logical_branch_keeps_a_value_when_the_result_escapes() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (()=>{
         const cases=[];
         for(const value of [false,true,0,1,null,void 0]){
           let calls=0;
           const count=()=>++calls;
           (value&&count())||count();
           const final=(count(),value??"absent");
           cases.push([calls,final]);
         }
         let named;
         function g(x){let y=x;const a={};a.y=y,y={n:a.y};return y}
         named=g("kept");
         return [cases,named.n];
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            [
                [2, false],
                [2, true],
                [2, 0],
                [2, 1],
                [2, "absent"],
                [2, "absent"]
            ],
            "kept"
        ])
    );
}

#[test]
fn contiguous_parameters_handle_defaults_duplicates_rest_and_missing_values() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (()=>{
         function args(a,b,c,d,e,f,g,h,i,j,k,l,m,n,o,p,q,r) {
           return [a,d,p,q,r];
         }
         function mixed(a,b,c,d=a+b+c,e,f,g,...rest){
           return [d,e,g,rest.join(",")];
         }
         function duplicate(a,b,a,c,d,e){return [a,b,c,d,e]}
         function captured(a,b,c,d,e,f){return [a,()=>b,c,d,e,f]}
         const closure=captured(1,2,3,4,5,6);
         return [args(0,1),args(...Array.from({length:19},(_,i)=>i)),
           mixed(1,2,3,undefined,5,6,7,8,9),duplicate(1,2,3,4,5,6),
           closure[1](),closure[5]];
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            [0, null, null, null, null],
            [0, 3, 15, 16, 17],
            [6, 5, 7, "8,9"],
            [3, 2, 4, 5, 6],
            2,
            6
        ])
    );
}

#[test]
fn ordinary_and_constructed_parameter_batches_keep_arguments_and_rest_identity() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (()=>{
         function Together(a,b,c,d,e){
           return [a,b,c,d,e,arguments[4],arguments.length];
         }
         function mapped(a,b,c,d,e) {arguments[3]=50;e=60;return [a,d,arguments[4]]}
         function Point(a,b,c,d,e){this.fields=[a,b,c,d,e]}
         class Derived extends Point {}
         function f(a,b,c,d){ return a+b+c+d; }
         return [Together(1,2,3,4,5,6),mapped(1,2,3,4,5),
           new Derived(1,2,3,4,5).fields, new Point(2).fields,
           f.call(null,1,2,3,4),f.bind(null,2,3)(4,5)];
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            [1, 2, 3, 4, 5, 5, 6],
            [1, 50, 60],
            [1, 2, 3, 4, 5],
            [2, null, null, null, null],
            10,
            14
        ])
    );
}

#[test]
fn fresh_locals_do_not_inherit_recycled_parameter_or_iterator_temporaries() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (()=>{
         function f(a,b,c,d,e,...args) {
           var x,y,z;
           const cold=[x,y,z];
           x=a; y=b; z=c;
           return [cold,[x,y,z],args.length];
         }
         function g({x},[b],c,d,e,f){
           var unused;
           return [x,b,e,unused===undefined];
         }
         let error;
         try{(function(a,b,c,d=e,e=10){})(1,2,3)}catch(e){error=e.name}
         return [f("a","b","c",1,2,3),f(1,2,3),g({x:1},[5],7,8,9,10),error];
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            [[null, null, null], ["a", "b", "c"], 1],
            [[null, null, null], [1, 2, 3], 0],
            [1, 5, 9, true],
            "ReferenceError"
        ])
    );
}

#[test]
fn typeof_literal_checks_read_once_and_preserve_identifier_errors() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (()=>{
         const errors=[];
         const seen=[];
         function typed(o){
           if(typeof o.item==="number")return 1;
           return "string"===typeof o.item?2:0;
         }
         const obj={get item(){seen.push("r");return "x"}};
         const x=typed(obj),y=typed({item:2});
         function blocked(){return typeof later==="undefined";let later}
         try{blocked()}catch(e){errors.push(e.name)}
         const noName=typeof undeclaredLocalForTypeof==="undefined";
         let threw=false;
         try{if(typeof ({get x(){throw 9}}).x!=="object")seen.push("bad")}catch(e){threw=e===9}
         return [x,y,seen,errors,noName,threw];
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([2, 1, ["r", "r"], ["ReferenceError"], true, true])
    );
}

#[test]
fn typeof_comparison_specialization_handles_tags_either_order_and_mixed_control() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (()=>{
         function compare(x){
           const flags=[typeof x==="undefined","object"===typeof x,typeof x=="function",
               "number"==typeof x,typeof x==="string","bigint"==typeof x,typeof x==="symbol",typeof x=="boolean"];
           let count=0;
           if (typeof x!=="undefined"&&typeof x!=="object")count++;
           if ("function"!=typeof x || typeof x==="bigint")count+=2;
           return [flags.indexOf(true),count];
         }
         return [undefined,null,{},()=>{},2,NaN,"string",1n,Symbol(),false].map(compare);
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            [0, 2],
            [1, 2],
            [1, 2],
            [2, 1],
            [3, 3],
            [3, 3],
            [4, 3],
            [5, 3],
            [6, 3],
            [7, 3]
        ])
    );
}

#[test]
fn typeof_checks_see_live_shadowed_values_and_reentrant_property_access() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (()=>{
         let k=0;
         function flip(flag){
           let slot=1;
           const record={get value(){k++;slot=flag?true:"str";return slot}};
           const was=typeof slot==="number";
           const ok=typeof record.value==="boolean";
           return [was,ok,typeof slot==="string"];
         }
         const f=x=>typeof x==="string";
         return [flip(true),flip(false),k,["a",null,3].map(f),typeof null==="null"];
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            [true, true, false],
            [true, false, true],
            2,
            [true, false, false],
            false
        ])
    );
}

#[test]
fn null_comparison_results_preserve_ordinary_name_errors_and_avoid_coercion() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (()=>{
         const obj={valueOf(){throw 0},toString(){throw 1}};
         function classify(x){return [null===x,x!==null,null==x,x!=null]}
         let error;
         try{const flag=missingForNullCheck==null}catch(e){error=e.name}
         return [classify(undefined),classify(null),classify(obj),classify(0),error];
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([
            [false, true, true, false],
            [true, false, true, false],
            [false, true, false, true],
            [false, true, false, true],
            "ReferenceError"
        ])
    );
}

#[test]
fn named_field_copies_follow_mutated_descriptors_with_one_read() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (()=>{
         const effects=[];
         function copy(to,from){to.v=from.v;return to}
         const plain={v:0};
         for(let i=0;i<80;i++)copy(plain,{v:i});
         const src={get v(){
           effects.push("get");
           Object.defineProperty(plain,"v",{configurable:true,set(value){effects.push("write "+value)}});
           return 20;
         }};
         copy(plain,src);
         const obj={v:5};
         copy(obj,obj);
         const throwing={get v(){throw 8}};
         try{copy(obj,throwing)}catch(e){effects.push("throw "+e)}
         const proto={set v(x){effects.push("proto "+x)}};
         copy(Object.create(proto),{v:17});
         return [effects,obj.v];
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([["get", "write 20", "throw 8", "proto 17"], 5])
    );
}

#[test]
fn named_field_copies_use_live_values_for_arrays_proxies_and_prototypes() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (()=>{
         function setLength(destination,source){"use strict";destination.size=source.length}
         const dest={};
         setLength(dest,"abcde");
         const log=[dest.size];
         setLength(dest,["a","b"]);
         log.push(dest.size);
         const source=new Proxy({},{get(_,key){log.push(key);return 23}});
         const receiver=new Proxy(dest,{set(t,k,v){log.push(k,v);return Reflect.set(t,k,v)}});
         setLength(receiver,source);
         Object.freeze(dest);
         try{setLength(dest,source)}catch(e){log.push(e.name)}
         const object=Object.create({length:5});
         const other={};
         setLength(other,object);
         log.push(other.size);
         object.length=11;
         setLength(other,object);
         log.push(other.size);
         return log;
        })()
    "###,
    ]);
    assert_eq!(
        result,
        json!([5, 2, "length", "size", 23, "length", "TypeError", 5, 11])
    );
}

#[test]
fn named_field_copy_observes_original_base_if_a_getter_reassigns_it() {
    let result = json(&[
        "eval",
        "--html",
        r###"<body>"###,
        "--script",
        r###"
        (()=>{
         let old={value:"old"},next={value:"next"};
         function assign(a,b){a.value=b.value;return a}
         function run(a,b){
           const source={get value(){a=b;return "read"}};
           a.value=source.value;
           return a;
         }
         const free={};
         const saved=run(old,next);
         assign(free,{value:"clone"});
         return [old.value,next.value,saved===next,free.value];
        })()
    "###,
    ]);
    assert_eq!(result, json!(["read", "next", true, "clone"]));
}

fn animated_square(plays: u32) -> String {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut bytes, 2, 2);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_animated(2, plays).unwrap();
        let mut writer = encoder.write_header().unwrap();
        writer.set_frame_delay(1, 2).unwrap();
        writer
            .write_image_data(&[252, 20, 16, 255].repeat(4))
            .unwrap();
        writer.set_frame_delay(1, 2).unwrap();
        writer
            .write_image_data(&[16, 42, 234, 255].repeat(4))
            .unwrap();
        writer.finish().unwrap();
    }
    format!("data:image/png;base64,{}", STANDARD.encode(bytes))
}

#[test]
fn animated_png_capture_tracks_time_and_finite_playback() {
    let pick = |plays, ms| {
        let src = animated_square(plays);
        let html = format!(
            "<!doctype html><style>body{{margin:0}}img{{display:block;width:16px;height:16px}}</style><body><img src='{src}'><script>window.ready=true</script>"
        );
        let output = run(&[
            "screenshot",
            "--html",
            &html,
            "--viewport",
            "24x24",
            "--advance-ms",
            ms,
            "--animations",
            "run",
        ]);
        let img = image::load_from_memory(&output).unwrap().to_rgb8();
        img.get_pixel(8, 8).0
    };
    let a = [252, 20, 16];
    let b = [16, 42, 234];
    assert_eq!(pick(1, "10"), a);
    assert_eq!(pick(1, "725"), b);
    assert_eq!(pick(1, "1250"), b);
    assert_eq!(pick(0, "1250"), a);
    assert_eq!(pick(2, "1750"), b);
}

#[test]
fn animated_png_canvas_uses_a_stable_source_image_at_late_times() {
    let src = animated_square(0);
    let html = format!(
        "<!doctype html><img id='picture' src='{src}'><canvas width='2' height='2'></canvas>"
    );
    let result = json(&[
        "eval",
        "--html",
        &html,
        "--advance-ms",
        "720",
        "--script",
        r#"(()=>{
     const source=document.querySelector("img"),ctx=document.querySelector("canvas").getContext("2d");
     ctx.drawImage(source,0,0);
     return [source.naturalWidth,source.naturalHeight,...ctx.getImageData(0,0,1,1).data];
    })()"#,
    ]);
    assert_eq!(result, json!([2, 2, 252, 20, 16, 255]));
}

// Four original RGB swatches encoded losslessly with zune-jpegxl 0.5.5.
// Rows are red/green and blue/near-white, with no embedded color profile.
const FOUR_SWATCHES: &str = "/woIAAKASAgCAQDQAksYm5xxhAM4gAM4IErAOQUBACBEgAgQASJAhP/37/nvoTHnnGvtc2+SJAkBVVVVVVXV////c+/r7u7uhv/37/nvoTHnnGvtc2+SJAkBVVVVVVXV////c+/r7u7uhv/37/nvoTHnnGvtc2+SJAkBVVVVVVXV////c+/r7u7uhv/37/nvoTHnnGvtc2+SJAkBVVVVVVXV////c+/r7u7uPgCX5PArLuDD+lH4bPzwuvpPUWsffw==";

#[test]
fn jpeg_xl_picture_selection_and_canvas_expose_decoded_rgb_values() {
    let markup = format!(
        r#"<picture><source type="image/jxl" srcset="data:image/jxl;base64,{FOUR_SWATCHES}"><img id="swatches"></picture><canvas width="2" height="2"></canvas>"#
    );
    let result = json(&[
        "eval",
        "--html",
        &markup,
        "--script",
        r#"(()=>{
        const img=document.querySelector("img"),ctx=document.querySelector("canvas").getContext("2d");
        ctx.drawImage(img,0,0);
        return [img.naturalWidth,img.naturalHeight,img.complete,...ctx.getImageData(0,0,2,2).data];
    })()"#,
    ]);
    assert_eq!(
        result,
        json!([
            2, 2, true, 255, 10, 20, 255, 50, 240, 10, 255, 30, 40, 250, 255, 200, 240, 245, 255
        ])
    );
}

#[test]
fn jpeg_xl_container_and_raw_codestream_paint_the_same_colors() {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let codestream = STANDARD.decode(FOUR_SWATCHES).unwrap();
    let mut container =
        b"\x00\x00\x00\x0cJXL \r\n\x87\n\x00\x00\x00\x14ftypjxl \0\0\0\0jxl ".to_vec();
    container.extend_from_slice(&((8 + codestream.len()) as u32).to_be_bytes());
    container.extend_from_slice(b"jxlc");
    container.extend_from_slice(&codestream);
    let paint = |data: &[u8]| {
        let html = format!(
            "<body style='margin:0'><img style='display:block' src='data:image/jxl;base64,{}'>",
            STANDARD.encode(data)
        );
        let bytes = run(&["screenshot", "--html", &html, "--viewport", "16x16"]);
        image::load_from_memory(&bytes).unwrap().to_rgb8()
    };
    let plain = paint(&codestream);
    assert_eq!(plain.get_pixel(0, 0).0, [255, 10, 20]);
    assert_eq!(plain.get_pixel(0, 1).0, [30, 40, 250]);
    assert_eq!(plain, paint(&container));
}

#[test]
fn truncated_jpeg_xl_does_not_report_a_successfully_decoded_picture() {
    let result = json(&[
        "eval",
        "--html",
        r#"<img id="partial" src="data:image/jxl;base64,/woIAAI=">"#,
        "--script",
        "document.getElementById('partial').naturalWidth",
    ]);
    assert_eq!(result, json!(0));
}

#[test]
fn partial_interlaced_png_displays_received_rows() {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let bytes = [
        137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 8, 0, 0, 0, 8, 8, 2,
        0, 0, 1, 60, 106, 25, 74, 0, 0, 0, 12, 73, 68, 65, 84, 120, 156, 98, 144, 238, 125, 15, 0,
        0, 0, 255, 255, 240, 229, 194, 119, 0, 0, 0, 100, 73, 68, 65, 84,
    ];
    let html = format!(
        "<!doctype html><body style='margin:0'><img style='display:block' width='8' height='8' alt='' src='data:image/png;base64,{}'>",
        STANDARD.encode(bytes)
    );
    let shot = run(&["screenshot", "--html", &html, "--viewport", "16x16"]);
    let frame = image::load_from_memory(&shot).unwrap().to_rgb8();
    assert_eq!(frame.get_pixel(0, 0).0, [27, 141, 239]);
    assert_eq!(frame.get_pixel(4, 4).0, [27, 141, 239]);
}

#[test]
fn repeated_calls_delete_only_their_own_eval_variables() {
    let got = json(&[
        "eval",
        "--html",
        "<!doctype html><title>Function environments</title>",
        "--script",
        r#"
(function(){
  const out=[];
  function scope(x){
    const get=()=>x;
    var staticSlot=17;
    eval("var added=x+2");
    out.push(get(),added,eval("delete staticSlot"),eval("delete added"),typeof added);
    eval("var second=x+5");
    out.push(second,typeof added,eval("delete added"));
    eval("var added=second+10");
    out.push(added,eval("delete second"),typeof second,staticSlot);
    return ()=>[x,added];
  }
  const first=scope(1);
  const next=scope(20);
  return [out,first(),next()];
})()
"#,
    ]);
    assert_eq!(
        got,
        json!([
            [
                1,
                3,
                false,
                true,
                "undefined",
                6,
                "undefined",
                true,
                16,
                true,
                "undefined",
                17,
                20,
                22,
                false,
                true,
                "undefined",
                25,
                "undefined",
                true,
                35,
                true,
                "undefined",
                17
            ],
            [1, 16],
            [20, 35]
        ])
    );
}

#[test]
fn recursive_eval_keeps_block_and_function_declarations_separate() {
    let got = json(&[
        "eval",
        "--html",
        "<!doctype html><title>Function environments</title>",
        "--script",
        r#"
(function(){
  function walk(n){
    let snap=()=>typeof value;
    let results=[snap()];
    {
      let local=n+100;
      eval("var value=local");
      results.push(eval("'use strict'; value"),snap());
    }
    let read = ()=>value;
    let child=n===0 ? []:walk(n-1);
    results.push(read(),child,delete value,snap());
    return results;
  }
  return walk(2);
})()
"#,
    ]);
    assert_eq!(
        got,
        json!([
            "undefined",
            102,
            "number",
            102,
            [
                "undefined",
                101,
                "number",
                101,
                ["undefined", 100, "number", 100, [], true, "undefined"],
                true,
                "undefined"
            ],
            true,
            "undefined"
        ])
    );
}

#[test]
fn deleting_a_dynamic_binding_exposes_the_lexical_parent_again() {
    let got = json(&[
        "eval",
        "--html",
        "<!doctype html><title>Function environments</title>",
        "--script",
        r#"
(function(){
  let value = "outer";
  function scope(tag){
    let read=()=>value;
    const original=read();
    eval("var value=tag");
    const inner=read();
    const dropped=eval("delete value");
    return [original,inner,dropped,read()];
  }
  return [scope("first"),scope("second"),value];
})()
"#,
    ]);
    assert_eq!(
        got,
        json!([
            ["outer", "first", true, "outer"],
            ["outer", "second", true, "outer"],
            "outer"
        ])
    );
}

#[test]
fn simple_argument_defaults_keep_explicit_values_and_order() {
    let got = json(&[
        "eval",
        "--html",
        "<!doctype html><title>Parameters</title>",
        "--script",
        r#"
(function(){
    function read(a,b=null,c=false,d=true,e=0,f=1,g,h=null,i=1,j=false,k=true,l=0,m=1,...rest){
      return [a,b,c,d,e,f,g,h,i,j,k,l,m,rest];
    }
    const x={field:8};
    return [read.length,read("a"),read("a",false,0,null,"",x,"tail",undefined,undefined,true,7,8,9,10,11)];
})()
"#,
    ]);
    assert_eq!(
        got,
        json!([1,["a",null,false,true,0,1,null,null,1,false,true,0,1,[]],["a",false,0,null,"",{"field":8},"tail",null,1,true,7,8,9,[10,11]]])
    );
}

#[test]
fn default_parameters_stop_at_observable_initializers_and_preserve_this() {
    let got = json(&[
        "eval",
        "--html",
        "<!doctype html><title>Parameters</title>",
        "--script",
        r#"
(function(){
    let order=[];
    function pick(a=1,b=(order.push(a),a+1),c=true,d=null,e=0,f=(order.push(c,d,e),b+e),{v}={v:22}){return [a,b,c,d,e,f,v]}
    function record(a=null,b=1,c=false,d=true){return [a,b,c,d,arguments.length,arguments[0]===undefined,arguments[1]===undefined]}
    function Entry(x=0,y=1,z=false){this.v=[x,y,z,new.target.name]}
    class Sub extends Entry{}
    let result=[pick(),pick(3,7,false,8,10,undefined,{v:5}),order,record(),record(undefined,8,null),new Sub(undefined,null,true).v];
    try{ (function(a=b,b=1){return [a,b]})() }catch(e){result.push(e.name)}
    return result
})()
"#,
    ]);
    assert_eq!(
        got,
        json!([
            [1, 2, true, null, 0, 2, 22],
            [3, 7, false, 8, 10, 17, 5],
            [1, true, null, 0, false, 8, 10],
            [null, 1, false, true, 0, true, true],
            [null, 8, null, true, 3, true, false],
            [0, null, true, "Sub"],
            "ReferenceError"
        ])
    );
}

#[test]
fn literal_argument_defaults_do_not_share_fresh_objects_or_mutate_closures() {
    let got = json(&[
        "eval",
        "--html",
        "<!doctype html><title>Parameters</title>",
        "--script",
        r#"
(function(){
    function keep(a=0,b=null,c=true,d={v:a},e=()=>d){return [()=>++a,()=>b,c,d,e]}
    const first=keep(),second=keep(9,3,undefined);
    first[3].t=1;
    function g(a=-0,b=1,c=(a=15),d=true,e=null){return [Object.is(a,-0),a,b,c,d,e]}
    return [first[0](),first[0](),first[1](),second[0](),second[1](),first[4]()===first[3],first[3]!==second[3],second[4](),g(),g(undefined,undefined,11)];
})()
"#,
    ]);
    assert_eq!(
        got,
        json!([1,2,null,10,3,true,true,{"v":9},[false,15,1,15,true,null],[true,0,1,11,true,null]])
    );
}

#[test]
fn read_only_native_accessors_have_an_undefined_setter() {
    let actual = json(&[
        "eval",
        "--html",
        "<!doctype html><title>Descriptor</title>",
        "--script",
        r#"
(function(){
 const outcomes=[];
 for(const [target,key] of [[location,"ancestorOrigins"],[new Event("example"),"isTrusted"]]){
  const own=Object.getOwnPropertyDescriptor(target,key);
  if(!own){outcomes.push("missing");continue}
  const get=Object.prototype.__lookupGetter__.call(target,key);
  const set=Object.prototype.__lookupSetter__.call(target,key);
  outcomes.push([typeof get,get===own.get,set===undefined,Object.hasOwn(own,"set"),own.configurable,
    Reflect.defineProperty(target,key,{set:undefined}),Reflect.defineProperty(target,key,{set:function(){}})]);
 }
 return outcomes;
})()
"#,
    ]);
    assert_eq!(
        actual,
        json!([
            ["function", true, true, true, false, true, false],
            ["function", true, true, true, false, true, false]
        ])
    );
}

#[test]
fn accessor_reflection_and_redefinition_never_invoke_the_other_half() {
    let actual = json(&[
        "eval",
        "--html",
        "<!doctype html><title>Descriptor</title>",
        "--script",
        r#"
 (()=>{
    let calls=0;
    const get=function(){calls++;return this.data};
    const set=function(v){calls++;this.data=v};
    const proto=Object.defineProperties({},{
      a:{get},b:{set},c:{get,configurable:true}
    });
    const child=Object.create(proto);
    const results=[
        child.__lookupSetter__("a")===undefined,child.__lookupGetter__("b")===undefined,
        child.__lookupGetter__("a")===get,child.__lookupSetter__("b")===set,
        Reflect.defineProperty(proto,"a",{set:undefined}),
        Reflect.defineProperty(proto,"b",{get:undefined}),
        Reflect.defineProperty(proto,"a",{set}),Reflect.defineProperty(proto,"b",{get}),
        calls
    ];
    Object.defineProperty(proto,"c",{get:undefined,set});
    child.c=7;
    results.push(child.c===undefined,child.a,calls);
    return results
 })()
"#,
    ]);
    assert_eq!(
        actual,
        json!([
            true, true, true, true, true, true, false, false, 0, true, 7, 2
        ])
    );
}

#[test]
fn direct_eval_can_declare_a_var_behind_a_simple_catch_but_not_a_pattern() {
    let actual = json(&[
        "eval",
        "--html",
        "<!doctype html><title>Catch parameters</title>",
        "--script",
        r#"
(function(){
 const output=[];
 function run(){
   try{throw "before"}catch(problem){
     eval("var problem='updated'");
     output.push(problem);
   }
   output.push(typeof problem);
   try{throw 19}catch(task){
     eval("function task(){return 71}");
     output.push(task);
   }
   output.push(typeof task,task());
   try{throw {x:5}}catch({x}){
      try{eval("var x")}catch(err){output.push(err.name)}
   }
   try{throw 3}catch(outer){
     let nested="local";
     try{eval("var nested")}catch(err){output.push(err.name)}
     output.push(outer,nested);
   }
 }
 run();
 return output;
})()
"#,
    ]);
    assert_eq!(
        actual,
        json!([
            "updated",
            "undefined",
            19,
            "function",
            71,
            "SyntaxError",
            "SyntaxError",
            3,
            "local"
        ])
    );
}

#[test]
fn aria_string_reflection_runs_native_mutations_and_custom_reactions() {
    let value = json(&[
        "eval",
        "--html",
        "<!doctype html><x-check id=target role=checkbox></x-check>",
        "--script",
        r#"
    (()=>{
        const events=[];
        class Check extends HTMLElement {
          static get observedAttributes(){return ["aria-checked"]}
          attributeChangedCallback(n,b,a){events.push([b,a])}
        }
        customElements.define("x-check",Check);
        const t=document.getElementById("target");
        const initial=[t.role,t.ariaChecked,t.ariaColIndexText];
        const original=Object.getOwnPropertyDescriptor(Element.prototype,"ariaChecked");
        t.setAttribute=()=>{throw Error("page override")};
        t.ariaChecked=true;
        t.ariaChecked="false";
        t.ariaChecked=null;
        t.ariaColIndexText="third";
        t.ariaBrailleRoleDescription="axis";
        const labels=[t.getAttribute("aria-colindextext"),t.getAttribute("aria-brailleroledescription")];
        t.ariaColIndexText=undefined;
        let illegal;
        try{original.get.call({})}catch(err){illegal=err.name}
        const svg=document.createElementNS("http://www.w3.org/2000/svg","svg");
        svg.ariaLabel="A line";
        return [initial,events,labels,t.hasAttribute("aria-checked"),t.hasAttribute("aria-colindextext"),svg.getAttribute("aria-label"),illegal]
    })()
    "#,
    ]);
    assert_eq!(
        value,
        json!([
            ["checkbox", null, null],
            [[null, "true"], ["true", "false"], ["false", null]],
            ["third", "axis"],
            false,
            false,
            "A line",
            "TypeError"
        ])
    );
}

#[test]
fn compact_register_runs_leave_dynamic_receivers_and_failed_stores_to_the_vm() {
    let actual = json(&[
        "eval",
        "--html",
        "<!doctype html><title>Registers</title>",
        "--script",
        r#"
(function(){
 const events=[];
 function copy(dst,src){
   "use strict";
   const v=src.a, w=src.b;
   dst.b=v; dst.a=w;
   return [dst.a,dst.b]
 }
 const left={a:1,b:2},right={a:3,b:4};
 let result;
 for(let i=0;i<260;i++){result=copy(right,left);copy(left,right)}
 const proto={get a(){events.push("a");return this.value},set a(v){events.push("set:"+v);this.value=v}};
 const target=Object.assign(Object.create(proto),{value:8,b:1});
 const same=copy(target,target);
 const proxies=copy(right,new Proxy({a:6,b:9},{get(o,k){events.push(String(k));return o[k]}}));
 Object.defineProperty(right,"a",{writable:false});
 let message;
 try{copy(right,{a:17,b:10})}catch(e){message=e.name}
 return [result,same,proxies,message,right.a,right.b,events];
})()
"#,
    ]);
    assert_eq!(
        actual,
        json!([
            [2, 1],
            [1, 8],
            [9, 6],
            "TypeError",
            9,
            17,
            ["a", "set:1", "a", "a", "b"]
        ])
    );
}

#[test]
fn compact_register_runs_restore_the_exact_call_and_exception_site() {
    let actual = json(&[
        "eval",
        "--html",
        "<!doctype html><title>Registers</title>",
        "--script",
        r#"
(function(){
 const events=[];
 let name="start";
 function dispatch(x,callee){
   let v=x.a;
   if(v==null)return "missing";
   let key=x.b;
   try{
    if(v==0) return callee(v,0,key,name);
    if(typeof key==="string")return callee(v,1,key,name);
    return null
   }catch(e){return e.message}
 }
 const f=(...args)=>args.join("/");
 for(let i=0;i<130;i++)dispatch({a:3,b:"b"},f);
 const src={get a(){events.push(1);return {valueOf(){name="end";events.push(3);return 0}}},get b(){events.push(2);return "key"}};
 const result=dispatch(src,(v,i,k,n)=>[i,k,n]);
 const exceptional=dispatch({a:2,b:"ok"},()=>{throw new Error("resumed")});
 return [dispatch({a:null},f),result,events,exceptional,dispatch({a:1,b:"x"},f)];
})()
"#,
    ]);
    assert_eq!(
        actual,
        json!([
            "missing",
            [0, "key", "end"],
            [1, 2, 3],
            "resumed",
            "1/1/x/end"
        ])
    );
}

#[test]
fn compact_register_runs_preserve_fallthrough_and_unusual_primitive_values() {
    let actual = json(&[
        "eval",
        "--html",
        "<!doctype html><title>Registers</title>",
        "--script",
        r#"
(function(){
 const values=[true,false,0,1,-0,undefined,null,"yes","",1n,NaN];
 function pick(x){
   switch(x){case null:return 3;case undefined:return 4;case 1n:return 5;case true:return 6}
   if(x===0)return Object.is(-0,x)?7:8;
   if(typeof x==="string")return x||10;
   return x?11:12
 }
 const result=[];
 for(let i=0;i<120;i++)for(const v of values)result.push(pick(v));
 function test(a,b){return [a?.x??b,typeof a==="object",null==a,a===b]}
 return [result.slice(-values.length),test(null,42),test({x:0},9),test(undefined,undefined)];
})()
"#,
    ]);
    assert_eq!(
        actual,
        json!([
            [6, 12, 8, 11, 7, 4, 3, "yes", 10, 5, 12],
            [42, true, true, false],
            [0, true, false, false],
            [null, false, true, true]
        ])
    );
}

#[test]
fn large_parameter_and_literal_indices_resume_on_the_full_operand_decoder() {
    let actual = json(&[
        "eval",
        "--html",
        "<!doctype html><title>Registers</title>",
        "--script",
        r#"
(function(){
 const names=Array.from({length:302},(_,i)=>"a"+i);
 const parts=names.map((k,i)=>"if ("+k+"===-1) return 'literal-"+i+"';");
 const fn=Function(...names,parts.join("")+"return [a301,a255,a254,a253,a17,a1]");
 const input=names.map((_,i)=>i);
 const result=fn(...input);
 input[287]=-1;
 return [result,fn(...input)]
})()
"#,
    ]);
    assert_eq!(actual, json!([[301, 255, 254, 253, 17, 1], "literal-287"]));
}

#[test]
fn incremental_inline_edits_keep_ranges_reflow_overflow_and_repaint_background() {
    let output = Command::new(env!("CARGO_BIN_EXE_crowser"))
        .env("CATPAW_RENDER_STATS", "1")
        .args([
            "eval",
            "--html",
            r#"<!doctype html><style>
     body {margin:0} main{width:220px;font:16px/22px monospace}
     div{white-space:nowrap} .lit{background-color:rgb(198, 214, 239)}
     b,span,i{margin:0 2px}
     </style><main></main>"#,
            "--script",
            r#"
     (()=>{
       let parent=document.querySelector("main");
       parent.innerHTML="<div><b>Key</b><span><i>demo</i></span></div>".repeat(12);
       const row=parent.children[2], other=parent.children[7], last=parent.lastElementChild;
       const first=row.querySelector("i"),next=other.querySelector("i");
       function measure(){
         let range=document.createRange();range.selectNodeContents(first);
         let r=range.getBoundingClientRect();
         return [parent.offsetHeight,last.offsetTop,r.width>0,r.top>=row.offsetTop,
           row.scrollWidth>row.clientWidth,first.textContent.length]
       }
       const result=[measure()];
       const old=first.firstChild;
       row.className="lit"; first.textContent="edit"; next.firstChild.data="more";
       result.push(measure(),old.isConnected,getComputedStyle(row).backgroundColor);
       // Changing between two defined background colors is eligible
       // even if the initial transparent-to-painted transition rebuilt.
       row.style.backgroundColor="rgb(230, 187, 109)";
       first.textContent="same"; next.firstChild.data="data";
       if(parent.offsetHeight!==264||getComputedStyle(row).backgroundColor!=="rgb(230, 187, 109)")throw Error("repaint");
       first.firstChild.data="abcdefghijklmnop".repeat(12);
       result.push(measure());
       row.className="";first.textContent="back";
       result.push(measure());
       first.style.display="block";first.textContent="next";
       result.push(measure());
       return result
     })()
     "#,
        ])
        .output()
        .unwrap();
    let log = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{log}");
    let actual: Value = serde_json::from_slice(&output.stdout).unwrap();
    let plain = json!([264, 242, true, true, false, 4]);
    assert_eq!(
        actual,
        json!([
            plain,
            plain,
            false,
            "rgb(198, 214, 239)",
            [264, 242, true, true, true, 192],
            plain,
            [286, 264, true, true, false, 4]
        ])
    );
    assert!(
        log.lines().any(|l| l.contains("flow-text=true")
            && l.contains("text-shaped=2 ")
            && l.contains("text-kept=10 ")),
        "{log}"
    );
}

#[test]
fn moving_inline_text_across_blocks_keeps_ownership_and_visible_ink() {
    let actual = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>
    *{margin:0}main{font:16px/24px monospace}div{height:24px}
    </style><main><div><span id=a>left</span></div><div><i id=b>right</i></div><div>still</div></main>"#,
        "--script",
        r#"(()=>{
      const s=document.getElementById("a"),i=document.getElementById("b");
      const left=s.firstChild,right=i.firstChild;
      const top=node=>{const range=document.createRange();range.selectNodeContents(node);return range.getBoundingClientRect().top};
      const before=[top(left),top(right)];s.replaceChildren(right);i.replaceChildren(left);
      const after=[top(left),top(right)];
      return [after[0]>before[0],after[1]<before[1],s.textContent,i.textContent,
              left.parentNode===i,right.parentNode===s]
    })()"#,
    ]);
    assert_eq!(actual, json!([true, true, "right", "left", true, true]));
}

#[test]
fn no_wrap_keeps_inline_edges_and_atomic_children_on_the_line() {
    let actual = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>
 body{margin:0;font:16px/22px monospace}section{width:90px;white-space:nowrap}span{padding-left:5px}
 em{display:inline-block;width:12px;height:6px}
 </style><section><b>A</b><span>B</span><em></em>longunbreakableword</section>"#,
        "--script",
        r#"
 (()=>{
   const s=document.querySelector("section"),last=s.lastChild;
   let range=document.createRange();range.selectNodeContents(last);
   const initial=[s.offsetHeight,s.scrollWidth>s.clientWidth,range.getBoundingClientRect().top<22];
   last.data+="longer";
   const update=[s.offsetHeight,s.scrollWidth>s.clientWidth];
   s.style.whiteSpace="normal";
   return [initial,update,s.offsetHeight>22];
 })()
 "#,
    ]);
    assert_eq!(actual, json!([[22, true, true], [22, true], true]));
}

#[test]
fn reused_inline_edges_follow_a_changed_percentage_basis() {
    let actual = json(&[
        "eval",
        "--html",
        r#"<!doctype html><style>
 body{margin:0}p{margin:0;font:16px/20px monospace;width:200px}
 span{margin-left:10%;padding-right:5%}
 </style><p>start<span>target</span></p>"#,
        "--script",
        r#"
 (()=>{
   const p=document.querySelector("p"),s=p.querySelector("span"),r=document.createRange();
   r.selectNodeContents(s);
   const x=()=>r.getBoundingClientRect().left;
   const a=x();
   p.style.width="300px";
   const b=x();
   s.firstChild.data="mapped";
   const c=x();
   p.style.width="200px";
   return [Math.round(b-a),Math.round(c-b),Math.round(x()-a),p.offsetHeight];
 })()
 "#,
    ]);
    assert_eq!(actual, json!([10, 0, 0, 20]));
}

#[test]
fn svg_value_objects_follow_dom_and_preserve_user_units() {
    let actual = json(&[
        "eval",
        "--html",
        r#"<!doctype html><svg width="300" height="150" viewBox="0 0 200 100">
        <rect x="20%" y="20%" width="1in" height="7"/><marker orient="100grad"></marker></svg>"#,
        "--script",
        r#"(() => {
          const svg=document.querySelector("svg"), r=document.querySelector("rect"),
                marker=document.querySelector("marker"), x=r.x.baseVal, y=r.y.baseVal, a=r.x.animVal;
          const out=[x instanceof SVGLength,r.x instanceof SVGAnimatedLength,
            x===r.x.baseVal,x!==a,x.value,y.value,marker.orientAngle.baseVal.value];
          x.value=50;
          out.push(r.getAttribute("x"),a.value);
          svg.viewBox.baseVal.width=400;
          out.push(svg.getAttribute("viewBox"),x.value);
          r.setAttribute("x","18pt");
          out.push(x.value,a.value);
          r.width.baseVal.convertToSpecifiedUnits(SVGLength.SVG_LENGTHTYPE_PX);
          out.push(r.getAttribute("width"));
          try{a.value=1}catch(e){out.push(e.name)}
          try{x.valueAsString='1cabbage'}catch(e){out.push(e.name)}
          out.push(r.getAttribute("x"));
          return out;
        })()"#,
    ]);
    assert_eq!(
        actual,
        json!([
            true,
            true,
            true,
            true,
            40,
            20,
            90,
            "25%",
            50,
            "0 0 400 100",
            100,
            24,
            24,
            "96px",
            "NoModificationAllowedError",
            "SyntaxError",
            "18pt"
        ])
    );
}

#[test]
fn svg_list_entries_keep_identity_and_detach_after_removal() {
    let actual = json(&[
        "eval",
        "--html",
        r#"<!doctype html><svg><polygon points="1,2 3,4"></polygon><text x="1px 2px">row</text></svg>"#,
        "--script",
        r#"(() => {
          const svg=document.querySelector("svg"), poly=document.querySelector("polygon"),
                list=poly.points, other=poly.animatedPoints, x=document.querySelector("text").x;
          let a=list.getItem(0),b=list[1];
          poly.setAttribute("points","4,5");
          const out=[a.x,b.y,a===list[0],list.length];
          b.x=7;
          out.push(poly.getAttribute("points"));
          const p=svg.createSVGPoint();p.y=8;
          out.push(list.appendItem(p)===p,list.getItem(1)===p);
          p.x=3;
          out.push(other[1].x,other[1].y);
          try{other[0].x=3}catch(e){out.push(e.name)}
          const copy=list.appendItem(p);
          out.push(copy!==p,copy.x,list.removeItem(1)===p);
          p.x=-4;
          out.push(list[1].x,poly.getAttribute("points"));
          const saved=x.baseVal.getItem(1); x.baseVal.clear();saved.value=42;
          out.push(saved.value,x.animVal.length,x.baseVal.appendItem(saved)===saved);
          return out;
        })()"#,
    ]);
    assert_eq!(
        actual,
        json!([
            4,
            4,
            true,
            1,
            "4,5",
            true,
            true,
            3,
            8,
            "NoModificationAllowedError",
            true,
            3,
            true,
            3,
            "4,5 3,8",
            42,
            0,
            true
        ])
    );
}

#[test]
fn animated_svg_seeks_change_geometry_without_rewriting_author_values() {
    let result = json(&[
        "eval",
        "--html",
        r##"<!doctype html><svg width="160" height="100" viewBox="0 0 160 100">
    <rect x="10" width="20" height="20" fill="red">
    <animate attributeName="width" from="20" to="80" begin="1s" dur="4s" fill="freeze"/>
    <animate attributeName="x" by="20" begin="1s" dur="4s"/>
    <animate attributeName="fill" values="red;blue" begin="1s" dur="4s" fill="freeze"/>
    </rect></svg>"##,
        "--script",
        r#"(() => {
      const svg=document.querySelector('svg'), r=document.querySelector('rect');
      const w=r.width.animVal, x=r.x.animVal;
      svg.pauseAnimations();
      function snap(t){
        svg.setCurrentTime(t);
        return [svg.getCurrentTime(),w.value,x.value,r.getBBox().width,r.getBoundingClientRect().x-svg.getBoundingClientRect().x];
      }
      const out=[svg.animationsPaused(),snap(0),snap(3),getComputedStyle(r).fill,
        getComputedStyle(r).width,snap(5),snap(1),r.getAttribute('width'),r.width.baseVal.value];
      r.querySelector('animate').remove();
      svg.setCurrentTime(3);
      out.push(w.value,r.getBBox().width);
      svg.unpauseAnimations();
      out.push(svg.animationsPaused());
      return out;
    })()"#,
    ]);
    assert_eq!(
        result,
        json!([
            true,
            [0, 20, 10, 20, 10],
            [3, 50, 20, 50, 20],
            "rgb(128, 0, 128)",
            "50px",
            [5, 80, 10, 80, 10],
            [1, 20, 10, 20, 10],
            "20",
            20,
            20,
            20,
            false
        ])
    );
}

#[test]
fn animated_svg_repeats_follow_key_times_and_independent_clocks() {
    let result = json(&[
        "eval",
        "--html",
        r##"<!doctype html>
    <svg><circle id="c" r="3"/><animate href="#c" attributeName="r" dur="2s" values="2;10;6" keyTimes="0;0.25;1" repeatCount="2" fill="freeze" accumulate="sum"/></svg>
    <svg><circle id="d" r="10"><set attributeName="r" begin="1s" dur="2s" to="40"/></circle></svg>"##,
        "--script",
        r#"(() => {
       const [a,b]=document.querySelectorAll('svg'), c=document.querySelector('#c'),d=document.querySelector('#d');
       for(const el of [a,b]){el.pauseAnimations();el.setCurrentTime(0);}
       const out=[];
       for(const t of [0,0.25,0.5,2.5,4]){a.setCurrentTime(t);out.push(c.r.animVal.value);}
       out.push(c.r.baseVal.value,d.r.animVal.value);
       b.setCurrentTime(2);
       out.push(d.r.animVal.value);
       b.setCurrentTime(3);
       out.push(d.r.animVal.value);
       try{a.setCurrentTime(Infinity)}catch(e){out.push(e.name)}
       return out;
    })()"#,
    ]);
    assert_eq!(
        result,
        json!([2, 6, 10, 16, 12, 3, 10, 40, 10, "TypeError"])
    );
}

#[test]
fn svg_animations_resolve_length_axes_colors_and_add_before_rounding() {
    let actual = json(&[
        "eval",
        "--html",
        r#"<!doctype html>
    <svg width="600" height="400"><g style="color:green">
    <rect x="0" width="10" height="8" fill="currentColor" font-size="10px">
      <animate attributeName="height" from="100" to="50%" dur="4s"/>
      <animate attributeName="width" from="100px" to="20em" dur="4s"/>
      <animate attributeName="color" from="red" to="blue" dur="4s"/>
    </rect>
    <circle fill="black" r="3">
      <animate attributeName="fill" from="currentColor" to="green" dur="4s"/>
    </circle>
    <path fill="black">
      <animate attributeName="fill" additive="sum" from="black" to="rgb(1,1,1)" dur="5s"/>
      <animate attributeName="fill" additive="sum" from="black" to="rgb(1,1,1)" dur="5s"/>
    </path>
    </g></svg>"#,
        "--script",
        r#"(() => {
      const svg=document.querySelector("svg"), r=svg.querySelector("rect");
      svg.pauseAnimations();svg.setCurrentTime(2);
      return [r.width.animVal.value,r.height.animVal.value,getComputedStyle(r).fill,
        getComputedStyle(svg.querySelector("circle")).fill,getComputedStyle(svg.querySelector("path")).fill]
    })()"#,
    ]);
    assert_eq!(
        actual,
        json!([
            150,
            150,
            "rgb(128, 0, 128)",
            "rgb(0, 128, 0)",
            "rgb(1, 1, 1)"
        ])
    );
}

#[test]
fn property_cache_distinguishes_layouts_descriptors_and_late_accessors() {
    let actual = json(&[
        "eval",
        "--html",
        "<!doctype html><title>shape reuse</title>",
        "--script",
        r#"(()=>{
      "use strict";
      const read=o=>o.amount;
      const write=(o,x)=>{o.amount=x;return o.amount};
      const shapes=[{amount:1},{a:0,amount:2},{b:0,c:0,amount:3},{d:0,amount:4}];
      let sum=0;
      for(let n=0;n<160;n++)sum+=read(shapes[n%4]);
      for(let n=0;n<160;n++)write(shapes[n%4],n);
      const out=[sum,shapes.map(read)];
      const base={amount:500};
      const inherited=Object.create(base);
      out.push(read(inherited));
      const calls=[];
      Object.defineProperty(base,"amount",{configurable:true,
        get(){calls.push("get");return this.s||501},
        set(v){calls.push("set");this.s=v;}
      });
      out.push(write(inherited,99));
      const saved=shapes[2];
      Object.defineProperty(saved,"amount",{value:-5,writable:false});
      try {write(saved,4)}catch(e){out.push(e.name)}
      out.push(read(saved));
      delete saved.amount;
      Object.setPrototypeOf(saved,base);
      out.push(read(saved),calls);
      Object.defineProperty(saved,"amount",{value:12,configurable:true});
      out.push(read(saved),read(shapes[1]));
      for(let i=0;i<100;i++){
        const rec={["p"+i]:i,amount:i+1};
        if(read(rec)!==i+1||write(rec,i+4)!==i+4)throw Error("late layout");
      }
      const proxy=new Proxy({amount:8},{get(t,k,r){return Reflect.get(t,k,r)*3;}});
      out.push(read(proxy));
      return out;
    })()"#,
    ]);
    assert_eq!(
        actual,
        json!([
            400,
            [156, 157, 158, 159],
            500,
            99,
            "TypeError",
            -5,
            501,
            ["set", "get", "get"],
            12,
            157,
            24
        ])
    );
}

#[test]
fn register_calls_preserve_receivers_construction_and_handler_unwind() {
    let actual = json(&[
        "eval",
        "--html",
        "<!doctype html>",
        "--script",
        r#"(()=>{
       const receiver={n:5,method(x){return this.n+x}};
       function strict(x){"use strict";return [this,x]}
       function loose(x){return [this===globalThis,typeof this,x]}
       const method=receiver.method, bound=method.bind(receiver), proxy=new Proxy(method,{apply(t,r,args){return Reflect.apply(t,{n:30},args)}});
       function invoke(f,x){return f(x)}
       class B{constructor(x){this.x=x}}
       class D extends B{constructor(...args){super(...args)}}
       class Replaced{constructor(){return {x:-3}}}
       function stop(x){if(x===21)throw new Error("stop");return x+1}
       const log=[];
       function forward(v){try{return stop(v)}catch(e){log.push(e.message);return -1}finally{if(v===21) log.push("end")}}
       let value;
       for(let i=0;i<160;i++){
         const a=invoke(strict,i);
         const b=invoke(loose,i);
         const x=receiver.method(i);
         const y=invoke(bound,i);
         const z=invoke(proxy,i);
         const q=new D(i);
         const obj=new Replaced();
         const r=forward(i);
         value=[a[0]===undefined,a[1],b,x,y,z,q.x,obj.x,r];
       }
       let fail;
       try{invoke(B,1)}catch(e){fail=e.name}
       return [value,log,fail,loose.call(2,1)[1],strict.call(2,1)[0]];
    })()"#,
    ]);
    assert_eq!(
        actual,
        json!([
            [
                true,
                159,
                [true, "object", 159],
                164,
                164,
                189,
                159,
                -3,
                160
            ],
            ["stop", "end"],
            "TypeError",
            "object",
            2
        ])
    );
}

#[test]
fn register_call_results_respect_short_circuits_lexical_this_and_coercion() {
    let actual = json(&[
        "eval",
        "--html",
        "<!doctype html>",
        "--script",
        r#"(()=>{
      let steps=0;
      function tick(x){steps++;return x}
      function dropped(x){tick(x);tick(x+1);if(x>64)return;return x}
      function bit(n){return (n&8)?(n<12?2:3):1}
      function count(a,b,c){return [(a||b)??5,a&&c,b??c,arguments.length]}
      const obj={tag:"ok",run(){return (x,y)=>[this.tag,x,y]}};
      const closure=obj.run();
      let values;
      for(let i=0;i<90;i++){
        dropped(i);
        values=[dropped(i),bit(i),count(false,null,i),closure(i)];
      }
      const calls=[];
      const v={valueOf(){calls.push(1);return 11}};
      let bad;
      try{bit(4n)}catch(e){bad=e.name}
      return [steps,values,bit(v),calls,bad,bit(-1)];
    })()"#,
    ]);
    assert_eq!(
        actual,
        json!([
            360,
            [null, 3, [5, false, 89, 3], ["ok", 89, null]],
            2,
            [1, 1],
            "TypeError",
            2
        ])
    );
}

#[test]
fn wide_call_operands_and_async_frames_share_return_semantics() {
    let actual = json(&[
        "eval",
        "--html",
        "<!doctype html>",
        "--script",
        r#"(async()=>{
       const names=Array.from({length:267},(_,i)=>'p'+i);
       const many=Function(...names,"return p0+p253+p254+p266");
       const wrapper=Function("f","return f("+names.map((_,i)=>i).join(",")+")");
       async function go(x){return (await Promise.resolve(x))+1}
       function* seq(x){yield x;return x+1}
       let out;
       for(let i=0;i<40;i++){
         const it=seq(i);
         out=[wrapper(many),await go(i),it.next().value,it.next().value];
       }
       return out;
    })()"#,
    ]);
    assert_eq!(actual, json!([773, 40, 39, 40]));
}

#[test]
fn detached_subtrees_keep_handles_ranges_and_listener_identity() {
    let proc=Command::new(env!("CARGO_BIN_EXE_crowser"))
        .env("CATPAW_RENDER_STATS","1")
        .args(["eval","--html","<main></main>","--script",r#"
         (async()=>{
           const host=document.querySelector('main');
           const markup=i=>Array.from({length:640},(_,k)=>'<section data-x="'+k+'"><b>'+i+'-'+k+'</b><!--end--><i>label</i></section>').join('');
           host.innerHTML=markup(1);
           const list=host.querySelectorAll('section'), kept=list[531], focus=kept.firstChild.firstChild;
           const meta=new WeakMap([[kept,17]]);
           let clicks=0; kept.addEventListener('click',()=>clicks++);
           let records;
           const observer=new MutationObserver(entries=>{records=entries;observer.disconnect()});
           observer.observe(host,{childList:true});
           host.replaceChildren();
           const range=document.createRange();range.selectNodeContents(focus);
           await new Promise(done=>setTimeout(done,0));
           host.innerHTML=markup(2);
           const text=list[534].firstChild.firstChild;
           const out=[list.length,meta.get(list[531]),records[0].removedNodes[531]===kept,kept.firstChild.firstChild===focus,
             range.toString(),text.data,kept.lastChild.previousSibling.data,host.children[531]!==kept];
           host.appendChild(kept);
           kept.firstChild.textContent="restored";
           kept.setAttribute("data-x","new");
           kept.click();
           out.push(host.lastElementChild===kept,clicks,kept.textContent,focus.data,host.children[531].getAttribute("data-x"));
           return out;
         })()
        "#]).output().unwrap();
    assert!(
        proc.status.success(),
        "{}",
        String::from_utf8_lossy(&proc.stderr)
    );
    let out: serde_json::Value = serde_json::from_slice(&proc.stdout).unwrap();
    assert_eq!(
        out,
        json!([
            640,
            17,
            true,
            true,
            "1-531",
            "1-534",
            "end",
            true,
            true,
            1,
            "restoredlabel",
            "1-531",
            "531"
        ])
    );
    assert!(String::from_utf8_lossy(&proc.stderr).contains("detached nodes packed"));
}

#[test]
fn range_insert_checks_hierarchy_before_splitting_text_or_detaching_nodes() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><article><p>abc</p></article>"#,
        "--script",
        r#"(()=>{
       const paragraph=document.querySelector("p"), text=paragraph.firstChild, outer=paragraph.parentElement;
       const r=document.createRange();
       r.setStart(text,1);r.setEnd(text,2);
       const log=[];
       const watch=new MutationObserver(()=>{});
       watch.observe(document,{subtree:true,childList:true,characterData:true});
       for(const n of [text,paragraph,outer,document]){
         try{r.insertNode(n)}catch(e){log.push(e.name)}
       }
       log.push(watch.takeRecords().length,text.data,r.toString(),text.nextSibling===null,outer.isConnected,paragraph.isConnected);
       r.collapse(true);
       r.insertNode(document.createElement("i"));
       log.push(paragraph.innerHTML,r.startOffset,r.endOffset);
       return log;
       })()"#,
    ]);
    assert_eq!(
        out,
        json!([
            "HierarchyRequestError",
            "HierarchyRequestError",
            "HierarchyRequestError",
            "HierarchyRequestError",
            0,
            "abc",
            "b",
            true,
            true,
            true,
            "a<i></i>bc",
            1,
            2
        ])
    );
}

#[test]
fn child_calls_rethrow_the_same_dom_exception_without_reading_author_getters() {
    let out = json(&[
        "eval",
        "https://example.org/",
        "--html",
        "<!doctype html><iframe></iframe>",
        "--script",
        r#"(()=>{
        const w=frames[0];
        w.eval("window.err=new DOMException('bad','InvalidStateError'); window.boom=()=>{throw err}; window.data={get x(){throw err},set x(v){throw err}}; window.reads=0; window.impersonator=()=>{throw {get name(){reads++},get message(){reads++}}}; window.r=document.createRange(); window.t=document.body.appendChild(document.createTextNode('abc')); r.setStart(t,1); r.setEnd(t,2); window.wrap=document.body");
        const err=w.err, out=[];
        for(const fn of [()=>w.boom(),()=>w.data.x,()=>{w.data.x=1}]){
          try{fn()}catch(e){out.push(e===err,e instanceof w.DOMException,e.name,e.code)}
        }
        try{w.impersonator()}catch(e){}
        out.push(w.reads);
        try{w.r.insertNode(w.wrap)}catch(e){out.push(e instanceof w.DOMException,e.name,e.code)}
        out.push(w.t.data,w.r.toString());
        return out;
        })()"#,
    ]);
    assert_eq!(
        out,
        json!([
            true,
            true,
            "InvalidStateError",
            11,
            true,
            true,
            "InvalidStateError",
            11,
            true,
            true,
            "InvalidStateError",
            11,
            0,
            true,
            "HierarchyRequestError",
            3,
            "abc",
            "b"
        ])
    );
}

#[test]
fn sibling_realm_nodes_compare_structure_without_confusing_equal_local_handles() {
    let out = json(&[
        "eval",
        "https://example.org/",
        "--html",
        "<!doctype html><iframe></iframe><iframe></iframe>",
        "--script",
        r#"(()=>{
        const a=frames[0],b=frames[1],setup="document.body.innerHTML='<p class=item><i>first</i><!--note-->last</p>'; window.target=document.body.firstChild; window.r=document.createRange();r.selectNodeContents(target); window.frag=r.cloneContents()";
        a.eval(setup); b.eval(setup);
        const x=a.target, y=b.target, p=document.createElement("p");
        p.className="item";p.innerHTML="<i>first</i><!--note-->last";
        const values=[x.isEqualNode(y),x.isSameNode(y),x.contains(y),x.isSameNode(x),x.contains(x.firstChild),
            p.isEqualNode(x),y.isEqualNode(p),a.frag.isEqualNode(b.frag)];
        y.setAttribute("id","other");values.push(x.isEqualNode(y));
        y.removeAttribute("id");y.firstChild.textContent="later";values.push(x.isEqualNode(y));
        return values;
    })()"#,
    ]);
    assert_eq!(
        out,
        json!([
            true, false, false, true, true, true, true, true, false, false
        ])
    );
}

#[test]
fn compact_wasm_exports_preserve_validation_and_expanded_limits() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html>",
        "--script",
        r#"(async()=>{
      const W=WebAssembly;
      function u(n){
        const out=[];
        do{const low=n&127;n>>>=7;out.push(low|(n?128:0))}while(n);
        return out;
      }
      const section=(id,v)=>[id,...u(v.length),...v];
      const module=(n,invalid=false)=>new Uint8Array([
        0,97,115,109,1,0,0,0,
        ...section(1,[1,96,0,1,127]),
        ...section(3,[...u(n),...Array(n).fill(0)]),
        ...section(7,[1,1,102,0,...u(n-1)]),
        ...section(10,[...u(n),...Array.from({length:n},(_,i)=>[4,0,invalid&&i===n-1?66:65,7,11]).flat()])
      ]);
      const valid=module(256), invalid=module(256,true);
      const m=new W.Module(valid), i=new W.Instance(m);
      const other=await W.instantiate(valid);
      const out=[W.validate(valid),i.exports.f(),other.instance.exports.f(),W.validate(invalid)];
      for(const b of [invalid,module(520)]){
        try{new W.Module(b);out.push("unexpected")}catch(e){out.push(e instanceof W.CompileError)}
      }
      return out;
    })()"#,
    ]);
    assert_eq!(out, json!([true, 7, 7, false, true, true]));
}

#[test]
fn lexical_disposal_precedes_return_and_preserves_lifo_and_error_order() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html>",
        "--script",
        r#"(()=>{
      const log=[];
      const make=label=>({label,get [Symbol.dispose](){
        log.push("acquire "+this.label);
        return function(){log.push("release "+this.label)};
      }});
      function f() {
        using outer=make("a"), another=make("b");
        Object.defineProperty(another,Symbol.dispose,{value(){log.push("late")}});
        {
          using c=make("c");
          try{c=1}catch(e){log.push(e.name)}
          log.push("body");
          return 41;
        }
      }
      log.push(f());
      const fail=message=>({[Symbol.dispose](){throw message}});
      try {
        using a=fail("first"),b=fail("second");
        throw "body";
      } catch(e) {
        log.push(e instanceof SuppressedError,e.error,e.suppressed.error,e.suppressed.suppressed);
      }
      try { using missing=3; } catch(e) {log.push(e.name)}
      let using=42;log.push(using);
      return log;
    })()"#,
    ]);
    assert_eq!(
        out,
        json!([
            "acquire a",
            "acquire b",
            "acquire c",
            "TypeError",
            "body",
            "release c",
            "release b",
            "release a",
            41,
            true,
            "first",
            "second",
            "body",
            "TypeError",
            42
        ])
    );
}

#[test]
fn asynchronous_using_keeps_lexical_slots_and_awaits_before_leaving() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html>",
        "--script",
        r#"(async()=>{
      const log=[];
      async function f() {
        await using x=null;
        using y={ [Symbol.dispose](){log.push("sync");} };
        await using z={ [Symbol.asyncDispose](){log.push("async");return Promise.resolve().then(()=>log.push("done"))} };
        log.push(x===null);
        return 7;
      }
      log.push(await f());
      try{
        await using x={ [Symbol.asyncDispose](){return Promise.reject("dispose")} };
        throw "app";
      }catch(e){log.push(e instanceof SuppressedError,e.error,e.suppressed)}
      for(let i=0;i<3;i++){
        using x={ [Symbol.dispose](){log.push(i)} };
        if(i===0)continue;
        break;
      }
      log.push(await (async()=>{await using e=null;return e===null})());
      return log;
    })()"#,
    ]);
    assert_eq!(
        out,
        json!([
            true, "async", "done", "sync", 7, true, "dispose", "app", 0, 1, true
        ])
    );
}

#[test]
fn resource_declarations_preserve_identifier_and_line_terminator_rules() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html>",
        "--script",
        r#"(()=>{
       let value=3, using=2;
       using = value + using;
       let seen=[];
       for(let i=0;i<2;i++){
          using unit = {[Symbol.dispose](){seen.push(i)}};
          if(i===0)continue;
          seen.push(8);
       }
       {
           using
           value=13;
       }
       const f=Function("p","\n  using x = p;\nreturn x");
       return [using,value,seen,f(null)];
    })()"#,
    ]);
    assert_eq!(out, json!([5, 13, [0, 8, 1], null]));
}

#[test]
fn resources_dispose_at_the_right_loop_boundary_and_reject_invalid_scopes() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html>",
        "--script",
        r#"(async()=>{
        const order=[], make=k=>({k,[Symbol.dispose](){order.push("d"+k)}});
        for (using of = null;;) break;
        for (await using of = null;;) break;
        for (await using of of [null]) {if(of!==null)throw Error("binding");}
        let using; for (using of [7]) {if(using!==7)throw Error("assignment");}
        for(using outer=make(0);outer.k<2;outer.k++)order.push(outer.k);
        for (using item of [make(3),make(4)]) {
            order.push(item.k);
            if(item.k===3)continue;
            try{item=null}catch(e){order.push(e.name)}
            break;
        }
        for await (await using e of [make(5),make(6)])order.push(e.k);
        for(const invalid of ["using x=null;","switch(1){case 1: using t=null;}","for(using x in {}){}"]){
            try {eval(invalid)} catch(e){order.push(e.name)}
        }
        return order;
    })()"#,
    ]);
    assert_eq!(
        out,
        json!([
            0,
            1,
            "d0",
            3,
            "d3",
            4,
            "TypeError",
            "d4",
            5,
            "d5",
            6,
            "d6",
            "SyntaxError",
            "SyntaxError",
            "SyntaxError"
        ])
    );
}

#[test]
fn webnn_cpu_graph_runs_broadcast_arithmetic_reductions_and_views() {
    let out = json(&[
        "eval",
        "https://example.org/apps",
        "--html",
        "<!doctype html>",
        "--script",
        r#"(async()=>{
        const c=await navigator.ml.createContext({accelerated:false}), b=new MLGraphBuilder(c);
        const desc={dataType:"float32",shape:[2,3]};
        const a=b.input("features",desc), bias=new Float32Array([1,-1,4]);
        const offset=b.constant({dataType:"float32",shape:[3]},bias);
        bias.fill(0);
        const z=b.relu(b.add(a,offset));
        const r=b.reduceMean(z,{axes:[1]});
        const parts=b.split(b.transpose(z),[1,2]);
        const swapped=b.concat([parts[1],parts[0]],0);
        const graph=await b.build({r,swapped});
        const source=await c.createTensor({...desc,writable:true});
        const means=await c.createTensor({...r,shape:r.shape,dataType:r.dataType,readable:true});
        const values=await c.createTensor({shape:swapped.shape,dataType:"float32",readable:true});
        c.writeTensor(source,new Float32Array([-1,4,2,2,-8,-1]));
        c.dispatch(graph,{features:source},{r:means,swapped:values});
        const target=new Float32Array(8).fill(-7);
        await c.readTensor(values,target.subarray(1,7));
        const out=[c.accelerated,r.shape,Array.from(new Float32Array(await c.readTensor(means))),Array.from(target)];
        try{b.relu(a)}catch(e){out.push(e.name)}
        c.destroy();
        await c.lost;
        try{await c.readTensor(means)}catch(e){out.push(e.name)}
        return out;
    })()"#,
    ]);
    assert_eq!(
        out,
        json!([
            false,
            [2],
            [3, 2],
            [-7, 3, 0, 6, 3, 0, 3, -7],
            "InvalidStateError",
            "InvalidStateError"
        ])
    );
}

#[test]
fn webnn_context_isolation_labels_and_failed_dispatch_are_observable() {
    let out = json(&[
        "eval",
        "https://example.org/apps",
        "--html",
        "<!doctype html>",
        "--script",
        r#"(async()=>{
        const c=await navigator.ml.createContext(), other=await navigator.ml.createContext();
        const b=new MLGraphBuilder(c), otherBuilder=new MLGraphBuilder(other);
        const d={dataType:"float16",shape:[2]},a=b.input("a",d);
        const log=[navigator.ml===navigator.ml,a instanceof MLOperand,Object.isFrozen(a.shape)];
        try{b.add(a,otherBuilder.input("b",d))}catch(e){log.push(e.name)}
        try{b.reduceMean(a,{axes:[0,0],label:"duplicate"})}catch(e){log.push(e.message.includes("[duplicate]"))}
        try{b.input("bad",{...d,shape:[4294967295,4294967295]})}catch(e){log.push(e.name)}
        const graph=await b.build({out:b.mul(a,b.constant("float16",2))});
        const t=await c.createTensor({...d,readable:true,writable:true});
        const result=await c.createTensor({...d,readable:true});
        c.writeTensor(t,new Float16Array([1.5,-4.5]));
        try{c.dispatch(graph,{a:t},{out:t})}catch(e){log.push(e.name)}
        c.dispatch(graph,{a:t},{out:result});
        log.push(Array.from(new Float16Array(await c.readTensor(result))));
        t.destroy();
        try{c.writeTensor(t,new Uint8Array(4))}catch(e){log.push(e.name)}
        return log;
    })()"#,
    ]);
    assert_eq!(
        out,
        json!([
            true,
            true,
            true,
            "TypeError",
            true,
            "TypeError",
            "TypeError",
            [3, -9],
            "InvalidStateError"
        ])
    );
}

#[test]
fn webnn_is_not_exposed_on_plain_http_origins() {
    let out = json(&[
        "eval",
        "http://example.org/plain",
        "--html",
        "<!doctype html>",
        "--script",
        "[typeof navigator.ml,typeof MLGraphBuilder]",
    ]);
    assert_eq!(out, json!(["undefined", "undefined"]));
}

#[test]
fn webnn_capability_dictionaries_are_independent() {
    let result = json(&[
        "eval",
        "https://example.org/ml",
        "--html",
        "<!doctype html>",
        "--script",
        r#"(async()=>{
        const ctx=await navigator.ml.createContext({accelerated:false}),a=ctx.opSupportLimits();
        const expected=a.add.a.dataTypes.slice(),rank=a.add.a.rankRange.max;
        a.add.a.rankRange.max=1;
        a.add.a.dataTypes.length=0;
        const b=ctx.opSupportLimits();
        return [b!==a,b.add.a!==a.add.a,b.add.a.rankRange.max===rank,JSON.stringify(expected)===JSON.stringify(b.add.a.dataTypes)];
    })()"#,
    ]);
    assert_eq!(result, json!([true, true, true, true]));
}

#[test]
fn webnn_batched_products_and_affine_terms_use_real_tensor_data() {
    let out = json(&[
        "eval",
        "https://example.org/ml",
        "--html",
        "<!doctype html>",
        "--script",
        r#"(async()=>{
        const ctx=await navigator.ml.createContext({accelerated:false}), b=new MLGraphBuilder(ctx);
        const constant=(shape,data)=>b.constant({shape,dataType:"float32"},new Float32Array(data));
        const a=constant([2,2,3],[1,2,3,4,5,6,-1,-2,-3,1,2,0]);
        const weights=constant([3,2],[1,0,0,1,1,1]);
        const batch=b.matmul(a,weights);
        const gemm=b.gemm(weights,weights,{aTranspose:true,alpha:2,beta:0.5,c:constant([2],[2,-2])});
        const graph=await b.build({batch,gemm});
        const output=op=>ctx.createTensor({dataType:"float32",readable:true,shape:op.shape});
        const r={batch:await output(batch),gemm:await output(gemm)};
        ctx.dispatch(graph,{},r);
        const read=async t=>Array.from(new Float32Array(await ctx.readTensor(t)));
        return [batch.shape,await read(r.batch),gemm.shape,await read(r.gemm)];
    })()"#,
    ]);
    assert_eq!(
        out,
        json!([
            [2, 2, 2],
            [4, 5, 10, 11, -4, -5, 1, 2],
            [2, 2],
            [5, 1, 3, 3]
        ])
    );
}
#[test]
fn webnn_spatial_and_normalization_operators_combine_in_a_graph() {
    let out = json(&[
        "eval",
        "https://example.org/ml",
        "--html",
        "<!doctype html>",
        "--script",
        r#"(async()=>{
        const ctx=await navigator.ml.createContext(), b=new MLGraphBuilder(ctx);
        const constant=(shape,data)=>b.constant({shape,dataType:"float32"},new Float32Array(data));
        const x=constant([1,3,3,1],[1,2,3,4,5,6,7,8,9]);
        const f=constant([2,2,1,1],[1,0,0,1]);
        const y=b.conv2d(x,f,{inputLayout:"nhwc",filterLayout:"hwio",bias:constant([1],[1])});
        const pool=b.averagePool2d(y,{layout:"nhwc"});
        const norm=b.batchNormalization(y,constant([1],[9]),constant([1],[4]),{axis:3,epsilon:0});
        const up=b.convTranspose2d(y,f,{inputLayout:"nhwc",filterLayout:"hwoi"});
        const graph=await b.build({y,pool,norm,up});
        const outputs={};
        for(const [key,op]of Object.entries({y,pool,norm,up})){
          outputs[key]=await ctx.createTensor({dataType:"float32",shape:op.shape,readable:true});
        }
        ctx.dispatch(graph,{},outputs);
        return Promise.all(Object.values(outputs).map(async t=>Array.from(new Float32Array(await ctx.readTensor(t)))));
    })()"#,
    ]);
    assert_eq!(
        out,
        json!([
            [7, 9, 13, 15],
            [11],
            [-1, 0, 2, 3],
            [7, 9, 0, 13, 22, 9, 0, 13, 15]
        ])
    );
}

#[test]
fn webnn_grouped_filters_and_padded_extent_checks() {
    let out = json(&[
        "eval",
        "https://example.org/ml",
        "--html",
        "<!doctype html>",
        "--script",
        r#"(async()=>{
        const c=await navigator.ml.createContext(),b=new MLGraphBuilder(c);
        const v=(shape,data)=>b.constant({shape,dataType:"float32"},new Float32Array(data));
        const input=v([1,2,1,1],[3,4]), kernel=v([2,1,1,1],[2,3]);
        const result=b.convTranspose2d(input,kernel,{groups:2});
        const out=[];
        for(const options of [{strides:[1,2]},{dilations:[2,1]},{padding:[16384,16384,16384,16384]}]){
            try{b.conv2d(input,kernel,{groups:2,...options})}catch(e){out.push(e.name)}
        }
        const g=await b.build({result});
        const output=await c.createTensor({readable:true,dataType:"float32",shape:result.shape});
        c.dispatch(g,{},{result:output});
        out.push(Array.from(new Float32Array(await c.readTensor(output))));
        const other=new MLGraphBuilder(c);
        const a=other.input("x",{dataType:"float32",shape:[1,3,2,2]});
        const w=other.input("w",{dataType:"float32",shape:[3,1,1,1]});
        const uneven=other.convTranspose2d(a,w,{groups:2});
        out.push(uneven.shape);
        try{await other.build({uneven})}catch(e){out.push(e.name)}
        return out;
    })()"#,
    ]);
    assert_eq!(
        out,
        json!([
            "TypeError",
            "TypeError",
            "TypeError",
            [6, 12],
            [1, 2, 2, 2],
            "NotSupportedError"
        ])
    );
}

#[test]
fn webnn_pooling_preserves_integer_extrema_and_rejects_empty_windows() {
    let out = json(&[
        "eval",
        "https://example.org/ml",
        "--html",
        "<!doctype html>",
        "--script",
        r#"(async()=>{
        const c=await navigator.ml.createContext(),b=new MLGraphBuilder(c);
        const x=b.constant({dataType:"uint32",shape:[1,1,1,5]},new Uint32Array([1,4294967294,0,3,4]));
        const y=b.maxPool2d(x,{windowDimensions:[1,2]}),out=[];
        for(const options of [
          {padding:[0,1,0,0]},
          {windowDimensions:[2,2],dilations:[2,1],padding:[1,1,0,0]},
          {windowDimensions:[1,3],padding:[0,0,1,1],strides:[1,3],outputShapeRounding:"ceil"},
        ]){
            try{b.maxPool2d(x,options)}catch(e){out.push(e.name)}
        }
        const g=await b.build({y}),readable=await c.createTensor({readable:true,shape:y.shape,dataType:y.dataType});
        c.dispatch(g,{},{y:readable});
        return [...out,Array.from(new Uint32Array(await c.readTensor(readable)))];
    })()"#,
    ]);
    assert_eq!(
        out,
        json!([
            "TypeError",
            "TypeError",
            "TypeError",
            [4294967294u32, 4294967294u32, 3, 4]
        ])
    );
}

#[test]
fn webnn_indexing_roundtrips_negative_positions_and_block_quantization() {
    let out = json(&[
        "eval",
        "https://example.org/ml",
        "--html",
        "<!doctype html>",
        "--script",
        r#"(async()=>{
        const ctx=await navigator.ml.createContext(), b=new MLGraphBuilder(ctx);
        const input=(shape,data)=>b.constant({shape,dataType:"float32"},new Float32Array(data));
        const index=(shape,data)=>b.constant({shape,dataType:"int32"},new Int32Array(data));
        const x=input([2,3],[1,2,3,4,5,6]), i=index([2,2],[1,-1,0,0]);
        const selected=b.gatherND(x,i);
        const changed=b.scatterND(x,i,input([2],[8,9]));
        const picked=b.gatherElements(x,index([2,2],[-1,0,1,-2]),{axis:1});
        const scale=input([2,1],[0.5,2]);
        const zero=b.constant({shape:[2,1],dataType:"int8"},new Int8Array([2,-1]));
        const back=b.dequantizeLinear(b.quantizeLinear(x,scale,zero),scale,zero);
        const operations={selected,changed,picked,back};
        const graph=await b.build(operations), outputs={};
        for (const [k,v]of Object.entries(operations))outputs[k]=await ctx.createTensor({shape:v.shape,dataType:v.dataType,readable:true});
        ctx.dispatch(graph,{},outputs);
        return Promise.all(Object.values(outputs).map(async v=>Array.from(new Float32Array(await ctx.readTensor(v)))));
    })()"#,
    ]);
    assert_eq!(
        out,
        json!([[6, 1], [9, 2, 3, 4, 5, 8], [3, 1, 5, 5], [1, 2, 3, 4, 4, 6]])
    );
}

#[test]
fn webnn_recurrence_and_bilinear_resampling_use_the_declared_axes() {
    let out = json(&[
        "eval",
        "https://example.org/ml",
        "--html",
        "<!doctype html>",
        "--script",
        r#"(async()=>{
        const c=await navigator.ml.createContext(), b=new MLGraphBuilder(c);
        const v=(shape,data)=>b.constant({shape,dataType:"float32"},new Float32Array(data));
        const [hidden,seq]=b.gru(v([2,1,1],[1,3]),v([1,3,1],[0,0,1]),v([1,3,1],[0,0,0]),2,1,{returnSequence:true,activations:["sigmoid","relu"]});
        const [h,state]=b.lstmCell(v([1,1],[3]),v([4,1],[1,1,1,1]),v([4,1],[0,0,0,0]),v([1,1],[0]),v([1,1],[1]),1,{activations:["relu","relu","relu"]});
        const img=b.resample2d(v([1,1,2,2],[0,2,6,8]),{mode:"linear",sizes:[3,3]});
        const ops={hidden,seq,h,state,img}, graph=await b.build(ops), out={};
        for (const [k,s]of Object.entries(ops))out[k]=await c.createTensor({shape:s.shape,dataType:"float32",readable:true});
        c.dispatch(graph,{},out);
        return Promise.all(Object.values(out).map(async t=>Array.from(new Float32Array(await c.readTensor(t)))));
    })()"#,
    ]);
    assert_eq!(
        out,
        json!([[1.75], [0.5, 1.75], [36], [12], [0, 1, 2, 3, 4, 5, 6, 7, 8]])
    );
}

#[test]
fn webnn_both_directions_keep_the_input_time_axis_and_resample_ties_go_lower() {
    let out = json(&[
        "eval",
        "https://example.org/ml",
        "--html",
        "<!doctype html>",
        "--script",
        r#"(async()=>{
        const c=await navigator.ml.createContext(), b=new MLGraphBuilder(c);
        const v=(shape,data)=>b.constant({shape,dataType:"float32"},new Float32Array(data));
        const [hidden,sequence]=b.gru(v([2,1,1],[1,3]),v([2,3,1],[0,0,1,0,0,1]),v([2,3,1],[0,0,0,0,0,0]),
            2,1,{direction:"both",returnSequence:true,activations:["sigmoid","relu"]});
        const x=v([1,1,4,1],[6,4,3,7]);
        const nearest=b.resample2d(x,{axes:[1,2],sizes:[1,3]});
        const entries={hidden,sequence,nearest},graph=await b.build(entries),out={};
        for(const [key,desc] of Object.entries(entries))
            out[key]=await c.createTensor({readable:true,shape:desc.shape,dataType:desc.dataType});
        c.dispatch(graph,{},out);
        return Promise.all(Object.values(out).map(async t=>Array.from(new Float32Array(await c.readTensor(t)))));
    })()"#,
    ]);
    assert_eq!(
        out,
        json!([[1.75, 1.25], [0.5, 1.25, 1.75, 1.5], [6, 4, 7]])
    );
}

#[test]
fn ordinary_constructors_revalidate_fields_and_ancestor_descriptors() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html>",
        "--script",
        r#"(()=>{
       function Model(id,name,meta) {
         "use strict";
         this.id=id;this.name=name;this.left=this.right=null;
         this.level=0;this.active=true;this.meta=meta;this.rate=1.5;
       }
       const base={}, proto=Model.prototype;
       Object.setPrototypeOf(proto,base);
       let a;
       for(let i=0;i<200;i++)a=new Model(i,"before",i+1);
       const log=[a.id,a.name,a.meta,a.rate,Object.keys(a),a instanceof Model];
       Object.defineProperty(base,"name",{configurable:true,set(v){
         log.push(this.id,v,Object.keys(this).join(","));
         Object.defineProperty(this,"name",{value:v.toUpperCase(),enumerable:true});
       }});
       const b=new Model(7,"after",17); log.push(b.name);
       delete base.name;
       const saved=new Model(9); log.push("meta" in saved,saved.meta===undefined);
       Object.defineProperty(proto,"level",{value:9,writable:false,configurable:true});
       try{new Model(8)}catch(e){log.push(e.name)}
       delete proto.level;
       const target={};
       Model.call(target,13,"normal",42);log.push(target.id,target.name);
       const desc=Object.getOwnPropertyDescriptor(new Model(11),"id");
       return [...log,desc.value,desc.enumerable,desc.writable,desc.configurable];
    })()"#,
    ]);
    assert_eq!(
        out,
        json!([
            199,
            "before",
            200,
            1.5,
            [
                "id", "name", "right", "left", "level", "active", "meta", "rate"
            ],
            true,
            7,
            "after",
            "id",
            "AFTER",
            true,
            true,
            "TypeError",
            13,
            "normal",
            11,
            true,
            true,
            true
        ])
    );
}
#[test]
fn ordinary_constructor_fallback_preserves_new_target_and_side_effect_order() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html>",
        "--script",
        r#"(()=>{
        const log=[];
        function Point(a,b,c){this.x=a;this.y=b;this.z=c;this.color="red"}
        for(let i=0;i<100;i++)new Point(i,0,0);
        const external=new Proxy(function Target(){},{get(t,key,receiver){
          if(key==="prototype"){
            log.push("prototype");
            return {set y(value){log.push(this.x,value)}};
          }
          return Reflect.get(t,key,receiver);
        }});
        const p=Reflect.construct(Point,[1,2,3],external);
        log.push(p.x,p.y===undefined,p.z,p.color);
        let count=0;
        function Dynamic(x){this.a=x;this.b=++count;this.c=x;return x>0?{d:x}:this;}
        const obj=new Dynamic(7);log.push(count,obj.d);
        function Recursive(){this.a=2;this.b=this;this.c=false;}
        const self=new Recursive();log.push(self===self.b);
        return log;
    })()"#,
    ]);
    assert_eq!(
        out,
        json!(["prototype", 1, 2, 1, true, 3, "red", 1, 7, true])
    );
}

#[test]
fn literal_templates_snapshot_left_to_right_without_retaining_values_or_aliasing_locals() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html>",
        "--script",
        r#"(()=>{
        let calls=0;
        function make(a,b) {
            let v=a;
            const o={before:v, clear:null, on:true, x:(calls++,v=b),
                copy:v, literal:"hi", whole:-7, decimal:1.75, v, again:v, empty:false};
            v="after";
            return [o,v,b===o.v,a===o.before];
        }
        let first;
        for(let i=0;i<150;i++)first=make({id:i},"q");
        const second=make("alpha","beta");
        second[0].literal="other";
        function dynamic(a){with({a:42})return {x:a,a,ok:true};}
        function duplicate(a){return {k:a,m:4,k:7};}
        return [calls,first,second[0].before,second[0].again,first[0].literal,
            Object.keys(first[0]),dynamic(9),duplicate(5)];
    })()"#,
    ]);
    assert_eq!(
        out,
        json!([151,[{"before":{"id":149},"clear":null,"on":true,"x":"q","copy":"q","literal":"hi","whole":-7,"decimal":1.75,"v":"q","again":"q","empty":false},"after",true,true],"alpha","beta","hi",["before","clear","on","x","copy","literal","whole","decimal","v","again","empty"],{"x":42,"a":42,"ok":true},{"k":7,"m":4}])
    );
}

#[test]
fn literal_templates_preserve_suspension_and_propagate_abrupt_completions() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html>",
        "--script",
        r#"(async()=>{
        const log=[];
        async function run(a){
            let x=a;
            const o={before:x, value:await Promise.resolve(x="resumed"), x, flag:true, i:7, after:x};
            return o;
        }
        function fail(){throw 11;}
        try{const b={a:log.push(1),b:null,c:fail(),d:log.push(2)};}catch(e){log.push(e)}
        return [log,await run(9)];
    })()"#,
    ]);
    assert_eq!(
        out,
        json!([[1,11],{"before":9,"value":"resumed","x":"resumed","flag":true,"i":7,"after":"resumed"}])
    );
}

#[test]
fn fast_local_ops_defer_getters_conversions_and_wide_operands_exactly_once() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html>",
        "--script",
        r#"(()=>{
        function move(a,b,n=1,on=true,v=null){
            if(on&&typeof a==="object")b.x=a.x;
            return [(n<<2)|3, n>>>1, v];
        }
        const from={x:7},to={x:0};
        for(let k=0;k<300;k++)move(from,to,k);
        const trace=[to.x,move(from,to),move(from,to,-3,false,0)];
        const target={set x(x){trace.push(x)}};
        const source={get x(){trace.push("read");return 18}};
        trace.push(move(source,target,{valueOf(){trace.push("num");return 2}}));
        let hits=0;
        const stop={valueOf(){hits++;return 3;}};
        let i=0;
        for(;i<stop;i++){}
        let neg=0;
        for(let j=2;j>=-2;j--)neg+=j;
        const limits=[NaN,-Infinity,Infinity,1n,"4"];
        trace.push(i,hits,neg,limits.map(v=>{if(v>2)return 1;if(v<=1)return -1;return 0;}));
        try{move(from,to,1n)}catch(e){trace.push(e.name)}
        // Force a wide read-cache index, even with narrow registers.
        const fields=Array.from({length:300},(_,i)=>"a.d"+i+";").join("");
        const copy=Function("a","b",fields+"b.x=a.x;return b");
        trace.push(copy(source,target)===target);
        return trace;
    })()"#,
    ]);
    assert_eq!(
        out,
        json!([
            7,
            [7, 0, null],
            [-9, 2147483646, 0],
            "read",
            18,
            "num",
            "num",
            [11, 1, null],
            3,
            4,
            0,
            [0, -1, 1, -1, 1],
            "TypeError",
            "read",
            18,
            true
        ])
    );
}

#[test]
fn primitive_arguments_between_same_origin_windows_do_not_use_array_iteration() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html>",
        "--script",
        r#"(async()=>{
    const calls=[],key=Symbol("key");
    window.receive=function(...args){
      calls.push(args[0],Object.is(args[1],-0),Number.isNaN(args[2]),args[3]===9017199254740993n,
        args[4]===null,args[5]===undefined,args[6]===key,args[7]);
      return args[6];
    };
    window.tokenForFrame=key;
    const child=document.createElement("iframe");
    const code='const p=parent; window.addEventListener("load",()=>{const result=p.receive(7,-0,NaN,9017199254740993n,null,undefined,p.tokenForFrame,"ready");document.body.dataset.sent=String(result===p.tokenForFrame)}); delete Array.prototype[Symbol.iterator]';
    child.srcdoc="<body><script>"+code+"<\/script>";
    await new Promise(done=>{child.onload=done;document.body.appendChild(child)});
    return [calls,child.contentDocument.body.dataset.sent,typeof Array.prototype[Symbol.iterator]];
})()"#,
    ]);
    assert_eq!(
        out,
        json!([
            [7, true, true, true, true, true, true, "ready"],
            "true",
            "function"
        ])
    );
}

#[test]
fn scroll_timelines_report_typed_progress_and_live_view_ranges() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html>",
        "--script",
        r#"(()=>{
    const box=document.createElement("div");
    box.style.cssText="width:100px;height:100px;overflow:auto";
    document.body.appendChild(box);
    box.innerHTML="<div style='height:180px'></div><div style='height:40px'></div><div style='height:280px'></div>";
    const child=box.children[1];
    const s=new ScrollTimeline({source:box}),v=new ViewTimeline({subject:child,inset:"10px 20px"});
    const list=[s instanceof AnimationTimeline, v instanceof ScrollTimeline,v.source===box,s.axis,s.duration.toString(),s.currentTime.value,v.startOffset.value,v.endOffset.value];
    box.scrollTop=120;
    list.push(s.currentTime.value,v.currentTime.value,v.getCurrentTime("entry").value,v.getCurrentTime("contain").value);
    child.remove();
    list.push(v.source,v.currentTime,new ScrollTimeline({source:null}).currentTime);
    for(const fn of [()=>new ViewTimeline({subject:{}}),()=>new ScrollTimeline({axis:"auto"}),()=>new ViewTimeline({subject:box,inset:"1em"})]){
        try{fn()}catch(e){list.push(e.name)}
    }
    return list;
})()"#,
    ]);
    assert_eq!(
        out,
        json!([
            true,
            true,
            true,
            "block",
            "100%",
            0,
            100,
            210,
            30,
            2000.0 / 110.0,
            50,
            -2000.0 / 30.0,
            null,
            null,
            null,
            "TypeError",
            "TypeError",
            "TypeError"
        ])
    );
}

#[test]
fn scroll_linked_effects_update_rendered_styles_before_frame_callbacks() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html><style>#box{overflow:auto;width:100px;height:100px}#pad{height:500px}#target{width:20px;height:7px}</style><div id=box><div id=pad></div></div><div id=target></div>",
        "--script",
        r#"(async()=>{
        const box=document.querySelector('#box'),target=document.querySelector('#target');
        const driver=new ScrollTimeline({source:box});
        const a=target.animate([{width:"40px"},{width:"120px"}],{timeline:driver,fill:"both"});
        const frame=()=>new Promise(resolve=>requestAnimationFrame(()=>resolve(target.offsetWidth)));
        const result=[a.timeline===driver,a.playState,a.currentTime.value,await frame()];
        box.scrollTop=200;
        result.push(await frame(),a.currentTime.value,a.effect.getComputedTiming().progress,
            a.effect.getComputedTiming().duration.toString(),a.effect.getTiming().duration,
            target.getAnimations()[0]===a);
        a.pause();
        box.scrollTop=300;
        result.push(await frame(),a.playState,a.currentTime.value);
        a.play();box.scrollTop=400;
        result.push(await frame(),a.currentTime.value);
        a.cancel();box.scrollTop=100;
        result.push(await frame(),a.playState,a.currentTime,target.getAnimations().length);
        return result;
    })()"#,
    ]);
    assert_eq!(
        out,
        json!([
            true, "running", 0, 40, 80, 50, 0.5, "100%", "auto", true, 80, "paused", 50, 100, 75,
            20, "idle", null, 0
        ])
    );
}

#[test]
fn scroll_timeline_axis_tracks_writing_mode_and_inactive_sources() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html><div id=source style='width:100px;height:100px;overflow:scroll'><div style='width:500px;height:500px'></div></div>",
        "--script",
        r#"(()=>{
        const source=document.getElementById("source");
        const axes=["x","y","block","inline"].map(axis=>new ScrollTimeline({source,axis}));
        const current=()=>axes.map(a=>a.currentTime?.value??null);
        const out=[new ScrollTimeline().source===document.scrollingElement,
            document.timeline instanceof DocumentTimeline,document.timeline.duration];
        source.scrollLeft=80;source.scrollTop=200;
        out.push(current());
        source.style.writingMode="vertical-rl";
        source.scrollLeft=-80;source.scrollTop=200;
        out.push(current());
        source.style.display="none";
        out.push(current());
        return out;
    })()"#,
    ]);
    assert_eq!(
        out,
        json!([
            true,
            true,
            null,
            [20, 50, 50, 20],
            [20, 50, 20, 50],
            [null, null, null, null]
        ])
    );
}

#[test]
fn standalone_effects_copy_keyframes_and_update_computed_style_live() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html><style>div{width:4px;height:7px}</style><div id=left></div><div id=right></div>",
        "--script",
        r#"(()=>{
      const first=document.getElementById("left"),second=document.getElementById("right");
      const e=new KeyframeEffect(first,[{width:"20px"},{width:"100px"}],{duration:1000,fill:"both"});
      const a=new Animation(e,document.timeline);
      const list=[a.playState,e instanceof AnimationEffect,a.effect===e,first.offsetWidth,e.getComputedTiming().localTime];
      a.currentTime=500;
      list.push(a.playState,first.offsetWidth,e.getComputedTiming().progress,first.getAnimations()[0]===a);
      const copy=new KeyframeEffect(e);
      const external=e.getKeyframes();external[0].width="500px";
      list.push(e.getKeyframes()[0].width);
      e.setKeyframes([{width:"40px"},{width:"120px"}]);
      list.push(first.offsetWidth,copy.getKeyframes()[0].width,copy.getComputedTiming().progress);
      e.updateTiming({duration:2000});
      list.push(first.offsetWidth,e.getComputedTiming().progress,e.getTiming().duration);
      e.target=second;
      list.push(first.offsetWidth,second.offsetWidth,first.getAnimations().length,second.getAnimations()[0]===a);
      a.cancel();
      list.push(second.offsetWidth,a.playState,e.getComputedTiming().progress,second.hasAttribute("style"));
      return list;
    })()"#,
    ]);
    assert_eq!(
        out,
        json!([
            "idle", true, true, 4, null, "paused", 60, 0.5, true, "20px", 80, "20px", null, 60,
            0.25, 2000, 4, 60, 0, true, 4, "idle", null, false
        ])
    );
}

#[test]
fn untargeted_effects_measure_fractional_iterations_and_reject_invalid_edits() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html>",
        "--script",
        r#"(()=>{
      const e=new KeyframeEffect(null,null,{duration:1000,delay:10,fill:"both",direction:"alternate",iterations:2.5});
      const a=new Animation(e);
      const result=[a.timeline===document.timeline,e.target,e.getComputedTiming().endTime];
      for(const ms of [0,510,1260,2510]){
        a.currentTime=ms;
        const t=e.getComputedTiming();
        result.push(t.progress,t.currentIteration);
      }
      for(const fn of [()=>e.updateTiming({delay:20,iterations:-1}),()=>e.setKeyframes([{offset:0.6},{offset:0.4}]),
        ()=>new KeyframeEffect(null,[],{duration:-Infinity}),()=>new Animation({})]){
        try{fn()}catch(err){result.push(err.name)}
      }
      result.push(e.getTiming().delay,e.getKeyframes().length);
      const other=new Animation(e,null);
      result.push(a.effect,other.effect===e,other.timeline);
      return result;
    })()"#,
    ]);
    assert_eq!(
        out,
        json!([
            true,
            null,
            2510,
            0,
            0,
            0.5,
            0,
            0.75,
            1,
            0.5,
            2,
            "TypeError",
            "TypeError",
            "TypeError",
            "TypeError",
            10,
            0,
            null,
            true,
            null
        ])
    );
}

#[test]
fn keyframe_processing_skips_unknown_getters_resolves_offsets_and_normalizes_css() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html>",
        "--script",
        r#"(()=>{
    const reads=[];
    const fields={};
    for(const k of ["width","displayUnknown","font-size","animation","left","transitionDelay","backgroundColor"]){
      Object.defineProperty(fields,k,{enumerable:true,get(){
        reads.push(k);
        return k==="backgroundColor"?["rgb(1,2,3)","red"]:["1.000px","2px"];
      }});
    }
    const e=new KeyframeEffect(null,fields);
    const [a,b]=e.getKeyframes();
    const result=[reads,a.offset,a.computedOffset,a.backgroundColor,b.computedOffset,a.left,b.width];
    e.setKeyframes([{offset:"calc(1 / 4)",easing:"EaSe-in",opacity:0},{offset:"75%",opacity:"1"}]);
    result.push(e.getKeyframes().map(k=>[k.offset,k.easing,k.opacity]));
    for(const frames of [[{offset:"12px"}],[{easing:"var(--timing)"}],{easing:"linear, ease",top:["1px","2px"]}]){
      try{e.setKeyframes(frames)}catch(error){result.push(error.name)}
    }
    result.push(e.getKeyframes().length);
    return result;
  })()"#,
    ]);
    assert_eq!(
        out,
        json!([
            ["backgroundColor", "left", "width"],
            null,
            0,
            "rgb(1, 2, 3)",
            1,
            "1px",
            "2px",
            [[0.25, "ease-in", "0"], [0.75, "linear", "1"]],
            "TypeError",
            "TypeError",
            "TypeError",
            2
        ])
    );
}

#[test]
fn property_indexed_keyframes_interpolate_gaps_after_explicit_offsets() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html>",
        "--script",
        r#"(()=>{
        const e=new KeyframeEffect(null,{left:["0px","10px","20px"],offset:[null,null,0.5]},Infinity);
        const list=[e.getTiming().duration===Infinity,e.getComputedTiming().activeDuration===Infinity];
        list.push(e.getKeyframes().map(k=>[k.offset,k.computedOffset]));
        e.setKeyframes({left:["0px","10px","20px"],offset:0.5});
        list.push(e.getKeyframes().map(k=>[k.offset,k.computedOffset]));
        e.pseudoElement="::HIGHLIGHT(colorName)";
        list.push(e.pseudoElement,Object.keys(AnimationEffect.prototype).includes("getTiming"));
        try{e.pseudoElement="::not-a-pseudo"}catch(error){list.push(error.name)}
        try{new KeyframeEffect(null,[],{composite:null})}catch(error){list.push(error.name)}
        return list;
    })()"#,
    ]);
    assert_eq!(
        out,
        json!([
            true,
            true,
            [[null, 0], [null, 0.25], [0.5, 0.5]],
            [[0.5, 0.5], [null, 0.75], [null, 1]],
            "::highlight(colorName)",
            true,
            "SyntaxError",
            "TypeError"
        ])
    );
}

#[test]
fn automatic_root_width_obeys_content_limits_before_resolving_margins() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html><div></div>",
        "--script",
        r#"(async()=>{
      const root=document.documentElement, width=innerWidth;
      const box=css=>{root.style.cssText=css;return root.getBoundingClientRect()};
      const a=box("min-width:100%;padding-right:100px");
      const x=new ScrollTimeline({source:root,axis:"inline"});
      const first=[a.width-width,root.scrollWidth-width,x.currentTime?.value];
      root.scrollLeft=75;
      await new Promise(requestAnimationFrame);
      first.push(root.scrollLeft,x.currentTime?.value);
      const b=box("min-width:100%;padding-right:100px;box-sizing:border-box");
      const c=box("max-width:280px;padding:10px;border:3px solid");
      const d=box("min-width:400px;max-width:200px");
      const e=box("max-width:50%;margin:0 auto");
      const f=box("min-width:100%;margin:0 30px");
      const w=root.scrollWidth-width;
      box("height:100vh;margin:10px 0 17px");
      return [first,b.width-width,c.width,d.width,e.width/width,e.left/width,f.width-width,f.left,w,root.scrollHeight-innerHeight];
    })()"#,
    ]);
    assert_eq!(
        out,
        json!([[100, 100, 0, 75, 75], 0, 306, 400, 0.5, 0.25, 0, 30, 60, 27])
    );
}

#[test]
fn webnn_reads_snapshot_writes_and_check_destroyed_or_detached_buffers_at_completion() {
    let out = json(&[
        "eval",
        "https://example.org/ml",
        "--html",
        "<!doctype html>",
        "--script",
        r#"(async()=>{
        const c=await navigator.ml.createContext();
        const desc={dataType:"uint8",shape:[3],writable:true,readable:true};
        const t=await c.createTensor(desc);
        c.writeTensor(t,new Uint8Array([1,2,3]));
        const saved=c.readTensor(t);
        c.writeTensor(t,new Uint8Array([4,5,6]));
        const log=[Array.from(new Uint8Array(await saved))];
        const dst=new ArrayBuffer(3),pending=c.readTensor(t,dst);
        dst.transfer();
        try{await pending}catch(e){log.push(e.name)}
        const p=c.readTensor(t);
        t.destroy();
        try{await p}catch(e){log.push(e.name)}
        const other=await c.createTensor(desc);
        const q=c.readTensor(other);
        c.destroy();
        try{await q}catch(e){log.push(e.name)}
        return log;
    })()"#,
    ]);
    assert_eq!(
        out,
        json!([
            [1, 2, 3],
            "TypeError",
            "InvalidStateError",
            "InvalidStateError"
        ])
    );
}

#[test]
fn webnn_preserves_integer_order_scalar_transforms_and_special_float_options() {
    let out = json(&[
        "eval",
        "https://example.org/ml",
        "--html",
        "<!doctype html>",
        "--script",
        r#"(async()=>{
        const c=await navigator.ml.createContext(), b=new MLGraphBuilder(c);
        const words=new BigUint64Array([9007199254740992n,9007199254740993n,9007199254740993n]);
        const arg=b.argMax(b.constant({dataType:"uint64",shape:[3]},words),0);
        const x=b.constant("float32",-2);
        const y=b.pad(b.tile(b.slice(x,[],[]),[]),[],[]);
        const bytes=b.constant({dataType:"float32",shape:[2]},new Uint8Array(new Float32Array([1,2]).buffer));
        const z=b.pad(bytes,[1],[1],{value:NaN});
        const infinite=b.clamp(bytes,{minValue:Infinity});
        const positive=b.prelu(x,bytes);
        const entries={arg,y,z,infinite,positive},graph=await b.build(entries),out={};
        for(const [k,v]of Object.entries(entries))out[k]=await c.createTensor({shape:v.shape,dataType:v.dataType,readable:true});
        c.dispatch(graph,{},out);
        const values=async key=>Array.from(new Float32Array(await c.readTensor(out[key])),String);
        const result=[graph.devices,Array.from(new Int32Array(await c.readTensor(out.arg))),await values("y"),await values("z"),await values("infinite"),await values("positive")];
        graph.destroy();
        try{c.dispatch(graph,{},out)}catch(e){result.push(e.name)}
        return result;
    })()"#,
    ]);
    assert_eq!(
        out,
        json!([
            ["cpu"],
            [1],
            ["-2"],
            ["NaN", "1", "2", "NaN"],
            ["Infinity", "Infinity"],
            ["-2", "-4"],
            "InvalidStateError"
        ])
    );
}

#[test]
fn deferred_static_imports_keep_the_namespace_inert_until_the_first_export_lookup() {
    let out = json(&[
        "eval",
        "https://example.org/modules",
        "--html",
        r#"<!doctype html>
      <script>window.events=[];</script>
      <script type="module">
        import defer * as a from "data:text/javascript,globalThis.events.push(%27dep%27)%3Bexport%20let%20count%3D7%3Bexport%20function%20inc()%7Bcount%2B%2B%3B%7Dexport%20function%20then()%7Bthrow%20Error(%27then%20called%27)%3B%7D";
        import defer * as b from "data:text/javascript,globalThis.events.push(%27dep%27)%3Bexport%20let%20count%3D7%3Bexport%20function%20inc()%7Bcount%2B%2B%3B%7Dexport%20function%20then()%7Bthrow%20Error(%27then%20called%27)%3B%7D";
        window.handles=[a,b];
        events.push(a===b,a[Symbol.toStringTag],typeof a.then,"then" in a,Reflect.set(a,"count",9));
      </script>"#,
        "--script",
        r#"(async()=>{
        const [a,b]=handles;
        const dynamic=await import.defer("data:text/javascript,globalThis.events.push(%27dep%27)%3Bexport%20let%20count%3D7%3Bexport%20function%20inc()%7Bcount%2B%2B%3B%7Dexport%20function%20then()%7Bthrow%20Error(%27then%20called%27)%3B%7D");
        events.push(a===dynamic);
        events.push(a.count);
        b.inc();
        events.push(a.count,Object.keys(a),Object.getPrototypeOf(a)===null);
        return events;
    })()"#,
    ]);
    assert_eq!(
        out,
        json!([
            true,
            "Deferred Module",
            "undefined",
            false,
            false,
            true,
            "dep",
            7,
            8,
            ["count", "inc"],
            true
        ])
    );
}

#[test]
fn deferred_imports_preserve_eager_order_and_stabilize_thrown_values() {
    let out = json(&[
        "eval",
        "https://example.org/modules",
        "--html",
        r#"<!doctype html>
      <script>window.events=[];</script>
      <script type="module">
        import defer * as delayed from "data:text/javascript,globalThis.events.push(%27sync%27)%3B%20export%20const%20k%3D5%3B";
        import "data:text/javascript,globalThis.events.push(%27early%27)%3B";
        import * as live from "data:text/javascript,globalThis.events.push(%27sync%27)%3B%20export%20const%20k%3D5%3B";
        events.push(live.k,delayed!==live,delayed.k);
      </script>"#,
        "--script",
        r#"(async()=>{
        const throwing=await import.defer('data:text/javascript,globalThis.events.push(11)%3Bthrow%20new%20RangeError()%3B');
        events.push(typeof throwing.then);
        let first;
        try{Object.keys(throwing)}catch(e){first=e;events.push(e.name)}
        try{"missing" in throwing}catch(e){events.push(e===first)}
        return events;
    })()"#,
    ]);
    assert_eq!(
        out,
        json!([
            "early",
            "sync",
            5,
            true,
            5,
            "undefined",
            11,
            "RangeError",
            true
        ])
    );
}

#[test]
fn dynamic_deferred_import_waits_for_async_dependencies_without_running_the_importer() {
    let out = json(&[
        "eval",
        "https://example.org/modules",
        "--html",
        "<!doctype html>",
        "--script",
        r#"(async()=>{
        window.events=[];
        const ns=await import.defer("data:text/javascript,import%20%7Bn%7D%20from%20%22data%3Atext%2Fjavascript%2Cawait%2520Promise.resolve()%253BglobalThis.events.push(%2527async%2527)%253Bexport%2520const%2520n%253D4%253B%22%3B%20globalThis.events.push(%27body%27)%3Bexport%20const%20value%3Dn%2B3%3B");
        events.push("loaded",ns[Symbol.toStringTag]);
        events.push(ns.value);
        const live=await import("data:text/javascript,import%20%7Bn%7D%20from%20%22data%3Atext%2Fjavascript%2Cawait%2520Promise.resolve()%253BglobalThis.events.push(%2527async%2527)%253Bexport%2520const%2520n%253D4%253B%22%3B%20globalThis.events.push(%27body%27)%3Bexport%20const%20value%3Dn%2B3%3B");
        events.push(live.value,live!==ns);
        return events;
    })()"#,
    ]);
    assert_eq!(
        out,
        json!(["async", "loaded", "Deferred Module", "body", 7, 7, true])
    );
}

#[test]
fn unhandled_rejections_are_tasks_and_late_handlers_fire_once_on_the_same_promise() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><script>
      window.seen=[];
      document.addEventListener("readystatechange",()=>seen.push(document.readyState));
      const reason={message:"later"};
      const p=Promise.reject(reason);
      const other=Promise.reject("handled");
      queueMicrotask(()=>{seen.push("microtask");other.catch(()=>{});});
      onload=()=>seen.push("load");
      window.finished=new Promise(resolve=>{
        addEventListener("unhandledrejection",e=>{
          seen.push([e.type,e.promise===p,e.reason===reason,e.cancelable,e.isTrusted]);
          e.preventDefault();
          setTimeout(()=>{p.catch(()=>{});p.catch(()=>{});seen.push("caught")},1);
        });
        addEventListener("rejectionhandled",e=>{
          seen.push([e.type,e.promise===p,e.reason===reason,e.cancelable,e.isTrusted]);
          resolve(seen);
        });
      });
    </script>"#,
        "--script",
        "finished",
    ]);
    assert_eq!(
        out,
        json!([
            "microtask",
            "interactive",
            ["unhandledrejection", true, true, true, true],
            "complete",
            "load",
            "caught",
            ["rejectionhandled", true, true, false, true]
        ])
    );
}
#[test]
fn listeners_can_suppress_or_handle_pending_rejections_in_the_same_notification() {
    let out = json(&[
        "eval",
        "--html",
        r#"<!doctype html><script>
      window.events=[];
      const p=Promise.reject("a"),q=Promise.reject("b");
      addEventListener("unhandledrejection",e=>{
        events.push(e.reason);e.preventDefault();
        p.catch(()=>{});q.catch(()=>{});
      });
      addEventListener("rejectionhandled",()=>events.push("late"));
    </script>"#,
        "--script",
        "new Promise(done=>setTimeout(()=>done(events),5))",
    ]);
    assert_eq!(out, json!(["a"]));
}

#[test]
fn detached_dom_records_keep_edited_text_handles_and_siblings_across_checkpoints() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html><main></main>",
        "--script",
        r#"(async()=>{
        const rows=[],host=document.querySelector("main"),long="xy".repeat(3000);
        for(let i=0;i<900;++i){
          const row=document.createElement("p");
          const text=document.createTextNode(i===8?long:"π"+i);
          const comment=document.createComment(i===7?long:"n"+i);
          row.append(text,comment,document.createTextNode(""),document.createTextNode("tail"));
          host.append(row);row.remove();
          rows.push([row,text,comment]);
        }
        await new Promise(resolve=>setTimeout(resolve,0));
        const check=rows.every(([row,text,note],i)=>row.firstChild===text&&
          text.data===(i===8?long:"π"+i)&&note.data===(i===7?long:"n"+i)&&
          text.nextSibling===note&&note.parentNode===row&&row.lastChild.previousSibling.data==="");
        await new Promise(resolve=>setTimeout(resolve,0));
        const [row,text,note]=rows[8];
        text.data="changed";
        host.append(row);
        return [check,row.parentNode===host,row.textContent,note.previousSibling===text,
          rows[7][2].data===long,rows[9][1].data,rows[900-1][0].isConnected];
    })()"#,
    ]);
    assert_eq!(
        out,
        json!([true, true, "changedtail", true, true, "π9", false])
    );
}

#[test]
fn bytes_modules_keep_raw_octets_and_do_not_share_the_text_or_script_cache_entry() {
    let out = json(&[
        "eval",
        "https://example.org/types",
        "--html",
        r#"<!doctype html>
       <script type="module">
         import first from "data:application/octet-stream,%EF%BB%BF%61%00%FF%80" with { type: "bytes" };
         window.first=first;
       </script>"#,
        "--script",
        r#"(async()=>{
       const binary="data:application/octet-stream,%EF%BB%BF%61%00%FF%80";
       const bytes=await import(binary,{with:{type:"bytes"}});
       const text=await import(binary,{with:{type:"text"}});
       const raw=Array.from(bytes.default);
       const failures=[];
       for(const operation of [
         ()=>bytes.default.set([13],2),()=>bytes.default.buffer.transfer(),()=>bytes.default.buffer.resize(1)]){
            try{operation()}catch(e){failures.push(e.name)}
       }
       const other=await import(binary,{with:{type:"bytes"}});
       let failure;
       try{await import(binary)}catch(e){failure=e.name}
       return [raw,bytes.default instanceof Uint8Array,first===other.default,first[2],text.default.charCodeAt(0),failure,first.buffer.immutable,failures];
    })()"#,
    ]);
    assert_eq!(
        out,
        json!([
            [239, 187, 191, 97, 0, 255, 128],
            true,
            true,
            191,
            97,
            "TypeError",
            true,
            ["TypeError", "TypeError", "TypeError"]
        ])
    );
}

#[test]
fn deferred_byte_imports_create_the_same_uint8array_as_eager_and_never_execute_the_payload() {
    let out = json(&[
        "eval",
        "https://example.org/types",
        "--html",
        "<!doctype html>",
        "--script",
        r#"(async()=>{
       const url="data:text/javascript,globalThis.changed%3D42";
       const ns=await import.defer(url,{with:{type:"bytes"}});
       const eager=await import(url,{with:{type:"bytes"}});
       const empty=await import("data:text/plain,",{with:{type:"bytes"}});
       return [typeof changed,ns.default===eager.default,new TextDecoder().decode(ns.default),empty.default.length];
    })()"#,
    ]);
    assert_eq!(out, json!(["undefined", true, "globalThis.changed=42", 0]));
}

#[test]
fn default_class_expressions_infer_names_before_their_static_elements() {
    let out = json(&[
        "eval",
        "https://example.org/types",
        "--html",
        "<!doctype html>",
        "--script",
        r#"(async()=>{
      const make=async code=>(await import("data:text/javascript,"+encodeURIComponent("export default ("+code+")"))).default;
      const simple=await make("class {static captured=this.name}");
      const method=await make("class {static name(){return 'kept'}}");
      const field=await make("class {static ['name']='field'}");
      const supplied=await make("class Specific {}");
      return [simple.name,simple.captured,method.name(),field.name,supplied.name];
    })()"#,
    ]);
    assert_eq!(
        out,
        json!(["default", "default", "kept", "field", "Specific"])
    );
}

#[test]
fn shadow_realm_preserves_its_globals_and_wraps_every_nested_callable() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html>",
        "--script",
        r#"(()=>{
        const r=new ShadowRealm(),other=new ShadowRealm(),seen=[];
        r.evaluate("globalThis.marker=23; let lexical=98; undefined");
        const f=r.evaluate("(function call(cb,x){return cb(marker,x)*2})");
        seen.push(typeof marker,r.evaluate("typeof lexical"),other.evaluate("typeof marker"),
            r.evaluate("typeof document"),f.name,f.length,f instanceof Function,
            f((m,x)=>m+x,7),r.evaluate("Symbol.for('shared')")===Symbol.for("shared"));
        const nested=r.evaluate("x=>()=>x");
        seen.push(nested(1)(),nested(2)());
        for(const op of [()=>f({},0),()=>f.call({},()=>1,2),
          ()=>r.evaluate("({})"),()=>r.evaluate("throw new Error('hidden')"),
          ()=>r.evaluate("let ("),()=>r.evaluate(4),()=>new f()]){
            try{op()}catch(e){seen.push(e.name)}
        }
        seen.push(r.evaluate("marker"),typeof window);
        return seen;
    })()"#,
    ]);
    assert_eq!(
        out,
        json!([
            "undefined",
            "undefined",
            "undefined",
            "undefined",
            "call",
            2,
            true,
            60,
            true,
            1,
            2,
            "TypeError",
            "TypeError",
            "TypeError",
            "TypeError",
            "SyntaxError",
            "TypeError",
            "TypeError",
            23,
            "object"
        ])
    );
}

#[test]
fn shadow_realm_imports_keep_independent_module_maps_and_reject_object_exports() {
    let out = json(&[
        "eval",
        "https://example.org/mod",
        "--html",
        "<!doctype html>",
        "--script",
        r#"(async()=>{
        const url="data:text/javascript,export%20let%20n%3D0%3Bexport%20function%20inc()%7Breturn%20%2B%2Bn%7D%3Bexport%20const%20obj%3D%7B%7D";
        const a=new ShadowRealm(),b=new ShadowRealm(),page=await import(url);
        const left=await a.importValue(url,"inc"),right=await b.importValue(url,"inc");
        const result=[page.inc(),left(),left(),right(),page.n,await a.importValue(url,"n")];
        for(const name of ["missing","obj"]){
            try{await a.importValue(url,name)}catch(e){result.push(e.name)}
        }
        return result;
    })()"#,
    ]);
    assert_eq!(out, json!([1, 1, 2, 1, 1, 2, "TypeError", "TypeError"]));
}

#[test]
fn shadow_evaluations_use_the_callers_intrinsics_and_only_surface_initial_syntax_errors() {
    let value = json(&[
        "eval",
        "--html",
        "<!doctype html><body>",
        "--script",
        r#"(()=>{
   function child(){
      const frame=document.createElement("iframe");
      document.body.appendChild(frame);
      return frame.contentWindow;
   }
   const a=child(),b=child(),scope=new a.ShadowRealm();
   const run=(source)=>b.ShadowRealm.prototype.evaluate.call(scope,source);
   const f=run("()=>()=>6");
   const out=[f()(),Object.getPrototypeOf(f)===b.Function.prototype,
              Object.getPrototypeOf(f())===b.Function.prototype,
              scope.evaluate("fn=>Object.getPrototypeOf(fn)===Function.prototype")(()=>1)];
   for(const op of [()=>scope.evaluate("..."),()=>scope.evaluate("eval('...')"),
      ()=>run("throw new SyntaxError()"),()=>run("this"),()=>f.call({})]){
      try{op()}catch(e){
        out.push(e instanceof a.SyntaxError?'a-syntax':e instanceof a.TypeError?'a-type':
            e instanceof b.TypeError?'b-type':e.name);
      }
   }
   return out;
 })()"#,
    ]);
    assert_eq!(
        value,
        json!([
            6, true, true, true, "a-syntax", "a-type", "b-type", "b-type", "b-type"
        ])
    );
}

#[test]
fn shadow_source_compilation_obeys_the_document_policy() {
    let value = json(&[
        "eval",
        "https://example.org/realm",
        "--html",
        r#"<!doctype html>
   <meta http-equiv="Content-Security-Policy" content="script-src 'nonce-go'">
   <script nonce="go">
     const results=[];
     const r=new ShadowRealm();
     try{results.push(r.evaluate("5+6"))}catch(e){results.push(e.name)}
     results.push(document.URL);
   </script>"#,
        "--script",
        "results",
    ]);
    assert_eq!(value, json!(["TypeError", "https://example.org/realm"]));
}

#[test]
fn simple_font_selection_keeps_the_same_shape_as_split_style_runs() {
    let script = r#"(()=>{
       const results=[];
       for(const text of ["AVATAR","office fit","09123456","e\u0301","مرحبا","a\tb","🇬🇧東京"]){
          const line=document.createElement("div");
          line.style.cssText="width:max-content;white-space:pre;font:22px serif";
          document.body.appendChild(line);
          line.textContent=text;
          const width=line.getBoundingClientRect().width;
          const range=document.createRange();range.selectNodeContents(line);
          const ink=range.getBoundingClientRect().width;
          line.textContent="";
          const span=document.createElement("span");
          span.textContent=text;line.appendChild(span);
          results.push(width>0&&Math.abs(width-line.getBoundingClientRect().width)<0.01&&
            Math.abs(ink-span.getBoundingClientRect().width)<0.1);
       }
       return results;
    })()"#;
    let out = json(&["eval", "--html", "<!doctype html>", "--script", script]);
    assert_eq!(out, json!([true, true, true, true, true, true, true]));
}

#[test]
fn css_font_switches_and_explicit_feature_precedence_change_actual_ink_advances() {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let data = STANDARD.encode(include_bytes!("feature-metrics.ttf"));
    let expression=r#"(async()=>{
 const style=document.createElement("style");
 style.textContent='@font-face{font-family:CrowserMetrics;src:url("data:font/ttf;base64,DATA") format("truetype")}';
 document.head.appendChild(style);
 const row=document.createElement("span");
 row.textContent="AV";row.style.cssText="display:inline-block;font:100px/1 CrowserMetrics";
 document.body.appendChild(row);
 const result=[];
 row.getBoundingClientRect();
 await document.fonts.load("100px CrowserMetrics","AVfi0a");
 await document.fonts.ready;
 const width=(text,css)=>{
    row.style.cssText="display:inline-block;font:100px/1 CrowserMetrics;"+css;
    row.textContent=text;
    return Math.round(row.getBoundingClientRect().width);
 };
 result.push(width("AV","font-kerning:normal"),width("AV","font-kerning:none"),
   width("AV",'font-kerning:none;font-feature-settings:"kern" 1'),
   width("fi","font-variant-ligatures:normal"),width("fi","font-variant-ligatures:none"),
   width("fi",'font-feature-settings:"liga" off, "liga" on'),
   width("0","font-variant-numeric:normal"),width("0","font-variant-numeric:tabular-nums"),
   width("0","font-variant-numeric:slashed-zero"),width("a","font-variant-caps:small-caps"),
   width("a",'font-variant-caps:small-caps;font-feature-settings:"smcp" 0'));
 return result;
})()"#.replace("DATA",&data);
    let value = json(&[
        "eval",
        "--html",
        "<!doctype html><body>",
        "--script",
        &expression,
    ]);
    assert_eq!(value, json!([80, 100, 80, 70, 100, 70, 40, 60, 80, 65, 50]));
}

#[test]
fn numeric_loops_keep_coercions_order_and_negative_zero() {
    let value = json(&[
        "eval",
        "--html",
        "<!doctype html>",
        "--script",
        r#"(()=>{
    function mix(left,right){
       return [left + right, left - right, left * right, left / right, left % right,
         left & right, left | right, left ^ right, left << right, left >> right, left >>> right,
         left === right, left !== right, left == right, left != right,
         left < right, left > right, left <= right, left >= right, !left];
    }
    const values=[mix(-15,2),mix(2.25,.5),mix(false,"1")];
    const order=[],x={valueOf(){order.push('x');return 7}},
       y={valueOf(){order.push('y');return 2}};
    const a=mix(x,y);
    values.push([a[0],a[4],a[12],a[16],order.join('')]);
    function post(n){return [n++,n,--n]}
    values.push(post(x),post(2147483647),post("3"));
    const chk=(x,y)=>[Object.is(x/y,-0),Object.is(x%y,-0),Number.isNaN(x%y)];
    values.push(chk(0,-5),chk(-2147483648,-1),chk(17,0));
    values.push(mix(-2147483648,-1).slice(0,4));
    let b=3n;values.push([String(b++), String(b*2n), b===4n]);
    return values;
})()"#,
    ]);
    let expected:serde_json::Value=serde_json::from_str(r#"[[-13,-17,-30,-7.5,-1,0,-13,-13,-60,-4,1073741820,false,true,false,true,true,false,true,false,false],[2.75,1.75,1.125,4.5,0.25,0,2,2,2,2,2,false,true,false,true,false,true,false,true,false],["false1",-1,0,0,0,0,1,1,0,0,0,false,true,false,true,true,false,true,false,true],[9,1,true,true,"xyxyxyxyxyxyxyxyxyxyxyxyxyxyxy"],[7,8,7],[2147483647,2147483648,2147483647],[3,4,3],[true,false,false],[false,true,false],[false,false,true],[-2147483649,-2147483647,2147483648,2147483648],["3","8",true]]"#).unwrap();
    assert_eq!(value, expected);
}

#[test]
fn indexed_access_distinguishes_dense_slots_from_holes_and_calls_key_conversion_once() {
    let value = json(&[
        "eval",
        "--html",
        "<!doctype html>",
        "--script",
        r#"(()=>{
   function test(list,k){
     let total=0;for(let i=0;i<list.length;i++){total+=list[i]}
     const head=list[k];
     list[k]+=4;
     return [total,head,list[k]];
   }
   const output=[test([2,4,8],1),test(new Int16Array([2,4,8]),1)];
   const events=[], sparse=[7,,9], proto=Object.create(Array.prototype);
   Object.defineProperty(proto,1,{get(){events.push("get");return 3},set(v){events.push(v)}});
   Object.setPrototypeOf(sparse,proto);
   output.push(test(sparse,1),events);
   const hits=[],keys=[];
   output.push(test(new Proxy([2,4,8],{get(t,k){hits.push(k);return t[k]}}),
      {toString(){keys.push(1);return "1"}}),hits,keys);
   const src=new Uint8Array([1,2,3]);
   const view=(o,k)=>o[k];output.push(view(src,0));
   src.buffer.transfer();output.push(view(src,0)===undefined);
   const obj={20:'own'};
   Object.defineProperty(obj,1,{get(){throw new Error("ordinary")}});
   try{view(obj,1)}catch(err){output.push(err.message)}
   output.push(view(obj,20));
   return output;
})()"#,
    ]);
    let expected:serde_json::Value=serde_json::from_str(r#"[[14,4,8],[14,4,8],[19,3,3],["get","get","get",7,"get"],[14,4,8],["length","0","length","1","length","2","length","1","1","1"],[1,1,1],1,true,"ordinary","own"]"#).unwrap();
    assert_eq!(value, expected);
}

#[test]
fn captured_slots_preserve_initialization_and_nested_eval_changes() {
    let result = json(&[
        "eval",
        "--html",
        "<!doctype html>",
        "--script",
        r#"(()=>{
 const result=[];
 for(const size of [1,2,3,8,31,32,33,70,270]){
    const names=Array.from({length:size},(_,i)=>"v"+i);
    const make=Function("seed","let "+names.map((n,i)=>n+"=seed+"+i).join(",")+"; return ()=>["+names.join(",")+"];");
    const left=make(99),right=make(7);
    result.push(left().every((x,i)=>x===99+i)&&right().every((x,i)=>x===7+i));
 }
 const loops=[];
 for(let x=0;x<4;x++){
    const next=()=>[x,y];
    try{next()}catch(e){if(x===0)result.push(e.name)}
    let y=x===3?undefined:x+2;
    loops.push(next);
 }
 result.push(loops[1](),loops[2](),loops[3]()[1]===undefined);
 function grow(seed){
    const first=()=>seed;
    eval("var before=seed+1;");
    const access=()=>[first(),before];
    eval("var "+Array.from({length:35},(_,i)=>'added'+i+'=seed+'+i).join(','));
    const last=()=>[access(),added34];
    const sample=last();
    const erased=eval("delete before");
    let type;
    try{access()}catch(e){type=e.name}
    eval("var before=added3");
    return [sample,erased,type,last()];
 }
 result.push(grow(10),grow(50));
 return result;
})()"#,
    ]);
    assert_eq!(
        result,
        json!([
            true,
            true,
            true,
            true,
            true,
            true,
            true,
            true,
            true,
            "ReferenceError",
            [1, 3],
            [2, 4],
            true,
            [[[10, 11], 44], true, "ReferenceError", [[10, 13], 44]],
            [[[50, 51], 84], true, "ReferenceError", [[50, 53], 84]]
        ])
    );
}

#[test]
fn encoded_chunks_transfer_bytes_with_exact_view_bounds_and_metadata() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html>",
        "--script",
        r#"(()=>{
 const input=new Uint8Array([13,14,15,16,17]);
 const chunk=new EncodedAudioChunk({timestamp:-5,duration:5000,type:"key",data:input.subarray(1,4)});
 input.fill(0);
 const sent=new Uint8Array([9,8,7]);
 const video=new EncodedVideoChunk({timestamp:55,type:"delta",data:sent,transfer:[sent.buffer]});
 const output=new Uint8Array(6);
 chunk.copyTo(output.subarray(1));
 const result=[chunk.timestamp,chunk.duration,chunk.type,chunk.byteLength,Array.from(output),sent.byteLength,video.duration,video.type];
 const untouched=new ArrayBuffer(2);
 for(const run of [()=>video.copyTo(new Uint8Array(2)),()=>new EncodedAudioChunk({timestamp:1,type:"other",data:input}),
         ()=>new EncodedVideoChunk({timestamp:1,type:"key",data:input,transfer:[untouched,untouched]})]){
   try{run()}catch(err){result.push(err.name)}
 }
 result.push(untouched.byteLength);
 const v=new VideoColorSpace({primaries:"bt2020",matrix:"bt2020-ncl",transfer:"pq"});
 const cfg=v.toJSON();cfg.matrix="rgb";
 result.push(v.primaries,v.matrix,v.transfer,v.fullRange);
 return result;
})()"#,
    ]);
    assert_eq!(
        out,
        json!([
            -5,
            5000,
            "key",
            3,
            [0, 14, 15, 16, 0, 0],
            0,
            null,
            "delta",
            "TypeError",
            "TypeError",
            "DataCloneError",
            2,
            "bt2020",
            "bt2020-ncl",
            "pq",
            null
        ])
    );
}

#[test]
fn audio_data_converts_planes_preserving_offsets_and_independent_close_state() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html>",
        "--script",
        r#"(()=>{
 const a=new AudioData({format:"s16",numberOfFrames:4,numberOfChannels:2,sampleRate:8000,timestamp:-15,
   data:new Int16Array([-32768,1024,16384,0,-8192,8192,0,32767])});
 const b=a.clone();
 const o=new Int16Array(4);
 a.copyTo(o.subarray(1),{format:"s16-planar",planeIndex:1,frameOffset:1,frameCount:2});
 const pcm=new Float32Array(4);
 b.copyTo(pcm,{planeIndex:0,format:"f32-planar"});
 const result=[a.duration,a.timestamp,a.allocationSize({format:"u8-planar",planeIndex:1}),Array.from(o),Array.from(pcm)];
 a.close();a.close();
 result.push(a.format,a.numberOfFrames,a.sampleRate,a.timestamp,b.numberOfFrames);
 for (const f of [()=>a.clone(),()=>a.copyTo(o,{planeIndex:0}),()=>b.allocationSize({planeIndex:1}),()=>b.copyTo(o,{planeIndex:0})]){
    try{f()}catch(e){result.push(e.name)}
 }
 const input=new Uint8Array([0,128,255]);
 const c=new AudioData({format:"u8-planar",numberOfFrames:3,numberOfChannels:1,sampleRate:6000,timestamp:0,data:input,transfer:[input.buffer]});
 const v=new Int16Array(3);
 c.copyTo(v,{planeIndex:0,format:"s16"});
 result.push(input.byteLength,Array.from(v));
 return result;
})()"#,
    ]);
    assert_eq!(
        out,
        json!([
            500,
            -15,
            4,
            [0, 0, 8192, 0],
            [-1, 0.5000152587890625, -0.25, 0],
            null,
            0,
            0,
            -15,
            4,
            "InvalidStateError",
            "InvalidStateError",
            "RangeError",
            "RangeError",
            0,
            [-32768, 0, 32767]
        ])
    );
}

#[test]
fn media_clone_and_message_transfers_preserve_aliases_and_rollback_failures() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html>",
        "--script",
        r#"(async()=>{
  const c=new EncodedVideoChunk({timestamp:8,type:"key",data:new Uint8Array([1,2])});
  const a=new AudioData({format:"u8",numberOfFrames:2,numberOfChannels:1,sampleRate:8000,timestamp:11,data:new Uint8Array([5,7])});
  const local=structuredClone([c,c,a]);
  const out=[local[0]===local[1],local[0]!==c,local[0].timestamp,local[2].numberOfFrames];
  try{structuredClone([a,()=>{}],{transfer:[a]})}catch(e){out.push(e.name)}
  out.push(a.numberOfFrames);
  const channel=new MessageChannel(),value=new Promise(resolve=>channel.port2.onmessage=e=>resolve(e.data));
  channel.port1.postMessage([a,a,c],[a]);
  out.push(a.numberOfFrames);
  const peer=await value;
  const pcm=new Uint8Array(2),bits=new Uint8Array(2);
  peer[0].copyTo(pcm,{planeIndex:0});peer[2].copyTo(bits);
  peer[0].close();
  out.push(peer[0]===peer[1],Array.from(pcm),Array.from(bits),local[2].numberOfFrames);
  try{structuredClone(a)}catch(e){out.push(e.name)}
  channel.port1.close();channel.port2.close();
  return out;
})()"#,
    ]);
    assert_eq!(
        out,
        json!([
            true,
            true,
            8,
            2,
            "DataCloneError",
            2,
            0,
            true,
            [5, 7],
            [1, 2],
            2,
            "DataCloneError"
        ])
    );
}

#[test]
fn storage_rejects_media_in_nested_values_without_modifying_history() {
    let out = json(&[
        "eval",
        "https://example.org/app",
        "--html",
        "<!doctype html>",
        "--script",
        r#"(()=>{
    history.replaceState({old:true},"");
    const bytes=new Uint8Array([1,2,3,4]),log=[];
    const chunk=new EncodedVideoChunk({data:bytes,timestamp:42,type:"key"});
    const audio=new AudioData({format:"u8",numberOfChannels:1,numberOfFrames:4,timestamp:0,sampleRate:8000,data:bytes});
    for(const item of [chunk,audio]){
       try{history.pushState({rows:[item]},"")}catch(e){log.push(e.name)}
    }
    return [log,history.state.old,chunk.byteLength,audio.numberOfFrames]
 })()"#,
    ]);
    assert_eq!(
        out,
        json!([["DataCloneError", "DataCloneError"], true, 4, 4])
    );
}

#[test]
fn simple_register_calls_preserve_defaults_receivers_reentrancy_and_stack_cleanup() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html>",
        "--script",
        r#"(()=>{
  const state={n:0};
  function hit(a){this.n+=a;return this.n}
  function pair(a,b){return [a,b,hit.call(state,a)]}
  function chain(a,b,c,d){const input=[a,b,c,d];return [pair(b,a),input]}
  function defaults(x,a=1,b=true,c=null,d=false){return [x,a,b,c,d]}
  function extras(x,y,...rest){return [x,y,rest]}
  function mapped(x,y){x++;arguments[1]="new";return [arguments[0],y]}
  function reentrant(n,acc,observer){
    if(!n)return acc;
    try{
      if(n===4)throw 9;
      return reentrant(n-1,acc+observer(n),observer);
    }catch(e){return reentrant(n-1,acc+e,observer)}
  }
  function strict(x){"use strict";return [this===undefined,x]}
  function C(a,b){this.total=a+b;}
  const lazy=(x,y=state.n)=>x+y;
  const read=({name})=>name;
  const values=[];
  for(let i=0;i<40;i++){
    const before=state.n;
    const rows=chain("x",i,true,null);
    if(rows[0][2]!==before+i||rows[0][1]!=="x"||rows[1][2]!==true)throw Error("stack");
    values.push(reentrant(8,0,x=>x));
    if(lazy(8)!==state.n+8 || read({name:i})!==i)throw Error("prologue");
    if(strict(i)[0]!==true || new C(i,7).total!==i+7)throw Error("receiver");
  }
  return [state.n,values.every(x=>x===41),defaults(2),defaults("z",undefined,false,4,true),
      extras(false,true,3,4),mapped(2,"old"),strict("plain"),chain(2,1)[1].map(x=>typeof x)];
})()"#,
    ]);
    assert_eq!(
        out,
        json!([
            780,
            true,
            [2, 1, true, null, false],
            ["z", 1, false, 4, true],
            [false, true, [3, 4]],
            [3, "new"],
            [true, "plain"],
            ["number", "number", "undefined", "undefined"]
        ])
    );
}

#[test]
fn font_face_defaults_are_scoped_to_the_resolved_resource_and_allow_element_overrides() {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let bytes = STANDARD.encode(include_bytes!("feature-metrics.ttf"));
    let expr=r#"(async()=>{
   const style=document.createElement('style');
   const url='url("data:font/ttf;base64,DATA")';
   style.textContent='@font-face{font-family:withFeatures;src:'+url+';font-feature-settings:"liga" 1,"tnum","liga" off,"kern" 0}'+
     '@font-face{font-family:noFeatures;src:'+url+'}';
   document.head.appendChild(style);
   const cell=document.createElement("span");
   document.body.appendChild(cell);
   const width=(text,family,override="")=>{
     cell.textContent=text;
     cell.style.cssText="display:inline-block;font:100px/1 "+family+";"+override;
     return Math.round(cell.getBoundingClientRect().width);
   };
   width("fi","withFeatures");
   await document.fonts.ready;
   return [width("fi","withFeatures"),width("fi","noFeatures"),width("fi","withFeatures","font-variant-ligatures:common-ligatures"),
    width("0","withFeatures"),width("0","withFeatures",'font-feature-settings:"tnum" 0'),
    width("AV","withFeatures"),width("AV","withFeatures","font-kerning:normal"),width("AV","noFeatures")];
 })()"#.replace("DATA",&bytes);
    let out = json(&["eval", "--html", "<!doctype html><body>", "--script", &expr]);
    assert_eq!(out, json!([100, 70, 70, 60, 40, 100, 80, 80]));
}

#[test]
fn frame_copy_honors_odd_chroma_sizes_plane_layouts_and_closing() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html><body>",
        "--script",
        r#"(async()=>{
 const data=new Uint8Array([9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25]);
 const frame=new VideoFrame(data,{format:'I420',codedWidth:3,codedHeight:3,timestamp:-9,duration:123});
 data.fill(0);
 const rect={x:2,y:0,width:1,height:3};
 const dst=new Uint8Array(15).fill(99);
 const layout=[{offset:2,stride:2},{offset:9,stride:1},{offset:11,stride:2}];
 const specs=await frame.copyTo(dst,{rect,layout});
 const out=[frame.format,frame.allocationSize(),frame.allocationSize({rect}),frame.allocationSize({rect,layout}),specs.map(p=>[p.offset,p.stride]),Array.from(dst)];
 const clone=frame.clone();
 frame.close();
 out.push(frame.codedWidth,frame.format,frame.timestamp,frame.duration,clone.visibleRect.width,clone.codedRect.height);
 for(const job of [()=>clone.allocationSize({rect:{x:1,y:0,width:1,height:1}}),()=>clone.copyTo(new Uint8Array(2)),()=>frame.clone()]){
  try{await job()}catch(e){out.push(e.name)}
 }
 return out;
})()"#,
    ]);
    let expected:serde_json::Value=serde_json::from_str(r#"["I420",17,7,15,[[2,2],[9,1],[11,2]],[99,99,11,99,14,99,17,99,99,19,21,23,99,25,99],0,null,-9,123,3,3,"TypeError","TypeError","InvalidStateError"]"#).unwrap();
    assert_eq!(out, expected);
}

#[test]
fn video_frames_preserve_coded_pixels_and_apply_orientation_at_paint_time() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html><body>",
        "--script",
        r#"(async()=>{
 const data=new Uint8Array([255,0,0,255,0,255,0,255,0,0,255,255,255,255,255,255,255,0,255,255,0,255,255,255]);
 const frame=new VideoFrame(data,{format:'RGBA',codedWidth:3,codedHeight:2,timestamp:1,rotation:90,flip:true,transfer:[data.buffer]});
 const second=new VideoFrame(frame,{rotation:90,flip:true});
 const target=new Uint8Array(4);
 await frame.copyTo(target,{format:'BGRA',rect:{x:0,y:0,width:1,height:1}});
 const result=[frame.displayWidth,frame.displayHeight,frame.flip,frame.rotation,second.rotation,second.flip,second.displayWidth,second.displayHeight,data.length,Array.from(target)];
 const c=new OffscreenCanvas(2,3),g=c.getContext('2d');
 g.drawImage(frame,0,0);
 result.push(Array.from(g.getImageData(0,0,2,1).data),Array.from(g.getImageData(0,2,2,1).data));
 const snapshot=new VideoFrame(c,{timestamp:5});
 g.clearRect(0,0,2,3);
 const pixel=new Uint8Array(4);
 await snapshot.copyTo(pixel,{format:'RGBA',rect:{x:0,y:0,width:1,height:1}});
 result.push(Array.from(pixel));
 const cloned=structuredClone([frame,frame],{transfer:[frame]});
 result.push(frame.format,cloned[0]===cloned[1],cloned[0].rotation,cloned[0].visibleRect.width);
 return result;
})()"#,
    ]);
    let expected:serde_json::Value=serde_json::from_str(r#"[2,3,true,90,0,false,3,2,0,[0,0,255,255],[255,0,0,255,255,255,255,255],[0,0,255,255,0,255,255,255],[255,0,0,255],null,true,90,3]"#).unwrap();
    assert_eq!(out, expected);
}

#[test]
fn interleaved_chroma_converts_to_rgb_and_transfers_as_native_planes() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html><body>",
        "--script",
        r#"(async()=>{
 const frame=new VideoFrame(new Uint8Array([16,235,16,235,128,128]),{format:"NV12",codedWidth:2,codedHeight:2,timestamp:123});
 const rgb=new Uint8Array(16);
 await frame.copyTo(rgb,{format:"RGBA"});
 const result=[Array.from(rgb),frame.allocationSize(),frame.colorSpace.matrix];
 const channel=new MessageChannel();
 const got=new Promise(done=>channel.port2.onmessage=e=>done(e.data));
 channel.port1.postMessage({frame},[frame]);
 const other=(await got).frame;
 const raw=new Uint8Array(6);
 await other.copyTo(raw);
 result.push(frame.codedWidth,other.format,other.timestamp,Array.from(raw));
 channel.port1.close();channel.port2.close();
 return result;
})()"#,
    ]);
    let expected:serde_json::Value=serde_json::from_str(r#"[[0,0,0,255,255,255,255,255,0,0,0,255,255,255,255,255],6,"bt709",0,"NV12",123,[16,235,16,235,128,128]]"#).unwrap();
    assert_eq!(out, expected);
}

#[test]
fn frame_copy_reads_full_coded_planes_then_keeps_visible_data_and_opaque_padding() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html>",
        "--script",
        r#"(async()=>{
 const a=new Uint8Array([11,12,13,0,21,22,23,97,31,32,33,254,41,42,43,64,51,52,53,1,61,62,63,255]);
 const init={format:"RGBX",codedWidth:3,codedHeight:2,timestamp:90,rotation:1e20,visibleRect:{x:1,y:1,width:2,height:1}};
 const f=new VideoFrame(a,init);
 const out=new Uint8Array(12).fill(77);
 await f.copyTo(out.subarray(2));
 const v=new Uint8Array([90,91,92,93,94,95,96,97,98,99,100,101,102,103,104,105,11,12,13,14,21,22,23,24]);
 const cropped=new VideoFrame(v,{timestamp:0,format:"I420",codedWidth:4,codedHeight:4,rotation:Number.MAX_VALUE,visibleRect:{x:2,y:2,width:2,height:2}});
 const pixels=new Uint8Array(cropped.allocationSize());
 await cropped.copyTo(pixels);
 return [f.rotation,f.visibleRect.width,f.displayWidth,f.displayHeight,Array.from(out),a[19],cropped.rotation,Array.from(pixels)];
})()"#,
    ]);
    assert_eq!(
        out,
        json!([
            270,
            2,
            1,
            2,
            [77, 77, 51, 52, 53, 255, 61, 62, 63, 255, 77, 77],
            1,
            90,
            [100, 101, 104, 105, 14, 24]
        ])
    );
}

#[test]
fn css_range_limits_participate_in_single_font_and_mixed_run_selection() {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let data = STANDARD.encode(include_bytes!("feature-metrics.ttf"));
    let script=r#"(async()=>{
 const style=document.createElement("style");
 style.textContent='@font-face{font-family:Digits;src:url(data:font/ttf;base64,DATA);unicode-range:U+003?,U+0030,U+00A0-00AF; font-feature-settings:"tnum"}@font-face{font-family:Other;src:url(data:font/ttf;base64,DATA);font-feature-settings:"liga" off}';
 document.head.appendChild(style);
 const line=document.createElement("span");document.body.appendChild(line);
 const width=(str,family)=>{
    line.style.cssText="display:inline-block;font:100px/1 "+family;
    line.textContent=str;
    return Math.round(line.getBoundingClientRect().width);
 };
 width("0fi","Digits,Other");
 await document.fonts.ready;
 return [width("0","Digits,Other"),width("fi","Digits,Other"),width("0fi","Digits,Other"),width("0","Other")];
})()"#.replace("DATA",&data);
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html><body>",
        "--script",
        &script,
    ]);
    assert_eq!(out, json!([60, 100, 160, 40]));
}

#[test]
fn color_glyphs_use_palette_layers_foreground_and_scoped_overrides() {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let font = STANDARD.encode(include_bytes!("color-layers.ttf"));
    let html=r#"<!doctype html><style>
 @font-face{font-family:Layers;src:url(data:font/ttf;base64,DATA)}
 @font-face{font-family:Plain;src:url(data:font/ttf;base64,DATA)}
 @font-palette-values --example{font-family:Layers;base-palette:dark;override-colors:0 red,0 #0c2238}
 body{margin:0;font:100px/1 Layers;color:#008000}
 span{display:inline-block;width:100px;height:100px}
 </style><span>A</span><span style="font-palette:light">A</span><span style="font-palette:dark">A</span><span style="font-palette:--example">A</span><span style="font-family:Plain;font-palette:--example">A</span>"#.replace("DATA",&font);
    let png = run(&["screenshot", "--viewport", "510x104", "--html", &html]);
    let pixels = image::load_from_memory(&png).unwrap().to_rgb8();
    for (i, (a, b)) in [
        ([255, 0, 0], [0, 0, 255]),
        ([255, 255, 0], [0, 255, 255]),
        ([255, 0, 255], [0, 255, 0]),
        ([12, 34, 56], [0, 255, 0]),
        ([255, 0, 0], [0, 0, 255]),
    ]
    .into_iter()
    .enumerate()
    {
        let x = i as u32 * 100;
        assert_eq!(pixels.get_pixel(x + 20, 40).0, a, "left {i}");
        assert_eq!(
            pixels.get_pixel(x + 50, 40).0,
            [0, 128, 0],
            "foreground {i}"
        );
        assert_eq!(pixels.get_pixel(x + 75, 40).0, b, "right {i}");
    }
}

#[test]
fn glyph_outline_cache_keeps_separate_variation_instances_with_equal_advances() {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let font = STANDARD.encode(include_bytes!("glyph-axis.ttf"));
    let html=r#"<!doctype html><style>
@font-face{font-family:Axes;src:url(data:font/ttf;base64,DATA)}
body{margin:0;font:100px/1 Axes;color:#264080}
</style><span style="font-variation-settings:'WIDE' 0">A</span><span style="font-variation-settings:'WIDE' 1">A</span><span style="font-variation-settings:'WIDE' .5">A</span><span style="font-variation-settings:'WIDE' 0">A</span>"#.replace("DATA",&font);
    let png = run(&["screenshot", "--viewport", "410x104", "--html", &html]);
    let image = image::load_from_memory(&png).unwrap().to_rgb8();
    for (index, end) in [35, 85, 60, 35].into_iter().enumerate() {
        let x = index as u32 * 100;
        assert_eq!(image.get_pixel(x + 9, 40).0, [38, 64, 128]);
        assert_eq!(
            image.get_pixel(x + end - 2, 40).0,
            [38, 64, 128],
            "ink {index}"
        );
        assert_eq!(
            image.get_pixel(x + end + 2, 40).0,
            [255, 255, 255],
            "edge {index}"
        );
    }
}

#[test]
fn canvas_filled_color_layers_and_ink_bounds_include_fixed_and_foreground_glyphs() {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let font = STANDARD.encode(include_bytes!("color-layers.ttf"));
    let expression=r#"(async()=>{
 const style=document.createElement("style");
 style.textContent='@font-face{font-family:Layers;src:url(data:font/ttf;base64,DATA)}body{font:100px/1 Layers;color:green}';
 document.head.appendChild(style);document.body.textContent="A";
 document.body.getBoundingClientRect();
 await document.fonts.load("100px Layers","A");
 await document.fonts.ready;
 const canvas=document.createElement("canvas");canvas.width=110;canvas.height=110;
 const c=canvas.getContext("2d");c.font="100px Layers";c.fillStyle='#008000';c.fillText("A",0,80);
 const pix=x=>Array.from(c.getImageData(x,40,1,1).data);
 const m=c.measureText("A");
 return [pix(20),pix(50),pix(75),Math.round(m.width),Math.round(m.actualBoundingBoxRight)];
})()"#.replace("DATA",&font);
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html><body>",
        "--script",
        &expression,
    ]);
    assert_eq!(
        out,
        json!([
            [255, 0, 0, 255],
            [0, 128, 0, 255],
            [0, 0, 255, 255],
            100,
            95
        ])
    );
}

#[test]
fn missing_families_use_the_default_text_face_and_preserve_explicit_fallbacks() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html><body>",
        "--script",
        r#"(()=>{
   const width=family=>{
    const span=document.createElement("span");span.textContent="Hello J";
    span.style.cssText="display:inline-block;font-size:44px;font-family:"+family;
    document.body.appendChild(span);return span.getBoundingClientRect().width;
   };
   const serif=width("serif"),mono=width("monospace");
   return [serif>0,mono>0,width("missing-family-97")===serif,width("missing-family-97, monospace")===mono,
     width("'not here',also-missing")===serif];
 })()"#,
    ]);
    assert_eq!(out, json!([true, true, true, true, true]));
}

#[test]
fn explicitly_empty_font_name_is_distinct_from_a_missing_descriptor() {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let font = STANDARD.encode(include_bytes!("color-layers.ttf"));
    let html = r#"<!doctype html><style>
    @font-face{font-family:"";src:url(data:font/ttf;base64,DATA)}
    @font-palette-values --night{font-family:"";base-palette:dark}
    body{margin:0;font:100px/1 "";font-palette:--night}
    </style>A"#
        .replace("DATA", &font);
    let png = run(&["screenshot", "--viewport", "120x104", "--html", &html]);
    let image = image::load_from_memory(&png).unwrap().to_rgb8();
    assert_eq!(image.get_pixel(20, 40).0, [255, 0, 255]);
    assert_eq!(image.get_pixel(80, 40).0, [0, 255, 0]);
}

#[test]
fn temporal_locale_methods_format_own_slots_and_observe_option_order() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html>",
        "--script",
        r#"(()=>{
 const res=[],locale="en-US";
 const i=Temporal.Instant.from("2025-04-30T23:38:26.501Z"),
 d=new Temporal.PlainDate(2025,4,30),t=new Temporal.PlainTime(23,38,26,501),
 dt=d.toPlainDateTime(t),ym=new Temporal.PlainYearMonth(2025,4),
 md=new Temporal.PlainMonthDay(4,30);
 const zone="+03:00",options={timeZone:zone,hourCycle:"h23"};
 for(const v of [i,d,t,dt,ym,md]){
    const config=(v===ym||v===md)?{calendar:"iso8601"}:options;
    const f=new Intl.DateTimeFormat(locale,config);
    res.push(v.toLocaleString(locale,config)===f.format(v));
 }
 const zoned=i.toZonedDateTimeISO(zone);
 const explicit={year:"numeric",month:"2-digit",day:"2-digit",hour:"2-digit",minute:"2-digit",hourCycle:"h23"};
 const wall=dt.toLocaleString(locale,explicit);
 const display=zoned.toLocaleString(locale,explicit);
 res.push(wall.includes("2025")&&wall.includes("23:38"),
     t.toLocaleString(locale,options)===t.toLocaleString(locale,{hourCycle:"h23",timeZone:"UTC"}),
     display===new Intl.DateTimeFormat(locale,{...explicit,timeZone:zone}).format(i),
     display!==wall);
 let log=[];
 const record={get timeZone(){log.push("read");return {toString(){log.push("convert");return "UTC"}}}};
 for(const f of [()=>zoned.toLocaleString(locale,record),
                  ()=>Temporal.PlainDate.prototype.toLocaleString.call(t,locale,record),
                  ()=>dt.toLocaleString("en",{dateStyle:"full",month:"numeric"}),
                  ()=>t.toLocaleString("en",{year:"numeric"}),
                  ()=>ym.toLocaleString("en",{calendar:"gregory"}),
                  ()=>d.toLocaleString("bad_locale")]){
   try{f()}catch(e){res.push(e.name)}
 }
 res.push(log.join(","));
 const saved=Intl.DateTimeFormat;
 try{
  Intl.DateTimeFormat=()=>{throw new Error("author replacement")};
  res.push(dt.toLocaleString(locale,explicit)===wall);
 } finally {Intl.DateTimeFormat=saved}
 return res;
})()"#,
    ]);
    assert_eq!(
        out,
        json!([
            true,
            true,
            true,
            true,
            true,
            true,
            true,
            true,
            true,
            true,
            "TypeError",
            "TypeError",
            "TypeError",
            "TypeError",
            "RangeError",
            "RangeError",
            "read",
            true
        ])
    );
}

#[test]
fn repeated_formatter_construction_keeps_timezones_and_getters_independent() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html>",
        "--script",
        r#"(()=>{
 const trace=[];
 const options={
  get timeZone(){trace.push("tz");return this.zone},
  get hour(){trace.push("h");return "2-digit"},
  get minute(){trace.push("m");return "2-digit"},
  hourCycle:"h23",zone:"UTC"
 };
 const a=new Intl.DateTimeFormat("en-GB",options);
 options.zone="+04:00";
 const b=new Intl.DateTimeFormat("en-GB",options), c=new Intl.DateTimeFormat("en-GB",options);
 const at=Date.UTC(2026,1,20,8,12,9);
 const saved=a.format;
 const values=[saved(at),b.format(at),c.format(at),a.format!==b.format,b.format!==c.format,a.format===saved,trace.join(",")];
 for(const tag of ["ja","fr","ko","zh","ar","it","es","de","ru","nl","sv","pl"]){
  new Intl.DateTimeFormat(tag,{dateStyle:"full",timeZone:"UTC"}).format(at);
 }
 values.push(saved(at),b.format(at),new Intl.DateTimeFormat("en-GB",{timeZone:"UTC",hour:"2-digit",minute:"2-digit",hourCycle:"h12"}).format(at)!==saved(at));
 try{new Intl.DateTimeFormat("en-GB",{...options,get minute(){throw 88}})}catch(e){values.push(e)}
 return values;
})()"#,
    ]);
    assert_eq!(
        out,
        json!([
            "08:12",
            "12:12",
            "12:12",
            true,
            true,
            true,
            "tz,h,m,tz,h,m,tz,h,m",
            "08:12",
            "12:12",
            true,
            88
        ])
    );
}

#[test]
fn captured_callees_keep_argument_order_and_iterators_keep_observable_getters() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html>",
        "--script",
        r#"(()=>{
 const notes=[];
 function capture(){
   const enclose=(x,y)=>()=>[x,y];
   const one=x=>x, pack=(x,y)=>[x===y,x.v], tag=(arg,x)=>[arg===token,x];
   const token={v:44};
   return function inner(n, source, b){
     const f = enclose(n,b);
     const v = [one(n),pack(n,b),tag(token,source.item),f()[0]===n,f()[1]===b];
     return v;
   };
 }
 const k=capture(), same={v:11};
 const fresh=()=>({get item(){notes.push("get");return 42;}});
 const plain={item:7};
 for(let i=0;i<110;i++)k(same,plain,same);
 const x=k(same,fresh(),same), y=k(same,{item:5},{v:12});
 let visits=0;
 const custom={
   [Symbol.iterator](){
     let next=0;
     return{next(){let n=++next; return{get done(){notes.push("done"+n);return n===3;},get value(){notes.push("value"+n);return 10*n;}}}};
   }
 };
 for(let v of custom)visits+=v;
 for(let v of [1,2,3])visits+=v;
 for(let name in {a:1,b:2})notes.push(name);
 const {item:z}=plain;
 try{const {x}=null; notes.push(x);}catch(e){notes.push(e.name)}
 const captures=[];
 for(let i=0;i<4;i++){const j=i+1;captures.push(()=>j)}
 return [x,y,visits,z,notes.join(","),captures.map(f=>f())];
})()"#,
    ]);
    assert_eq!(
        out,
        json!([[{"v":11},[true,11],[true,42],true,true],[{"v":11},[false,11],[true,5],true,true],36,7,"get,done1,value1,done2,value2,done3,a,b,TypeError",[1,2,3,4]])
    );
}

#[test]
fn wide_arguments_after_captured_callees_are_not_partially_transferred() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html>",
        "--script",
        r#"(()=>{
 const names=Array.from({length:290},(_,i)=>"x"+i);
 const vars=names.map((x,i)=>x+"="+i).join(",");
 const body="let "+vars+";const o={q:9};return [add(x288,x289),identity(x289),identity(o.q),"+names.join("+")+"];";
 const build=new Function("add","identity","return function f(){"+body+"}");
 let result; const f=build((a,b)=>a+b,x=>x);
 for(let i=0;i<20;i++)result=f();
 return result;
})()"#,
    ]);
    assert_eq!(out, json!([577, 289, 9, 41905]));
}

#[test]
fn cjk_spacing_trims_adjoining_marks_across_styles_and_keeps_explicit_features() {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let data = STANDARD.encode(include_bytes!("punctuation.ttf"));
    let expression=r#"(async()=>{
 const style=document.createElement('style');
 style.textContent='@font-face{font-family:CrowserSpacing;src:url("data:font/ttf;base64,B64")}' ;
 document.head.appendChild(style);
 const row=document.createElement("span");
 document.body.appendChild(row);
 const width=(html,trim="normal",features="normal",lang="ja")=>{
   row.lang=lang;
   row.style.cssText='display:inline-block;font:40px/1 CrowserSpacing;white-space:nowrap;text-spacing-trim:'+trim+';font-feature-settings:'+features;
   row.innerHTML=html;
   return Math.round(row.getBoundingClientRect().width);
 };
 width('国（（国');
 await document.fonts.load("40px CrowserSpacing","国（（国");
 await document.fonts.ready;
 const words=['国（（国','国）（国','国））国','国（）国','国・（国','国）・国','国）<span>（国</span>','国(（国','𠀀））国'];
 const result=words.map(s=>width(s));
 result.push(width('国（（国','space-all'),width('国（（国','normal','"halt" 0'),
   width('国（国','normal','"halt" 1'),width('（国','trim-start'),width('国）','trim-both'),
   width('国。・国','normal','normal','zh-Hant'),width('国。・国','normal','normal','ja'),
   width('国：・国','normal','normal','zh-Hans'),width('国））国','normal'),
   width('国（国','trim-all'),width('国（国','space-all'));
 return result;
})()"#.replace("B64",&data);
    let result = json(&[
        "eval",
        "--html",
        "<!doctype html><body>",
        "--script",
        &expression,
    ]);
    assert_eq!(
        result,
        json!([
            // The narrow-open case has two full ideographs, a narrow
            // parenthesis and a trimmed one. At 40 px this totals 120 px.
            140, 140, 140, 160, 140, 140, 140, 120, 140, 160, 160, 100, 60, 60, 160, 140, 140, 140,
            100, 120
        ])
    );
}

#[test]
fn punctuation_spacing_inherits_and_rejects_unrecognized_values() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html><div style='text-spacing-trim:space-all'><span></span></div>",
        "--script",
        r#"(()=>{
 const t=document.querySelector('span');
 const value=()=>getComputedStyle(t).getPropertyValue("text-spacing-trim");
 const result=[value()];
 for(const v of ['trim-start','trim-all','space-first','trim-both','normal','auto','none']){
   t.style.setProperty('text-spacing-trim',v);
   result.push(value());
 }
 return result;
})()"#,
    ]);
    assert_eq!(
        out,
        json!([
            "space-all",
            "trim-start",
            "trim-all",
            "space-first",
            "trim-both",
            "normal",
            "auto",
            "auto"
        ])
    );
}

#[test]
fn repeated_static_queries_keep_independent_expandos_and_membership() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html><main><b id=a>A</b><b id=b>B</b></main>",
        "--script",
        r#"(()=>{
        const p=document.querySelector("main"),live=p.children;
        const first=p.querySelectorAll("b"),second=p.querySelectorAll("b");
        const i=first.values(),j=second.values();
        first.memo=8;
        const result=[first!==second,second.memo===undefined,i.next().value===first[0],j.next().value===first[0]];
        const b=second[1];
        b.textContent="updated";
        b.remove();
        p.prepend(document.createElement('b'));
        for(let k=0;k<40;k++)p.querySelectorAll('b[data-q="'+k+'"]');
        const now=p.querySelectorAll("b");
        result.push(i.next().value===b,first.item(1).textContent,second[1]===b,first.memo,now[1]===first[0],live.item(0)===now[0],now!==second);
        p.replaceChildren();
        result.push(live.length,first.length,second.length,now.length,p.querySelectorAll("b").length);
        return result;
    })()"#,
    ]);
    assert_eq!(
        out,
        json!([
            true, true, true, true, true, "updated", true, 8, true, true, true, 0, 2, 2, 2, 0
        ])
    );
}

#[test]
fn string_identity_checks_preserve_content_unicode_and_numeric_comparisons() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html><main data-x='equal'></main>",
        "--script",
        r#"(()=>{
     let s="";
     for(let i=0;i<400;i++)s+="éλ🌐";
     let t=["éλ🌐".repeat(200),"éλ🌐".repeat(200)].join("");
     const y=Symbol('x'),z=Symbol('x');
     const main=document.querySelector("main"), get=Element.prototype.getAttribute;
     const values=[s===s,s===t,s!==t+'x',s!==s.slice(1),new Set([s,t]).size,
       y===y,y!==z,NaN===NaN,0===-0,Object.is(0,-0),Object.is(NaN,NaN),1n!==1,1==1n];
     for(const key of ['data-x','DATA-X','data-'+'x'])values.push(get.call(main,key));
     values.push(get.call(main,{toString(){main.setAttribute('data-x',s);return 'data-x'}})===t);
     values.push(get.call(main,'data-x')===s);
     try{get.call({},'data-x')}catch(e){values.push(e.name)}
     return values;
    })()"#,
    ]);
    assert_eq!(
        out,
        json!([
            true,
            true,
            true,
            true,
            1,
            true,
            true,
            false,
            true,
            false,
            true,
            true,
            true,
            "equal",
            "equal",
            "equal",
            true,
            true,
            "TypeError"
        ])
    );
}

#[test]
fn strict_comparison_preserves_different_numeric_representations_and_identity() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html><p>",
        "--script",
        r#"(()=>{
 const f64=new Float64Array([0,-0,42,NaN,Infinity,-Infinity]);
 const o={},p=new Proxy(o,{});
 const same=[o,p,f64,document,window,document.body,Symbol.iterator,null,undefined,true,false,12n];
 const matrix=same.every((x,i)=>same.every((y,j)=>(x===y)===(i===j)));
 return [matrix,f64[0]===f64[1],f64[1]===0,f64[2]===42,f64[3]!==f64[3],
   Object.is(f64[1],0),Object.is(f64[3],NaN),f64[4]===Infinity,f64[5]===-Infinity,
   new Set([0,-0,f64[1],f64[3],NaN]).size,BigInt("9999999999999")===9999999999999n,
   0!==false,""!==false,1!==true,null!==undefined,o!==p];
})()"#,
    ]);
    assert_eq!(
        out,
        json!([
            true, true, true, true, true, false, true, true, true, 2, true, true, true, true, true,
            true
        ])
    );
}

#[test]
fn connected_wrapper_eviction_keeps_observable_identity_and_native_state() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html><main></main>",
        "--script",
        r#"(()=>{
  const parent=document.querySelector("main");
  const keys=new WeakMap(), ids=new WeakSet();
  const track={};
  let clicks=0;
  parent.innerHTML="<i>row</i>".repeat(2350);
  const list=parent.querySelectorAll("i");
  function populate(){
    list[0].flag=81;
    track.first=list[1];
    track.weak=new WeakRef(list[2]);
    keys.set(list[3],"third");
    ids.add(list[4]);
    list[5].addEventListener("check",()=>clicks++);
    Object.preventExtensions(list[6]);
    track.style=list[7].style;
    list[8].setAttribute("data-k","affix");
    Object.defineProperty(list[9],"custom",{value:"x"});
    for(let i=10;i<list.length;i++) list[i].setAttribute("data-index",i);
  }
  populate();
  return new Promise(resolve=>setTimeout(()=>{
    const live=parent.children;
    list[5].dispatchEvent(new Event("check"));
    resolve([live.length,live[0].flag,track.first===live[1],track.weak.deref()===live[2],
      keys.get(live[3]),ids.has(live[4]),clicks,Object.isExtensible(live[6]),
      track.style===live[7].style,live[8].getAttribute("data-k"),live[9].custom,
      list[2000]===live[2000],live[2000].getAttribute("data-index"),live[2099].textContent]);
  },0));
})()"#,
    ]);
    assert_eq!(
        out,
        json!([
            2350, 81, true, true, "third", true, 1, false, true, "affix", "x", true, "2000", "row"
        ])
    );
}

#[test]
fn svg_and_math_links_follow_bubbling_activation_after_listeners() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html><body>",
        "--script",
        r###"(()=>{
  const svg='http://www.w3.org/2000/svg', math='http://www.w3.org/1998/Math/MathML';
  const xlink='http://www.w3.org/1999/xlink';
  const put=(ns,name,parent)=>parent.appendChild(document.createElementNS(ns,name));
  const s=put(svg,'svg',document.body), m=put(math,'math',document.body);
  const sa=put(svg,'a',s), st=put(svg,'text',sa);
  const ma=put(math,'a',m), mi=put(math,'mi',ma);
  const out=[];
  function click(el,bubbles=true){
     const ev=new MouseEvent("click",{bubbles,cancelable:true});
     const ok=el.dispatchEvent(ev);
     out.push(ok,location.hash);
  }
  sa.setAttributeNS(xlink,'xlink:href','#legacy');
  click(st,false);
  click(st);
  sa.setAttribute('href','#fresh');
  click(sa);
  sa.addEventListener('click',e=>e.preventDefault(),{once:true});
  sa.setAttribute('href','#cancel');
  click(st);
  sa.addEventListener('click',()=>sa.setAttribute('href','#latest'),{once:true});
  click(st);
  ma.setAttribute('href','#math');
  click(mi);
  const other=put('urn:custom','a',m);other.setAttribute('href','#other');click(other);
  const noLink=put(math,'mi',m);noLink.setAttribute('href','#also-not-a-link');click(noLink);
  ma.remove();ma.setAttribute('href','#removed');click(ma);
  return out;
})()"###,
    ]);
    assert_eq!(
        out,
        json!([
            true, "", true, "#legacy", true, "#fresh", false, "#fresh", true, "#latest", true,
            "#math", true, "#math", true, "#math", true, "#math"
        ])
    );
}

#[test]
fn math_anchor_reflects_href_target_and_url_components() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html><body>",
        "--script",
        r###"(()=>{
  const math='http://www.w3.org/1998/Math/MathML';
  const a=document.createElementNS(math,"a");
  const out=[a instanceof MathMLAnchorElement,a instanceof MathMLElement,a instanceof Element,
    Object.prototype.toString.call(a),a.href,a.target];
  a.href="https://example.org/docs/page?x=1#first";
  a.target="target";
  a.pathname="/new path";a.search="q=2";a.hash="last";a.port="8181";
  out.push(a.href,String(a),a.getAttribute('target'),a.origin,a.protocol,a.hostname,a.port,a.search,a.hash);
  const b=document.createElementNS(math,"mi");
  try{Object.getOwnPropertyDescriptor(MathMLAnchorElement.prototype,"href").get.call(b);}
  catch(e){out.push(e.name)}
  try{new MathMLAnchorElement()}catch(e){out.push(e.name)}
  a.removeAttribute("href");
  a.hash="ignored";out.push(a.hasAttribute("href"));
  return out;
})()"###,
    ]);
    assert_eq!(
        out,
        json!([
            true,
            true,
            true,
            "[object MathMLAnchorElement]",
            "",
            "",
            "https://example.org:8181/new%20path?q=2#last",
            "https://example.org:8181/new%20path?q=2#last",
            "target",
            "https://example.org:8181",
            "https:",
            "example.org",
            "8181",
            "?q=2",
            "#last",
            "TypeError",
            "TypeError",
            false
        ])
    );
}

#[test]
fn installed_glyphs_are_used_by_live_layout_even_when_page_fonts_are_blocked() {
    // The fixture maps U+56FD to a 1em glyph. No dependency on the
    // languages or typefaces installed by the builder.
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    for block in [false, true] {
        let mut cmd = std::process::Command::new(env!("CARGO_BIN_EXE_crowser"));
        cmd.env("CROWSER_FONT_DIR",&dir).args(["eval","--html",
        "<!doctype html><span lang=zh style='display:inline-block;font:40px/1 serif'>国国国</span>",
        "--script",r#"(()=>{const c=document.createElement('canvas').getContext('2d');
           c.font='40px serif';
           return [document.querySelector('span').offsetWidth,c.measureText('国国国').width];
        })()"#]);
        if block {
            cmd.args(["--block", "font"]);
        }
        let result = cmd.output().unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        let data: Value = serde_json::from_slice(&result.stdout).unwrap();
        assert_eq!(data, json!([120, 120]), "block={block}");
    }
}

#[test]
fn closure_chains_retain_dynamic_scopes_arguments_and_suspended_bindings() {
    let result = json(&[
        "eval",
        "--html",
        "<!doctype html>",
        "--script",
        r#"(()=>{
 const probes=[];
 function make(seed){
   let outer=seed;
   const box={x:seed+1,[Symbol.unscopables]:{hidden:true},hidden:112,
     read(){return this===box?this.x:0}};
   const hidden=43;
   let fn;
   with(box) {
     const own=7;
     fn=(delta)=>{let t=outer;outer+=delta;x+=delta;return [t,outer,x,hidden,own,read()]};
   }
   return [fn,()=>[outer,box.x]];
 }
 const [a,readA]=make(10), [b,readB]=make(20);
 probes.push(a(1),b(2),a(3),readA(),readB());
 const f=[];
 for(let i=0;i<5;i++){
   try{throw 2*i}catch(inc){
     let v=i;
     f.push(()=>[v++,i,inc]);
   }
 }
 probes.push(f[0](),f[4](),f[0]());
 function captures(a){
   const saved=arguments;
   eval("var y=5");
   return [()=>[a,y,saved[0]],n=>{a=n;y+=n;}];
 }
 const [r,w]=captures(1);
 w(9);probes.push(r());
 class Base{method(){return 8}}
 class Sub extends Base{
    #hidden=17;
    callback(n){return ()=>[this.#hidden,super.method(),++n];}
 }
 probes.push(new Sub().callback(2)());
 function* seq(i){
   let local=i;
   yield f=>local+=f;
   yield ()=>local;
 }
 const it=seq(30), change=it.next().value, read=it.next().value;
 it.next();change(5);probes.push(read());
 return probes;
})()"#,
    ]);
    assert_eq!(
        result,
        json!([
            [10, 11, 12, 43, 7, 12],
            [20, 22, 23, 43, 7, 23],
            [11, 14, 15, 43, 7, 15],
            [14, 15],
            [22, 23],
            [0, 0, 0],
            [4, 4, 8],
            [1, 0, 0],
            [9, 14, 9],
            [17, 8, 3],
            35
        ])
    );
}

#[test]
fn offline_gain_tracks_automation_scheduling_and_completion() {
    let output = json(&[
        "eval",
        "--html",
        "<!doctype html><body>",
        "--script",
        r#"(async()=>{
 const ctx=new OfflineAudioContext(2,8,8000);
 const osc=ctx.createConstantSource(), gain=ctx.createGain();
 osc.offset.value=2;
 gain.gain.setValueAtTime(0,0).linearRampToValueAtTime(1,4/8000);
 const ok=(osc.connect(gain)===gain && gain.connect(ctx.destination)===ctx.destination);
 let ended=0,complete=0;
 osc.onended=()=>ended++;
 ctx.oncomplete=e=>{if(e.renderedBuffer.length===8)complete++};
 osc.start(1/8000);osc.stop(6/8000);
 const result=await ctx.startRendering();
 const data=Array.from(result.getChannelData(0),v=>Math.round(v*1000));
 const again=await ctx.startRendering().then(()=>"ok",e=>e.name);
 return [ok,ctx.state,result.numberOfChannels,result.sampleRate,data,
    Array.from(result.getChannelData(1),v=>Math.round(v*1000)).join(",")===data.join(","),again,ended,complete];
})()"#,
    ]);
    assert_eq!(
        output,
        json!([
            true,
            "closed",
            2,
            8000,
            [0, 500, 1000, 1500, 2000, 2000, 0, 0],
            true,
            "InvalidStateError",
            1,
            1
        ])
    );
}

#[test]
fn acquired_channels_are_immutable_and_loop_between_frame_limits() {
    let output = json(&[
        "eval",
        "--html",
        "<!doctype html><body>",
        "--script",
        r#"(async()=>{
 const ctx=new OfflineAudioContext({numberOfChannels:1,sampleRate:16000,length:8});
 const b=ctx.createBuffer(1,4,16000), v=b.getChannelData(0);
 b.copyToChannel(new Float32Array([1,2,3,4]),0);
 const a=new Float32Array([0,0,9,9]);b.copyFromChannel(a,0,2);
 const src=new AudioBufferSourceNode(ctx,{buffer:b,loop:true,loopStart:1/16000,loopEnd:3/16000});
 src.connect(ctx.destination);src.start(0);
 const detached=v.byteLength===0;
 b.getChannelData(0)[1]=100;
 const result=await ctx.startRendering();
 const errors=[];
 for(const f of [()=>b.getChannelData(1),()=>src.start(),()=>src.playbackRate.automationRate="a-rate",
    ()=>ctx.createBuffer(0,50,8000),()=>ctx.createGain().gain.linearRampToValueAtTime(1,-1)]){
   try{f();errors.push("ok")}catch(e){errors.push(e.name)}
 }
 return [Array.from(a),detached,Array.from(result.getChannelData(0)),errors];
})()"#,
    ]);
    assert_eq!(
        output,
        json!([
            [3, 4, 9, 9],
            true,
            [1, 2, 3, 2, 3, 2, 3, 2],
            [
                "IndexSizeError",
                "InvalidStateError",
                "InvalidStateError",
                "NotSupportedError",
                "RangeError"
            ]
        ])
    );
}

#[test]
fn audio_channel_edges_split_merge_and_reject_curve_overlap() {
    let output = json(&[
        "eval",
        "--html",
        "<!doctype html><body>",
        "--script",
        r#"(async()=>{
 const ctx=new OfflineAudioContext(2,8,8000);
 const gain=ctx.createGain();
 const src=ctx.createConstantSource();
 const merger=ctx.createChannelMerger(2), split=ctx.createChannelSplitter(2);
 const param=gain.gain;
 src.offset.value=1;src.start();
 param.setValueCurveAtTime([1,0,1],0,4/8000);
 const error=(()=>{try{param.setValueAtTime(3,2/8000)}catch(e){return e.name}})();
 src.connect(gain);gain.connect(merger,0,0);
 src.connect(merger,0,1);
 merger.connect(split);
 const out=ctx.createChannelMerger(2);
 split.connect(out,0,1);
 split.connect(out,1,0);
 out.connect(ctx.destination);
 const result=await ctx.startRendering();
 const values=i=>Array.from(result.getChannelData(i),v=>Math.round(v*100));
 return [values(0),values(1),error];
})()"#,
    ]);
    assert_eq!(
        output,
        json!([
            [100, 100, 100, 100, 100, 100, 100, 100],
            [100, 50, 0, 50, 100, 100, 100, 100],
            "NotSupportedError"
        ])
    );
}

#[test]
fn offline_suspension_applies_edits_on_resumption() {
    let output = json(&[
        "eval",
        "--html",
        "<!doctype html><body>",
        "--script",
        r#"(async()=>{
 const ctx=new OfflineAudioContext(1,384,8000),source=ctx.createConstantSource();
 source.connect(ctx.destination);
 source.start();
 let state="";const p=ctx.suspend(128/8000).then(async()=>{
   state=ctx.state;
   source.offset.setValueAtTime(-1,ctx.currentTime);
   await ctx.resume();
 });
 const result=await ctx.startRendering();await p;
 const v=result.getChannelData(0);
 return [state,ctx.state,v[0],v[127],v[128],v[383],ctx.length,Math.round(ctx.currentTime*8000)];
})()"#,
    ]);
    assert_eq!(
        output,
        json!(["suspended", "closed", 1, 1, -1, -1, 384, 384])
    );
}

#[test]
fn cjk_line_heads_follow_soft_breaks_and_reset_after_resizing() {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let data = STANDARD.encode(include_bytes!("punctuation.ttf"));
    let expression=r#"(async()=>{
 const style=document.createElement('style');
 style.textContent='@font-face{font-family:CrowserSpacing;src:url("data:font/ttf;base64,B64")}' ;
 document.head.appendChild(style);
 const row=document.createElement("span");
 document.body.appendChild(row);
 const width=(html,trim="normal",features="normal",lang="ja")=>{
   row.lang=lang;
   row.style.cssText='display:inline-block;font:40px/1 CrowserSpacing;white-space:nowrap;text-spacing-trim:'+trim+';font-feature-settings:'+features;
   row.innerHTML=html;
   return Math.round(row.getBoundingClientRect().width);
 };
 width('国（（国');
 await document.fonts.load("40px CrowserSpacing","国（（国");
 await document.fonts.ready;
 const result=[];
 let current=null;
 const sample=(trim,size,body="国国国）")=>{
   row.style.cssText='display:block;font:40px/1 CrowserSpacing;width:'+size+'px;text-spacing-trim:'+trim;
   if(body!==current){row.innerHTML=body+"<span>（</span>国";current=body;}
   const r=row.querySelector('span').getBoundingClientRect(), base=row.getBoundingClientRect();
   return [Math.round(r.width),Math.round(r.left-base.left),Math.round(r.top-base.top)];
 };
 for(const trim of ["normal","trim-start","space-first","space-all"]){
   result.push(sample(trim,160),sample(trim,260),sample(trim,160),sample(trim,160,"国国国国"),sample(trim,160,"国国国国<br>"));
 }
 return result;
})()"#.replace("B64",&data);
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html><body>",
        "--script",
        &expression,
    ]);
    assert_eq!(
        out,
        json!([
            [40, 0, 40],
            [20, 160, 0],
            [40, 0, 40],
            [40, 0, 40],
            [40, 0, 40],
            [20, 0, 40],
            [20, 160, 0],
            [20, 0, 40],
            [20, 0, 40],
            [20, 0, 40],
            [20, 0, 40],
            [20, 160, 0],
            [20, 0, 40],
            [20, 0, 40],
            [40, 0, 40],
            [40, 0, 40],
            [40, 160, 0],
            [40, 0, 40],
            [40, 0, 40],
            [40, 0, 40]
        ])
    );
}

#[test]
fn offline_audio_clock_advances_in_quanta_without_padding_the_buffer() {
    let out = json(&[
        "eval",
        "--html",
        "<!doctype html>",
        "--script",
        r#"(async()=>{
        const ctx=new OfflineAudioContext(1,129,16384);
        const samples=await ctx.startRendering();
        return [ctx.currentTime*ctx.sampleRate,samples.length,samples.getChannelData(0).length];
    })()"#,
    ]);
    assert_eq!(out, json!([256, 129, 129]));
}

#[test]
fn slant_bounds_are_per_face_and_explicit_coordinates_have_priority() {
    use base64::{Engine, engine::general_purpose::STANDARD};
    // Give the fixture's width-changing axis the registered slant tag.
    // The visible edge now measures the coordinate in the range 0..1.
    let mut bytes = include_bytes!("glyph-axis.ttf").to_vec();
    let axis = bytes.windows(4).position(|v| v == b"WIDE").unwrap();
    bytes[axis..axis + 4].copy_from_slice(b"slnt");
    let font = STANDARD.encode(bytes);
    for (descriptor, edges) in [
        ("auto", [35, 85, 35, 35, 48, 85]),
        ("normal", [35, 35, 35, 35, 35, 85]),
        ("oblique -.5deg 0deg", [35, 60, 35, 35, 48, 85]),
        ("oblique 0grad -.5deg", [35, 60, 35, 35, 48, 85]),
        ("oblique -.5deg", [60, 60, 60, 60, 60, 85]),
        (
            "oblique -.5deg 0deg;font-style:oblique -92deg",
            [35, 60, 35, 35, 48, 85],
        ),
        (
            "oblique -.5deg 0deg;font-variation-settings:'slnt' .75",
            [73, 73, 73, 73, 73, 85],
        ),
    ] {
        let page = format!(
            r#"<!doctype html><style>@font-face{{font-family:Adjust;src:url(data:font/ttf;base64,{font});font-style:{descriptor}}}body{{margin:0;font:100px/1 Adjust;color:black;font-synthesis:none}}</style><span>A</span><span style="font-style:oblique -1deg">A</span><span style="font-style:oblique 1deg">A</span><span style="font-style:italic">A</span><span style="font-style:oblique -.25deg">A</span><span style="font-variation-settings:'slnt' 1">A</span>"#
        );
        let png = run(&["screenshot", "--viewport", "602x105", "--html", &page]);
        let im = image::load_from_memory(&png).unwrap().to_rgb8();
        for (index, end) in edges.into_iter().enumerate() {
            let x = index as u32 * 100;
            assert!(
                im.get_pixel(x + end - 2, 40).0[0] < 128,
                "ink {index} {descriptor}"
            );
            assert!(
                im.get_pixel(x + end + 2, 40).0[0] > 128,
                "edge {index} {descriptor}"
            );
        }
    }
}

#[test]
fn deleting_and_clearing_script_fonts_recompute_live_geometry() {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let font = STANDARD.encode(include_bytes!("glyph-axis.ttf"));
    let expr = r#"(async()=>{
 const src='url(data:font/ttf;base64,DATA)';
 const host=document.createElement('div');
 host.style.cssText='position:absolute;display:block;font:100px/1 ScriptAngle';
 host.textContent='A';
 document.body.appendChild(host);
 const read=()=>Math.round(host.getBoundingClientRect().width);
 const before=read();
 const face=new FontFace("ScriptAngle",src);
 await face.load();
 document.fonts.add(face);
 const added=read();
 const removed=document.fonts.delete(face);
 const after=read();
 document.fonts.add(face);
 const again=read();
 document.fonts.clear();
 return [before,added,removed,after,again,read()];
})()"#
        .replace("DATA", &font);
    let values = json(&["eval", "--html", "<!doctype html><body>", "--script", &expr]);
    assert_ne!(values[0], 100);
    assert_eq!(
        values,
        json!([values[0], 100, true, values[0], 100, values[0]])
    );
}

#[test]
fn svg_text_uses_installed_fallback_for_han_glyphs() {
    let snap = |ch: &str| {
        let html = format!(
            r#"<!doctype html><svg xmlns="http://www.w3.org/2000/svg" width="120" height="120"><rect width="120" height="120" fill="white"/><text x="20" y="80" font-size="48">{ch}</text></svg>"#
        );
        run(&["screenshot", "--viewport", "120x120", "--html", &html])
    };
    let a = image::load_from_memory(&snap("中")).unwrap().to_rgb8();
    let b = image::load_from_memory(&snap("文")).unwrap().to_rgb8();
    // Only assert distinct outlines when an installed Han font is present on the host.
    let dom_a = image::load_from_memory(&run(&[
        "screenshot",
        "--viewport",
        "120x120",
        "--html",
        r#"<!doctype html><p style="font-size:48px">中</p>"#,
    ]))
    .unwrap()
    .to_rgb8();
    let dom_b = image::load_from_memory(&run(&[
        "screenshot",
        "--viewport",
        "120x120",
        "--html",
        r#"<!doctype html><p style="font-size:48px">文</p>"#,
    ]))
    .unwrap()
    .to_rgb8();
    if dom_a.as_raw() != dom_b.as_raw() {
        assert_ne!(
            a.as_raw(),
            b.as_raw(),
            "SVG text should distinguish Han glyphs when a host Han font exists"
        );
    }
}

#[test]
fn extraction_handles_mathml_escaping_assistive_mathjax_section_rowspan_and_main_sidebars() {
    let text = |args: &[&str]| String::from_utf8(run(args)).unwrap();
    assert_eq!(
        text(&[
            "markdown",
            "--html",
            "<math><mo>{</mo><mn>50</mn><mo>%</mo><mo>}</mo></math>"
        ]),
        "$\\{50\\%\\}$\n"
    );
    assert_eq!(
        text(&[
            "markdown",
            "--html",
            r"<math><mtext>a\^~{}%#&amp;_$b</mtext></math>"
        ]),
        "$\\text{a\\textbackslash \\^{}\\~{}\\{\\}\\%\\#\\&\\_\\$b}$\n"
    );
    assert_eq!(
        text(&[
            "markdown",
            "--html",
            r#"<p>Half is <mjx-container class="MathJax" jax="CHTML"><mjx-math aria-hidden="true"></mjx-math><mjx-assistive-mml><math><mfrac><mn>1</mn><mn>2</mn></mfrac></math></mjx-assistive-mml></mjx-container> here."#
        ]),
        "Half is $\\frac{1}{2}$ here.\n"
    );
    assert_eq!(
        text(&[
            "markdown",
            "--html",
            r#"<p>A<mjx-container class="MathJax sr-only" data-tex="x"></mjx-container><mjx-container class="MathJax" hidden data-tex="y"></mjx-container><mjx-container class="MathJax" style="display:none" data-tex="z"></mjx-container>B</p>"#
        ]),
        "AB\n"
    );
    assert_eq!(
        json(&[
            "tables",
            "--html",
            "<table><thead><tr><th rowspan=2>A<th>B<tbody><tr><td>1<td>2</table>"
        ]),
        json!([[["A", "B"], ["1", "2"]]])
    );
    assert_eq!(
        text(&[
            "markdown",
            "--main-only",
            "--html",
            r#"<main>Read<div class="sidebar">Related</div></main>"#
        ]),
        "Read\n"
    );
}

#[test]
fn webcrypto_aes_gcm_supports_arbitrary_iv_and_tag_lengths() {
    let result = json(&[
        "eval",
        "https://example.test/",
        "--html",
        "<!doctype html><body>",
        "--script",
        r###"
        (async ()=>{
          const hex = b => Array.from(new Uint8Array(b), x => x.toString(16).padStart(2, "0")).join("");
          const zeroKey = await crypto.subtle.importKey("raw", new Uint8Array(16), "AES-GCM", false, ["encrypt", "decrypt"]);
          const nist1 = hex(await crypto.subtle.encrypt({name: "AES-GCM", iv: new Uint8Array(12), tagLength: 128}, zeroKey, new Uint8Array(0)));
          const nist1_32 = hex(await crypto.subtle.encrypt({name: "AES-GCM", iv: new Uint8Array(12), tagLength: 32}, zeroKey, new Uint8Array(0)));
          const nist1_96 = hex(await crypto.subtle.encrypt({name: "AES-GCM", iv: new Uint8Array(12), tagLength: 96}, zeroKey, new Uint8Array(0)));
          const msg = new TextEncoder().encode("arbitrary iv and short tag payload");
          const aad = new TextEncoder().encode("header-aad");
          const iv256 = new Uint8Array(32).map((_, i) => i + 1);
          const roundtrips = [];
          for (const tagLength of [32, 64, 96, 104, 112, 120, 128]) {
            const ct = await crypto.subtle.encrypt({name: "AES-GCM", iv: iv256, additionalData: aad, tagLength}, zeroKey, msg);
            const pt = await crypto.subtle.decrypt({name: "AES-GCM", iv: iv256, additionalData: aad, tagLength}, zeroKey, ct);
            roundtrips.push(ct.byteLength === msg.byteLength + tagLength / 8 && new TextDecoder().decode(pt) === "arbitrary iv and short tag payload");
          }
          const ctBad = new Uint8Array(await crypto.subtle.encrypt({name: "AES-GCM", iv: iv256, additionalData: aad, tagLength: 64}, zeroKey, msg));
          ctBad[ctBad.length - 1] ^= 1;
          const errors = [];
          for (const op of [
            () => crypto.subtle.decrypt({name: "AES-GCM", iv: iv256, additionalData: aad, tagLength: 64}, zeroKey, ctBad),
            () => crypto.subtle.encrypt({name: "AES-GCM", iv: new Uint8Array(0)}, zeroKey, msg),
            () => crypto.subtle.encrypt({name: "AES-GCM", iv: iv256, tagLength: 48}, zeroKey, msg),
            () => crypto.subtle.encrypt({name: "AES-GCM", iv: iv256, tagLength: 300}, zeroKey, msg),
          ]) {
            try { await op(); errors.push("ok"); } catch (e) { errors.push(e.name); }
          }
          return [nist1, nist1_32, nist1_96, roundtrips.every(Boolean), errors];
        })()
        "###,
    ]);
    assert_eq!(
        result,
        json!([
            "58e2fccefa7e3061367f1d57a4e7455a",
            "58e2fcce",
            "58e2fccefa7e3061367f1d57",
            true,
            [
                "OperationError",
                "OperationError",
                "OperationError",
                "TypeError"
            ]
        ])
    );
}

#[test]
fn pointer_and_mouse_events_preserve_fractional_coordinates() {
    let result = json(&[
        "eval",
        "--html",
        "<!doctype html><body>",
        "--script",
        r###"
        (()=>{
          const pe = new PointerEvent("pointerdown", {screenX: 12.25, screenY: 34.5, clientX: 56.75, clientY: 78.125});
          const me = new MouseEvent("mousemove", {screenX: 1.5, screenY: 2.25, clientX: 3.75, clientY: 4.5});
          return [
            pe.screenX, pe.screenY, pe.clientX, pe.clientY, pe.pageX, pe.pageY, pe.x, pe.y,
            me.screenX, me.screenY, me.clientX, me.clientY
          ];
        })()
        "###,
    ]);
    assert_eq!(
        result,
        json!([
            12.25, 34.5, 56.75, 78.125, 56.75, 78.125, 56.75, 78.125, 1.5, 2.25, 3.75, 4.5
        ])
    );
}

#[test]
fn form_controls_reflect_autocomplete_size_switch_and_form_overrides() {
    let result = json(&[
        "eval",
        "--html",
        "<!doctype html><body>",
        "--script",
        r###"
        (()=>{
          const form = document.createElement("form");
          const input = document.createElement("input");
          const button = document.createElement("button");
          const out = [form.autocomplete, input.size, input.formMethod, input.formEnctype, input.switch, button.formMethod, button.formEnctype];
          form.setAttribute("autocomplete", "OFF");
          out.push(form.autocomplete);
          form.setAttribute("autocomplete", "bogus");
          out.push(form.autocomplete);
          input.setAttribute("formmethod", "POST");
          input.setAttribute("formenctype", "text/plain");
          input.switch = true;
          button.setAttribute("formmethod", "invalid");
          button.setAttribute("formenctype", "invalid");
          out.push(input.formMethod, input.formEnctype, input.switch, input.hasAttribute("switch"), button.formMethod, button.formEnctype);
          let zeroErr = "none";
          try { input.size = 0; } catch (e) { zeroErr = e.name; }
          input.size = 42;
          out.push(zeroErr, input.size, input.getAttribute("size"));
          return out;
        })()
        "###,
    ]);
    assert_eq!(
        result,
        json!([
            "on",
            20,
            "",
            "",
            false,
            "",
            "",
            "off",
            "on",
            "post",
            "text/plain",
            true,
            true,
            "get",
            "application/x-www-form-urlencoded",
            "IndexSizeError",
            42,
            "42"
        ])
    );
}

#[test]
fn secondary_documents_keep_independent_quirks_and_xml_selector_case() {
    let result = json(&[
        "eval",
        "--html",
        "<!doctype html><body><div class='Alpha'></div>",
        "--script",
        r###"
        (()=>{
          const parser = new DOMParser();
          const quirks = parser.parseFromString("<div class='Alpha'></div>", "text/html");
          const std = parser.parseFromString("<!doctype html><div class='Alpha'></div>", "text/html");
          const xml = parser.parseFromString("<root><item foo='BAR'/></root>", "application/xml");
          const qDiv = quirks.querySelector("div");
          const sDiv = std.querySelector("div");
          const xItem = xml.documentElement.firstChild;
          return [
            quirks.compatMode,
            std.compatMode,
            quirks.querySelector(".alpha") === qDiv,
            qDiv.matches(".alpha"),
            std.querySelector(".alpha") === null,
            sDiv.matches(".alpha"),
            xItem.matches("[foo='BAR']"),
            xItem.matches("[FOO='BAR']")
          ];
        })()
        "###,
    ]);
    assert_eq!(
        result,
        json!([
            "BackCompat",
            "CSS1Compat",
            true,
            true,
            true,
            false,
            true,
            false
        ])
    );
}

#[test]
fn webcrypto_aes_kw_wrap_unwrap_and_key_usage_validation() {
    let result = json(&[
        "eval",
        "https://example.test/",
        "--html",
        "<!doctype html><body>",
        "--script",
        r###"
        (async ()=>{
          const hex = b => Array.from(new Uint8Array(b), x => x.toString(16).padStart(2, "0")).join("");
          const fromHex = s => new Uint8Array(s.match(/../g).map(h => parseInt(h, 16)));
          const kek = await crypto.subtle.importKey("raw", fromHex("000102030405060708090a0b0c0d0e0f"), "AES-KW", false, ["wrapKey", "unwrapKey"]);
          const target = await crypto.subtle.importKey("raw", fromHex("00112233445566778899aabbccddeeff"), "AES-GCM", true, ["encrypt", "decrypt"]);
          const wrapped = await crypto.subtle.wrapKey("raw", target, kek, "AES-KW");
          const unwrapped = await crypto.subtle.unwrapKey("raw", wrapped, kek, "AES-KW", "AES-GCM", true, ["encrypt"]);
          const unwrappedRaw = hex(await crypto.subtle.exportKey("raw", unwrapped));
          const gcmWrapKey = await crypto.subtle.generateKey({name: "AES-GCM", length: 128}, true, ["wrapKey", "unwrapKey"]);
          const iv = new Uint8Array(12).map((_, i) => i + 10);
          const ecPair = await crypto.subtle.generateKey({name: "ECDSA", namedCurve: "P-256"}, true, ["sign", "verify"]);
          const wrappedJwk = await crypto.subtle.wrapKey("jwk", ecPair.privateKey, gcmWrapKey, {name: "AES-GCM", iv});
          const unwrappedEc = await crypto.subtle.unwrapKey("jwk", wrappedJwk, gcmWrapKey, {name: "AES-GCM", iv}, {name: "ECDSA", namedCurve: "P-256"}, false, ["sign"]);
          const rsaPair = await crypto.subtle.generateKey({name: "RSA-OAEP", modulusLength: 2048, publicExponent: new Uint8Array([1, 0, 1]), hash: "SHA-256"}, true, ["wrapKey", "unwrapKey"]);
          const wrappedSpki = await crypto.subtle.wrapKey("spki", ecPair.publicKey, rsaPair.publicKey, {name: "RSA-OAEP"});
          const unwrappedPub = await crypto.subtle.unwrapKey("spki", wrappedSpki, rsaPair.privateKey, {name: "RSA-OAEP"}, {name: "ECDSA", namedCurve: "P-256"}, true, ["verify"]);
          const errors = [];
          for (const op of [
            () => crypto.subtle.generateKey({name: "RSA-OAEP", modulusLength: 2048, publicExponent: new Uint8Array([1, 0, 1]), hash: "SHA-256"}, true, ["encrypt"]),
            () => crypto.subtle.generateKey({name: "AES-KW", length: 128}, true, ["encrypt"]),
            () => crypto.subtle.generateKey({name: "AES-GCM", length: 128}, true, []),
            () => crypto.subtle.generateKey({name: "ECDSA", namedCurve: "P-256"}, true, ["verify"]),
          ]) {
            try { await op(); errors.push("ok"); } catch (e) { errors.push(e.name); }
          }
          return [hex(wrapped), unwrappedRaw, unwrappedEc.type, unwrappedEc.extractable, unwrappedPub.type, errors];
        })()
        "###,
    ]);
    assert_eq!(
        result,
        json!([
            "1fa68b0a8112b447aef34bd8fb5a7b829d3e862371d2cfe5",
            "00112233445566778899aabbccddeeff",
            "private",
            false,
            "public",
            ["SyntaxError", "SyntaxError", "SyntaxError", "SyntaxError"]
        ])
    );
}

#[test]
fn repeated_property_reads_respect_layout_and_prototype_mutation() {
    let result = json(&[
        "eval",
        "--html",
        "<!doctype html>",
        "--script",
        r#"(()=>{
        function read(o,k){return o[k]}
        function missing(o){return o.extra}
        function warm(o,keys){
          let sum=0;
          for(let n=0;n<2048;n++){
            if(missing(o)!==undefined)throw Error("stale lookup");
            sum+=read(o,keys[n&3]);
          }
          return sum;
        }
        const parent={},proto=Object.create(parent);
        const obj=Object.create(proto);
        const symbol=Symbol('x'),keys=['a','b','c',symbol];
        Object.assign(obj,{a:1,b:2,c:3,[symbol]:4});
        const out=[warm(obj,keys)];
        let hits=0;
        Object.defineProperty(parent,'extra',{get(){hits++;return this.a+8},configurable:true});
        out.push(missing(obj),hits);
        delete parent.extra;
        out.push(warm(obj,keys));
        obj.extra=65;out.push(missing(obj));delete obj.extra;
        proto.extra=1;out.push(missing(obj));delete proto.extra;
        out.push(missing(obj)===undefined);
        Object.defineProperty(obj,'b',{get(){return ++hits+100},configurable:true});
        out.push(read(obj,'b'),read(obj,'b'));
        delete obj.a; parent.a=9;
        out.push(read(obj,'a'),read(obj,symbol),read({b:7,a:3},'b'));
        const special=new Proxy(obj,{get(t,k){return k==='extra'?42:99}});
        out.push(missing(special),read(special,'c'));
        Object.setPrototypeOf(obj,{extra:83});
        out.push(missing(obj));
        return out;
    })()"#,
    ]);
    assert_eq!(
        result,
        serde_json::json!([5120, 9, 1, 5120, 65, 1, true, 102, 103, 9, 4, 7, 42, 99, 83])
    );
}

#[test]
fn compiled_argument_transfers_preserve_values_and_captured_receivers() {
    let value = json(&[
        "eval",
        "--html",
        "<!doctype html>",
        "--script",
        r#"(()=> {
          const object={key:"survived"}, token=Symbol("key"), text="letters".repeat(12).slice(2);
          function test(a,b,c,d,e) {
            return [a===object,b===token,c===text,d===500n,e===undefined];
          }
          const pair=(a,b)=>a===text && b===object;
          function hot(values) {
            const [a,b,c,d]=values;
            for(let i=0;i<512;i++) {
              if(!pair(c,a)) throw Error("pair");
              const list=i%2?test(a,b,c,d):test(a,b,c,d,undefined,6);
              if(!list.every(Boolean))throw Error("range");
            }
          }
          hot([object,token,text,500n]);
          function Box(a,b,c){this.initial=[a===token,b===text,c===object,arguments.length];}
          let result;
          for(let i=0;i<128;i++)result=new Box(token,text,object,7);
          let fn=function(a,b){'use strict';return this===undefined && a===token && b===object};
          function capture(){return fn(token,object)}
          for(let i=0;i<512;i++)if(!capture())throw Error("receiver");
          fn=()=>7;
          return [capture(),test(object,token,text),result.initial];
        })()"#,
    ]);
    assert_eq!(
        value,
        serde_json::json!([7, [true, true, true, false, true], [true, true, true, 4]])
    );
}

#[test]
fn deferred_arguments_retain_mapping_identity_and_changes_to_length() {
    let result = json(&[
        "eval",
        "--html",
        "<!doctype html>",
        "--script",
        r#"(()=>{
          const keep=x=>x;
          function alias(a,b){
            const count=arguments.length;
            if(count<3)return count;
            a='new';
            let seen;
            {
              let block=7;
              const check=()=>block;
              const actual=keep(arguments);
              seen=[actual[0],actual[1],actual[2],actual.length,check()];
              actual[1]='other';
              Object.defineProperty(actual,'length',{get(){return b+this[2]}});
              seen.push(keep(arguments)===actual,b,arguments.length);
            }
            return seen;
          }
          function strict(a,b){
            'use strict';
            let count=arguments.length;
            if(count<3)return count;
            a=200;
            const item=keep(arguments);
            item[1]=90;
            delete item.length;
            return [item[0],b,arguments[1],arguments.length===undefined,count];
          }
          function indexed(one,two){let n=arguments.length;const out=[];for(let i=0;i<n;i++)out.push(arguments[i]);return out}
          function duplicate(a,a){let n=arguments.length; a=8;return [n,arguments[0],arguments[1]]}
          function escaped(a){let n=arguments.length;return ()=>[n,arguments.length,arguments[0]]}
          function rebind(a){let n=arguments.length;arguments=undefined;try{return arguments.length}catch{return n}}
          function dynamic(a){let n=arguments.length;eval('arguments.length=17');return n+arguments.length}
          for(let i=0;i<512;i++){
             if(alias(i)!==1||alias(i,2)!==2||strict(i)!==1||strict()!==0||indexed(i,2)[0]!==i)throw Error("arity");
          }
          return [alias(1,2,3),strict(4,5,6),indexed(1,2,3,4),duplicate(1,2),escaped(6,7)(),rebind(1,2),dynamic(1)];
        })()"#,
    ]);
    assert_eq!(
        result,
        serde_json::json!([
            ["new", 2, 3, 3, 7, true, "other", "other3"],
            [4, 5, 90, true, 3],
            [1, 2, 3, 4],
            [2, 1, 8],
            [2, 2, 6],
            2,
            18
        ])
    );
}

#[test]
fn array_and_string_lookups_observe_later_prototype_edits() {
    let values = json(&[
        "eval",
        "--html",
        "<!doctype html>",
        "--script",
        r#"(()=>{
          function read(x){return x.extra}
          function call(x){return x.indexOf('xy',1)}
          const list=[[],{a:4},[2],{b:5},{c:3},[4,5]];
          for(let i=0;i<2048;i++){
            if(read(list[i%list.length])!==undefined||call("xxy")!==1)throw Error("unexpected value");
          }
          const log=[];
          Object.defineProperty(Array.prototype,'extra',{configurable:true,get(){return this.length+11}});
          log.push(read(list[0]),read(list[5]),read(list[3])===undefined);
          delete Array.prototype.extra;
          list[0].extra="own";
          log.push(read(list[0]),read(list[2])===undefined);
          const original=String.prototype.indexOf;
          Object.defineProperty(String.prototype,'indexOf',{configurable:true,get(){
            log.push('getter');return function(a,b){'use strict';return [this,a,b]}
          }});
          log.push(call("test"));
          Object.defineProperty(String.prototype,'indexOf',{configurable:true,writable:true,value:original});
          log.push(call("zxy"));
          return log;
        })()"#,
    ]);
    assert_eq!(
        values,
        serde_json::json!([11, 13, true, "own", true, "getter", ["test", "xy", 1], 1])
    );
}

#[test]
fn hot_primitive_calls_preserve_string_units_and_fallbacks() {
    let result = json(&[
        "eval",
        "--html",
        "<!doctype html>",
        "--script",
        r#"(()=>{
        const owned=Object.prototype.hasOwnProperty;
        function has(o,k){return owned.call(o,k)}
        function search(s,n,p){return [s.indexOf(n,p),s.includes(n,p),s.startsWith(n,p),s.endsWith(n,p)]}
        function parse(s){return Number(s)}
        const item={a:4,b:undefined};
        for(let i=0;i<1024;i++){
          if(!has(item,'b')||has(item,'x')||parse(" 421 ")!==421||search("beta","ta",2)[0]!==2)throw Error("hot path");
        }
        let calls=0;
        const wrapped=new Proxy(item,{getOwnPropertyDescriptor(t,k){calls++;return Object.getOwnPropertyDescriptor(t,k)}});
        const key={toString(){calls++;return "a"}};
        const values=[has(wrapped,key),calls,search("a😀b","b",3),search("abc","",Infinity),search("abc","bc",NaN),search("a😀b","\ude00",2),search("abc","ab",2.8)];
        try{search("abc",/b/,1)}catch(e){values.push(e.name)}
        values.push(parse({valueOf(){calls++;return 82}}),calls,Object.is(parse("-0"),-0));
        owned.call=()=>92;
        values.push(has(item,'x'));
        return values;
    })()"#,
    ]);
    assert_eq!(
        result,
        serde_json::json!([
            true,
            2,
            [3, true, true, false],
            [3, true, true, true],
            [1, true, false, false],
            [2, true, true, false],
            [-1, false, false, true],
            "TypeError",
            82,
            3,
            true,
            92
        ])
    );
}

#[test]
fn property_branches_recheck_accessors_and_preserve_throw_order() {
    let output = json(&[
        "eval",
        "--html",
        "<!doctype html>",
        "--script",
        r#"(()=>{
          function branch(obj){
            if(obj.flag) return 1;
            if(!obj.next)return 2;
            return 3;
          }
          const obj={flag:true,next:false};
          for(let i=0;i<2048;i++){obj.flag=i%2;if(branch(obj)!==(i%2?1:2))throw Error("branch")}
          let reads=0;
          const out=[branch({}),branch({flag:0n,next:3n}),branch({flag:NaN,next:""}),branch({flag:"0"}),branch({flag:[]}),branch({flag:document.all})];
          Object.defineProperty(obj,"flag",{configurable:true,get(){reads++;return false}});
          Object.defineProperty(obj,"next",{get(){reads++;throw Error("stop")}});
          try{branch(obj)}catch(e){out.push([e.message,reads])}
          delete obj.flag;
          const proxy=new Proxy(obj,{get(t,k){reads++;return k==="next"}});
          out.push(branch(proxy),reads);
          function test(a,b){return [a===b,a==b,a!==b,a!=b]}
          for(let i=0;i<1024;i++) {
            const x="str"+i,y=("xx"+x).slice(2);
            if(!test(x,y)[0]||test(x,y+"a")[1])throw Error("compare");
          }
          out.push(test("😀","a\ude00"), test("ö","ö"));
          return out;
        })()"#,
    ]);
    assert_eq!(
        output,
        serde_json::json!([
            2,
            3,
            2,
            1,
            1,
            2,
            ["stop", 2],
            3,
            4,
            [false, false, true, true],
            [true, true, false, false]
        ])
    );
}

#[test]
fn repeated_keyed_stores_observe_inherited_descriptors_and_extensibility() {
    let value = json(&[
        "eval",
        "--html",
        "<!doctype html>",
        "--script",
        r#"(()=>{
        const proto={}; const k=Symbol("dynamic");
        function fill(o,key,n){'use strict';o[key]=n;return o}
        function warm() {
          for(let i=0;i<1024;i++){
            const o=Object.create(proto);
            fill(o,"a",i);fill(o,"b",i+1);fill(o,k,i+2);fill(o,"a",i+3);
            if(o.a!==i+3||o.b!==i+1||o[k]!==i+2)throw Error("key");
          }
        }
        warm();
        const events=[];
        Object.defineProperty(proto,"a",{set(x){events.push("setter",x)},configurable:true});
        const a=fill(Object.create(proto),"a",42);
        events.push(Object.hasOwn(a,"a"));
        delete proto.a;
        warm();
        Object.defineProperty(proto,"a",{value:2,writable:false,configurable:true});
        try{fill(Object.create(proto),"a",3)}catch(e){events.push(e.name)}
        delete proto.a;
        warm();
        try{fill(Object.preventExtensions(Object.create(proto)),"a",2)}catch(e){events.push(e.name)}
        const o=fill(Object.create(proto),"a",2);
        Object.defineProperty(o,"a",{writable:false});
        try{fill(o,"a",3)}catch(e){events.push(e.name)}
        events.push(o.a,fill({},"9",8)[9]);
        return events;
    })()"#,
    ]);
    assert_eq!(
        value,
        serde_json::json!([
            "setter",
            42,
            false,
            "TypeError",
            "TypeError",
            "TypeError",
            2,
            8
        ])
    );
}

#[test]
fn direct_host_calls_keep_reentry_exceptions_and_the_live_receiver() {
    let value = json(&[
        "eval",
        "--html",
        "<!doctype html><div data-n=3>one</div><div></div>",
        "--script",
        r#"(()=>{
          const n=document.querySelector("div"), other=n.nextSibling;
          let count=0,first=0;
          function hot(q,run){
            const body=q.textContent;
            const name=q.getAttribute("data-n");
            if(run)q.dispatchEvent(new Event("tick"));
            return [body,name,q.nextSibling===other];
          }
          n.addEventListener("tick",()=>{
            count++;first+=Number(hot(n,false)[1]);
            if(count===200)n.textContent="two";
          });
          for(let i=0;i<512;i++)hot(n,true);
          const result=hot(n,false);
          n.getAttribute=function(key){if(this!==n)throw Error("receiver");return key};
          result.push(hot(n,false)[1]);
          delete n.getAttribute;
          Object.defineProperty(n,"textContent",{get(){throw Error("getter")}});
          try{hot(n,false)}catch(e){result.push(e.message)}
          result.push(count,first);
          return result;
        })()"#,
    ]);
    assert_eq!(
        value,
        serde_json::json!(["two", "3", true, "data-n", "getter", 512, 1536])
    );
}

#[test]
fn compiled_host_reads_recheck_document_methods_and_collection_shapes() {
    let value = json(&[
        "eval",
        "--html",
        "<!doctype html><p>one</p><p>two</p>",
        "--script",
        r#"(()=>{
           const doc=document;
           const saved=Document.prototype.createElement;
           const build=(d,name)=>d.createElement(name);
           function read(list) {let text="";for(const node of list)text+=node.textContent;return text}
           const nodes=doc.querySelectorAll("p"),live=doc.getElementsByTagName("p");
           for(let i=0;i<512;i++){
             if(build(doc,"i").nodeName!=="I"||read(nodes)!=="onetwo"||read(live)!=="onetwo")throw Error("wrapper");
           }
           const log=[];
           Object.defineProperty(doc,"createElement",{get(){log.push("own");return function(n){return [this===doc,n]};},configurable:true});
           log.push(build(doc,"x"));
           delete doc.createElement;
           Document.prototype.createElement=function(n){return n+"!"};
           log.push(build(doc,"changed"));
           Document.prototype.createElement=saved;
           log.push(build(doc,"em").nodeName);
           doc.body.firstElementChild.remove();
           log.push(read(live),read(nodes));
           Object.defineProperty(nodes,"length",{value:1,configurable:true});
           log.push(read(nodes));
           delete nodes.length;
           const custom={[Symbol.iterator]:function*(){yield nodes[1]}};
           log.push(read(custom),read(nodes));
           return log;
        })()"#,
    ]);
    assert_eq!(
        value,
        serde_json::json!([
            "own",
            [true, "x"],
            "changed!",
            "EM",
            "two",
            "onetwo",
            "one",
            "two",
            "onetwo"
        ])
    );
}

#[test]
fn grouped_arguments_preserve_order_through_long_and_partial_calls() {
    let value = json(&[
        "eval",
        "--html",
        "<!doctype html>",
        "--script",
        r#"(()=>{
        const symbol=Symbol(),ref={tag:3},text="abc".repeat(12).slice(1);
        function many(a,b,c,d,e,f,g,h,i,j,k,l,m,n,o,p){
           return [a===ref,b===symbol,c===text,d===400n,e===ref,f===symbol,g===text,h===400n,i===ref,j===symbol,k===text,l===400n,m,n,o,p];
        }
        function run(a,b,c,d) {
           const first=many(a,b,c,d,a,b,c,d,a,b,c,d);
           const last=many(a,b,c,d,a,b,c,d,a,b,c,d,1,2,3,4);
           return [first.slice(0,12).every(Boolean),first.slice(12).every(v=>v===undefined),last.slice(12)];
        }
        let answer;
        for(let n=0;n<1024;n++)answer=run(ref,symbol,text,400n);
        let log=[];
        const side=i=>{log.push(i);if(i===3)throw Error("third");return i};
        function invoke(a,b){try{many(a,b,side(1),a,b,side(2),a,b,side(3),side(4))}catch(e){log.push(e.message)}}
        for(let i=0;i<256;i++){log.length=0;invoke(ref,text)}
        return [answer,log];
    })()"#,
    ]);
    assert_eq!(
        value,
        serde_json::json!([[true, true, [1, 2, 3, 4]], [1, 2, 3, "third"]])
    );
}

#[test]
fn compiled_dense_switch_tables_and_resumption_keep_exact_targets() {
    let result = json(&[
        "eval",
        "--html",
        "<!doctype html>",
        "--script",
        r#"(()=>{
       const get={get val(){return 19}};
       function choose(x,v) {
         let a=0,b=1,c=2,d=3,e=4,f=5,g=6,h=7,i=8,j=9,k=10,l=11,m=12,n=13,o=14,p=15,q=16,r=17,s=18;
         switch(x) {
           case 0: return a+b;
           case 1: return b+c;
           case 2: return c+d;
           case 3: return d+e;
           case 4: return e+f;
           case 5: return f+g;
           case 6: return g+h;
           case 7: return h+i;
           case 8: return i+j;
           case 9: return j+k;
           case 10: return k+l;
           case 11: return l+m;
           case 12: return m+n;
           case 13: return n+o;
           case 14: return o+p;
           case 15: return p+q;
           case 16: return q+r;
           case 17: return r+s;
           case 18: return s+v.val;
           default: throw Error("outside");
         }
       }
       let errors=0, checks=0;
       for(let i=0;i<4096;i++){
         const x=i%20;
         try {
            if(choose(x,get)!==2*x+1)throw Error("bad");
            checks++;
         }catch(e){if(x!==19||e.message!=="outside")throw e;errors++}
       }
       return [errors,checks,choose(18,{val:0})];
    })()"#,
    ]);
    assert_eq!(result, serde_json::json!([204, 3892, 18]));
}

#[test]
fn conditional_binding_checks_observe_changes_tdz_and_dynamic_scopes() {
    let result = json(&[
        "eval",
        "--html",
        "<!doctype html>",
        "--script",
        r#"(()=>{
            let flag;
            function change(x){flag=x}
            function go(){if(!flag)return 0;return 1}
            let answers=0;
            for(let i=0;i<2048;i++){change(i%2);answers+=go()}
            let values=[];
            for(const x of [null,undefined,{},[],0n,4n,NaN,"","x",document.all]){
              change(x);values.push(go())
            }
            let check;
            function tdz(){
              function inner(){if(value)return 1;return 2}
              try{inner()}catch(e){check=e.name}
              let value="yes";return inner()
            }
            function dynamic(v){with (v){if(flag)return true;return false}}
            return [answers,values,tdz(),check,dynamic({flag:true}),dynamic({flag:false})];
        })()"#,
    ]);
    assert_eq!(
        result,
        serde_json::json!([
            1024,
            [0, 0, 1, 1, 0, 1, 0, 0, 1, 0],
            1,
            "ReferenceError",
            true,
            false
        ])
    );
}

#[test]
fn peer_indexed_collections_use_live_values_and_owned_iterator_overrides() {
    let result = json(&[
        "eval",
        "--html",
        r#"<!doctype html><iframe srcdoc="<html lang='en' title='test'><body>x</body></html>"></iframe>"#,
        "--script",
        r#"(()=>{
            const frame=document.querySelector('iframe'),peer=frame.contentWindow;
            const root=frame.contentDocument.documentElement;
            const attrs=root.attributes;
            const names=[...attrs].map(a=>a.name+'='+a.value);
            const it=attrs[Symbol.iterator]();
            const first=it.next().value.name;
            root.setAttribute('data-new','added');
            const rest=Array.from(it,a=>a.name);
            const original=Array.prototype.values;
            let after;
            try {
              Array.prototype.values=function(){throw Error("wrong realm")};
              after=[...attrs].map(a=>a.name);
            } finally {Array.prototype.values=original}
            return [names,first,rest,after,Symbol.iterator in attrs,
                    [...root.childNodes].map(n=>n.nodeName)];
        })()"#,
    ]);
    assert_eq!(
        result,
        serde_json::json!([
            ["lang=en", "title=test"],
            "lang",
            ["title", "data-new"],
            ["lang", "title", "data-new"],
            true,
            ["HEAD", "BODY"]
        ])
    );
}

#[test]
fn imported_iterators_use_the_creating_window_and_has_does_not_read() {
    let output = json(&[
        "eval",
        "--html",
        r#"<!doctype html><iframe srcdoc="<script>
        self.reads=0;
        self.example={
          get [Symbol.iterator]() {
            self.reads++;
            return function(){
              let done=false;
              return {next(){
                if(done)return {done:true};
                done=true;
                return {value:17,done:false}
              }}
            }
          }
        };
    </script>"></iframe>"#,
        "--script",
        r#"(()=>{
        const frame=document.querySelector('iframe').contentWindow;
        const obj=frame.example;
        const present=Symbol.iterator in obj;
        const before=frame.reads;
        return [present,before,[...obj],frame.reads];
    })()"#,
    ]);
    assert_eq!(output, serde_json::json!([true, 0, [17], 1]));
}

#[test]
fn nested_dom_calls_keep_the_incumbent_realm_and_limits() {
    let result = json(&[
        "eval",
        "--html",
        "<!doctype html><body><button>ok</button>",
        "--script",
        r#"(()=>{
       const root=document.querySelector("button"); let called=0,checks=0;
       function nested(doc,i) {
         const el=doc.createElement(i%2?"section":"aside");
         el.setAttribute("title",i);
         return el.ownerDocument===doc && el.getAttribute("title")===String(i) &&
                el instanceof HTMLElement && Object.getPrototypeOf(el)===HTMLElement.prototype;
       }
       function middle(i) {return nested(document,i)}
       function fire(i){
         if(!middle(i))throw Error("realm");
         root.dispatchEvent(new Event("sample"));
       }
       root.addEventListener("sample",function(e){
          if(this===root&&e.target===this&&middle(called))checks++;
          called++;
       });
       for(let i=0;i<512;i++)fire(i);
       function recurse(n){
         if(n===0)return document.createElement("p");
         return recurse(n-1);
       }
       let error;
       try {recurse(100000)}catch(e){error=e.name}
       return [called,checks,error,recurse(9).ownerDocument===document];
    })()"#,
    ]);
    assert_eq!(result, serde_json::json!([512, 512, "RangeError", true]));
}
