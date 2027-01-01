use crate::{
    job::{COMMANDS, Job, failure},
    net::Session,
    render::{Output, ReadStart, begin_read, render, render_page},
};
use anyhow::{Context, Result, anyhow, bail, ensure};
use serde_json::{Value as V, json};
use std::{
    fs,
    io::{self, Write},
    path::Path,
};

const HELP: &str = r#"Crowser • headless browser
Usage: crowser COMMAND [OPTIONS] [URL...]

  html  text  markdown  links  metadata  tables  extract  eval  screenshot  pdf  render
  serve [--cdp] [--webdriver] [--mcp]      HTTP, browser automation or MCP
  mcp                                     newline JSON-RPC over standard I/O
  run FILE.js                             execute a saved page script
  agent                                   interactive browser
  doctor  reference  version  help

Input and output
  -                          Read UTF-8 HTML from standard input in place of a URL.
  --html HTML                Literal document. Optional URL supplies the base.
  --selector CSS             Use the first matching subtree
  --script JS                Script for eval or render data
  --spec JSON                Extraction fields, selectors and conversions
  --outputs LIST             render: screenshot,markdown,html,text,data
  --json  --timings          Result envelope and optional microsecond timings
  -o, --output FILE          Defaults to stdout. {n} is the one-based job index.
  --sync  -j, --concurrency N
  --no-links  --no-images  --main-only  --prefer-markdown

Browser
  --actions JSON  --wait-for CSS  --wait-function JS  --wait-until EVENT
  --timeout MS  --settle-ms MS  --delay-ms MS  --advance-ms MS
  --clock-ms MS  --seed TEXT  --no-javascript  --dark
  -H, --header 'Name: value'  -b, --cookie name=value  -A, --user-agent TEXT
  --cookie-file FILE  --cookie-jar FILE  --language TEXT  --proxy URL  --no-proxy LIST
  --block image,font,style,script,media,popup

Capture
  --viewport WIDTHxHEIGHT  --width N  --height N  --scale N  --full-page
  --format png|jpeg|csv|json  --quality 1..100  --transparent  --fixed-font NAME
  --paper letter|legal|A4|A3|WxH|'W H'  --margin LENGTHS  --page-ranges RANGES
  --landscape  --print-background  --header-footer  --outline"#;
