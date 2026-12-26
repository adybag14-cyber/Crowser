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
