//! Saved scripts live in an independent Boa realm. Only JSON page calls cross
//! into the browser, and page JavaScript never sees the controller's bindings.
use crate::{
    page::quote,
    tools::{Settings, Tools, plain},
};
use anyhow::{Context as _, Result, anyhow, bail, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use boa_engine::{Context, Source};
use clap::Parser;
use serde_json::{Value as V, json};
use std::{fs, path::PathBuf};

#[derive(Parser)]
struct Run {
    file: PathBuf,
    #[command(flatten)]
    settings: Settings,
}
fn evaluate(cx: &mut Context, code: &str) -> Result<V> {
    cx.eval(Source::from_bytes(code))
        .and_then(|v| v.to_json(cx))
        .map(|v| v.unwrap_or_default())
        .map_err(|e| anyhow!("script_error: {e}"))
}
pub fn saved(tools: &mut Tools, script: &str) -> Result<V> {
    let mut cx = Context::default();
    cx.runtime_limits_mut().set_loop_iteration_limit(1_000_000);
    let methods = tools
        .schemas()
        .iter()
        .map(|s| s["name"].clone())
        .collect::<Vec<_>>();
    evaluate(&mut cx, &format!("const toolNames={};", json!(methods)))?;
    evaluate(&mut cx, include_str!("script.js"))?;
    evaluate(
        &mut cx,
        &format!(
            "void (async(page)=>{{\n{script}\n}})(page).then(value=>{{done=true;output=value??last}},err=>{{done=true;failure=String(err)}})"
        ),
    )?;
    for step in 1..=10000 {
        cx.run_jobs().map_err(|e| anyhow!("script_error: {e}"))?;
        if evaluate(&mut cx, "done")? == true {
            let fail = evaluate(&mut cx, "failure")?;
            if let Some(e) = fail.as_str() {
                bail!("script_error: {e}")
            }
            return evaluate(&mut cx, "output");
        }
        let call = evaluate(&mut cx, "getCall()")?;
        let name = call["name"]
            .as_str()
            .context("script_error: script stalled without a page call")?;
        let args = &call["args"];
        let result = tools.call(name, args).and_then(|v| {
            if name == "screenshot"
                && let Some(file) = call["path"].as_str()
            {
                save_png(tools, file, &v)?;
                return Ok(json!({"path":file,"width":v["width"],"height":v["height"]}));
            }
            Ok(v)
        });
        let (error, value) = match result {
            Ok(v) => (false, v),
            Err(e) => (true, V::from(format!("step {step} ({name}) failed: {e}"))),
        };
        evaluate(
            &mut cx,
            &format!(
                "void complete({error},JSON.parse({}))",
                quote(&value.to_string())
            ),
        )?;
    }
    bail!("timeout: saved script call limit")
}
pub fn save_png(tools: &Tools, file: &str, v: &V) -> Result<()> {
    let dir = tools
        .settings
        .download_dir
        .as_ref()
        .context("blocked: saving requires --download-dir")?;
    ensure!(
        !file.contains(['/', '\\', '\0', ':']) && file.to_ascii_lowercase().ends_with(".png"),
        "bad_request: expected a PNG filename"
    );
    let bytes = STANDARD.decode(v["base64"].as_str().context("internal: missing PNG")?)?;
    use std::io::Write;
    fs::File::create_new(dir.join(file))?.write_all(&bytes)?;
    Ok(())
}
pub fn run(args: Vec<String>) -> Result<u8> {
    let cfg = Run::parse_from(args);
    let script = fs::read_to_string(cfg.file).context("io: reading script")?;
    let mut tools = Tools::new(cfg.settings)?;
    println!("{}", plain(&saved(&mut tools, &script)?));
    Ok(0)
}