fn cookie_input(raw: &str) -> Result<V> {
    if let Ok(v) = serde_json::from_str(raw) {
        return Ok(v);
    }
    let mut c = vec![];
    for line in raw
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.starts_with('#'))
    {
        let f = line.split('\t').collect::<Vec<_>>();
        if f.len() == 7 {
            c.push(
                json!({"domain":f[0],"path":f[2],"secure":f[3]=="TRUE","name":f[5],"value":f[6]}),
            )
        } else {
            ensure!(line.contains('='), "bad_request: malformed cookie");
            c.push(line.into())
        }
    }
    Ok(V::Array(c))
}
fn emit(path: &str, bytes: &[u8], sync: bool) -> Result<()> {
    if path == "-" {
        io::stdout()
            .lock()
            .write_all(bytes)
            .context("io: writing standard output")?
    } else {
        let mut f = fs::File::create(path).with_context(|| format!("io: creating {path}"))?;
        f.write_all(bytes).context("io: writing output")?;
        if sync {
            f.sync_all()?;
            #[cfg(unix)]
            if let Some(p) = Path::new(path).parent() {
                fs::File::open(if p.as_os_str().is_empty() {
                    Path::new(".")
                } else {
                    p
                })?
                .sync_all()?
            }
        }
    }
    Ok(())
}
pub fn run(args: Vec<String>) -> Result<u8> {
    let mut args = args.into_iter();
    let cmd = args.next().unwrap_or_else(|| "help".into());
    let mut args = args.peekable();
    match cmd.as_str() {
        "version" | "--version" | "-V" => {
            println!("crowser {}", env!("CARGO_PKG_VERSION"));
            return Ok(0);
        }
        "doctor" => {
            println!(
                "Crowser {} • {} {} • {} logical CPUs • memory limits per job",
                env!("CARGO_PKG_VERSION"),
                std::env::consts::OS,
                std::env::consts::ARCH,
                std::thread::available_parallelism()?.get()
            );
            return Ok(0);
        }
        "reference" => {
            println!(
                "{}",
                json!({"commands":COMMANDS,"defaults":Job::default(),"exits":{"success":0,"usage":2,"io":3,"load":4,"timeout":5,"render":6}})
            );
            return Ok(0);
        }
        "help" | "--help" | "-h" => {
            println!("{HELP}");
            return Ok(0);
        }
        _ => ensure!(
            cmd == "eval" || COMMANDS.contains(&cmd.as_str()),
            "bad_request: unknown command {cmd} (see --help)"
        ),
    }
    let mut data = json!({});
    let mut urls = vec![];
    let mut output = "-".to_owned();
    let mut sync = false;
    let mut jar = None;
    let mut cookies = vec![];
    let mut viewport = false;
    let mut workers = 4usize;
    while let Some(arg) = args.next() {
        if arg == "--" {
            urls.extend(args);
            break;
        }
        if !arg.starts_with('-') || arg == "-" {
            urls.push(arg);
            continue;
        }
        let (option, assigned) = arg
            .split_once('=')
            .map_or((arg.as_str(), None), |(k, v)| (k, Some(v.to_string())));
        let mut value = || {
            assigned
                .clone()
                .or_else(|| args.next())
                .with_context(|| format!("bad_request: {option} requires a value"))
        };
        let key = match option {
            "-o" => "output",
            "-H" => "header",
            "-b" => "cookie",
            "-A" => "user-agent",
            "-j" => "concurrency",
            "-h" => "help",
            "--timeout" => "timeout-ms",
            "--no-js" => "no-javascript",
            "--wait-selector" => "wait-for",
            _ => option
                .strip_prefix("--")
                .context("bad_request: unknown short flag")?,
        }
        .replace('-', "_");
        ensure!(
            !viewport || !matches!(key.as_str(), "width" | "height"),
            "bad_request: conflicting viewport"
        );
        match key.as_str() {
            "help" => {
                println!("{HELP}");
                return Ok(0);
            }
            "output" => output = value()?,
            "concurrency" => {
                workers = value()?
                    .parse()
                    .context("bad_request: invalid concurrency")?
            }
            "sync" => sync = true,
            "header" => {
                let h = value()?;
                let (k, v) = h
                    .split_once(':')
                    .context("bad_request: expected name: value")?;
                ensure!(
                    !matches!(
                        k.trim().to_ascii_lowercase().as_str(),
                        "host" | "connection" | "transfer-encoding" | "content-length"
                    ),
                    "bad_request: reserved header"
                );
                data["headers"][k.trim()] = v.trim().into()
            }
            "cookie" => {
                let c = value()?;
                ensure!(c.contains('='), "bad_request: expected name=value");
                cookies.push(V::from(c))
            }
            "cookie_file" => match cookie_input(
                &fs::read_to_string(value()?).context("io: reading cookie file")?,
            )? {
                V::Array(list) => cookies.extend(list),
                V::Object(map) => {
                    for (k, v) in map {
                        cookies.push(json!({"name":k,"value":v}))
                    }
                }
                _ => bail!("bad_request: invalid cookie file"),
            },
            "cookie_jar" => jar = Some(value()?),
            "viewport" => {
                ensure!(
                    data["width"].is_null() && data["height"].is_null(),
                    "bad_request: conflicting viewport"
                );
                viewport = true;
                let s = value()?;
                let (w, h) = s
                    .split_once('x')
                    .context("bad_request: expected WIDTHxHEIGHT")?;
                data["width"] = w
                    .parse::<u32>()
                    .context("bad_request: invalid width")?
                    .into();
                data["height"] = h
                    .parse::<u32>()
                    .context("bad_request: invalid height")?
                    .into()
            }
            "outputs" | "block" | "no_proxy" | "block_hosts" => {
                let mut list = data[&key].as_array().cloned().unwrap_or_default();
                list.extend(value()?.split(',').map(|v| V::from(v.trim())));
                data[&key] = V::Array(list)
            }
            "no_javascript" | "no_images" | "no_links" => data[&key[3..]] = false.into(),
            "json" | "timings" | "dark" | "main_only" | "prefer_markdown" | "full_page"
            | "transparent" | "landscape" | "print_background" | "header_footer" | "outline"
            | "insecure" | "reduced_motion" | "print_media" => data[&key] = true.into(),
            "spec" | "actions" | "clip" | "quality" | "timeout_ms" | "scale" | "width"
            | "height" | "delay_ms" | "advance_ms" | "settle_ms" | "clock_ms" => {
                data[&key] = serde_json::from_str(&value()?)
                    .with_context(|| format!("bad_request: invalid {option}"))?
            }
            "html" | "selector" | "format" | "script" | "paper" | "margin" | "page_ranges"
            | "user_agent" | "language" | "proxy" | "seed" | "wait_for" | "wait_function"
            | "wait_until" | "text_aa" | "fixed_font" | "animations" => {
                data[&key] = value()?.into()
            }
            _ => bail!("bad_request: unknown flag {option}"),
        }
    }
    ensure!(
        (1..=64).contains(&workers),
        "bad_request: concurrency must be 1..64"
    );
    if urls.len() > usize::from(data["html"].is_null()) {
        if matches!(cmd.as_str(), "eval" | "evaluate") && data["script"].is_null() {
            data["script"] = urls.pop().unwrap().into()
        }
        if cmd == "extract" && data["spec"].is_null() {
            data["spec"] =
                serde_json::from_str(&urls.pop().unwrap()).context("bad_request: invalid spec")?
        }
    }
    if data["html"].is_null() && urls.iter().any(|url| url == "-") {
        use std::io::Read;
        ensure!(
            urls.len() == 1,
            "bad_request: stdin requires a single input"
        );
        let mut html = String::new();
        // Read at most one byte beyond the normal document limit.
        io::stdin()
            .lock()
            .take(64 * 1024 * 1024 + 1)
            .read_to_string(&mut html)
            .context("io: reading HTML from stdin")?;
        data["html"] = html.into();
        urls.clear();
    }
    if let Some(proxy) = data["proxy"].as_str() {
        if !proxy.contains("://") {
            data["proxy"] = format!("http://{proxy}").into()
        } else {
            ensure!(
                proxy.starts_with("http://")
                    || proxy.starts_with("https://")
                    || proxy.starts_with("socks5://"),
                "bad_request: invalid proxy scheme"
            )
        }
    }
    if !cookies.is_empty() {
        data["cookies"] = cookies.into()
    }
    if data["format"].is_null()
        && cmd == "screenshot"
        && output.to_ascii_lowercase().ends_with(".jpg")
        || cmd == "screenshot"
            && data["format"].is_null()
            && output.to_ascii_lowercase().ends_with(".jpeg")
    {
        data["format"] = "jpeg".into()
    }
    let many = urls.len() > 1;
    ensure!(
        !many || jar.is_none(),
        "bad_request: cookie jar requires one URL"
    );
    if many && output == "-" {
        data["json"] = true.into()
    }
    if many && output != "-" {
        ensure!(
            output.contains("{n}"),
            "bad_request: batch files require {{n}} in the filename"
        )
    }
    if urls.is_empty() {
        urls.push(String::new())
    }
    let mut session = Session {
        private: true,
        files: true,
        ..Default::default()
    };
    if let Some(file) = &jar
        && Path::new(file).exists()
    {
        session.jar = Some(fs::read_to_string(file).context("io: reading cookie jar")?)
    }
    let structured_errors = data["json"] == true || data["timings"] == true;
    let mut exit = 0;
    enum Pending<T> {
        Ready(T),
        Worker(std::sync::mpsc::Receiver<T>, std::thread::JoinHandle<()>),
    }
    // A bounded batch keeps the order of both stdout and file numbers.
    for (i, group) in urls.chunks(workers).enumerate() {
        let mut results = vec![];
        for (offset, url) in group.iter().enumerate() {
            let id = (i * workers + offset + 1).to_string();
            data["url"] = url.clone().into();
            let mut sess = session.clone();
            // A single job owns its complete input, including large inline documents.
            let input = if many { data.clone() } else { data.take() };
            let j = Job::parse(&cmd, input)?;
            let name = id.clone();
            let until = std::time::Instant::now() + std::time::Duration::from_millis(j.timeout_ms);
            let work = if many {
                ReadStart::Page(None)
            } else if sess.init.is_empty() && crate::page::inline_read(&j) {
                let result = render(&mut sess, &j, &name);
                ReadStart::Finished(if std::time::Instant::now() >= until {
                    Err(anyhow!("timeout: page deadline exceeded"))
                } else {
                    result
                })
            } else {
                begin_read(&mut sess, &j, &name)
            };
            let pending = match work {
                ReadStart::Finished(result) => Pending::Ready((sess, result)),
                ReadStart::Page(prepared) => {
                    let (tx, rx) = std::sync::mpsc::sync_channel(1);
                    let handle = std::thread::Builder::new()
                        .name(format!("page-{name}"))
                        .stack_size(crate::STACK)
                        .spawn(move || {
                            let result = match prepared {
                                Some(input) => render_page(&mut sess, &j, &name, *input),
                                None => render(&mut sess, &j, &name),
                            };
                            let _ = tx.send((sess, result));
                        })?;
                    Pending::Worker(rx, handle)
                }
            };
            results.push((id, until, pending))
        }
        for (id, until, pending) in results {
            // An outer deadline also covers native calls where the script
            // interpreter cannot reach another interrupt check.
            let (sess, result) = match pending {
                Pending::Ready(pair) => pair,
                Pending::Worker(rx, handle) => match rx
                    .recv_timeout(until.saturating_duration_since(std::time::Instant::now()))
                {
                    Ok(pair) => {
                        let _ = handle.join();
                        pair
                    }
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => (
                        session.clone(),
                        Err(anyhow!("timeout: page deadline exceeded")),
                    ),
                    Err(_) => (
                        session.clone(),
                        Err(anyhow!("internal: page worker stopped")),
                    ),
                },
            };
            let path = output.replace("{n}", &id);
            match result {
                Ok(Output { bytes, .. }) => emit(&path, &bytes, sync)?,
                Err(e) => {
                    let (code, _, error) = failure(&e, &id);
                    exit = exit.max(code);
                    if structured_errors {
                        emit(&path, format!("{error}\n").as_bytes(), sync)?
                    } else {
                        eprintln!("crowser: page {id}: {e}")
                    }
                }
            }
            if let Some(file) = &jar
                && let Some(text) = sess.jar
            {
                emit(file, text.as_bytes(), sync)?
            }
        }
    }
    Ok(exit)
}
