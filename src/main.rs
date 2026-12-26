mod agent;
mod browser;
mod capture;
mod cdp;
mod cli;
mod driver;
mod fonts;
mod job;
mod net;
mod page;
mod pdf;
mod read;
mod render;
mod script;
mod server;
mod sheets;
mod tools;
mod worker;

// The Linux workers perform many small, short-lived DOM and JS allocations.
// Use the same allocator on glibc and musl. Other targets retain the system one.
#[cfg(target_os = "linux")]
#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

const STACK: usize = catpaw_engine::PAGE_STACK_SIZE;

fn dispatch() -> anyhow::Result<u8> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args
        .iter()
        .any(|s| s == "--remote-debugging-port" || s.starts_with("--remote-debugging-port="))
        && !args.first().is_some_and(|s| s == "serve")
    {
        let mut launch = vec!["serve".to_string(), "--cdp".to_string()];
        launch.extend(args.into_iter().filter(|s| {
            !s.starts_with("--headless")
                && !matches!(
                    s.as_str(),
                    "--disable-gpu" | "--no-first-run" | "--no-default-browser-check"
                )
        }));
        return server::serve(launch);
    }
    match args.first().map(String::as_str) {
        Some("serve") => server::serve(args),
        Some("__worker") => worker::child(),
        Some("mcp") if args.iter().any(|x| x == "--http") => server::serve(
            args.into_iter()
                .map(|a| if a == "--http" { "--mcp".into() } else { a })
                .collect(),
        ),
        Some("agent") => agent::run(args),
        Some("run") => script::run(args),
        Some("mcp") => tools::stdio(args),
        _ => cli::run(args),
    }
}
fn main() -> std::process::ExitCode {
    // The CLI starts a stack-sized thread per job. Persistent controllers run
    // directly on a page thread, while the HTTP supervisor stays on the main thread.
    if !matches!(
        std::env::args().nth(1).as_deref(),
        Some("__worker" | "mcp" | "agent" | "run")
    ) {
        return match dispatch() {
            Ok(code) => code.into(),
            Err(e) => {
                eprintln!("crowser: {e:#}");
                job::failure(&e, "1").0.into()
            }
        };
    }
    let result = std::thread::Builder::new()
        .name("browser".into())
        .stack_size(STACK)
        .spawn(dispatch)
        .expect("starting browser")
        .join();
    match result {
        Ok(Ok(code)) => code.into(),
        Ok(Err(e)) => {
            eprintln!("crowser: {e:#}");
            job::failure(&e, "1").0.into()
        }
        Err(_) => 6.into(),
    }
}
