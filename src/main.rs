mod agent;
mod browser;
mod capture;
mod cdp;
mod cli;
mod driver;
mod job;
mod net;
mod page;
mod pdf;
mod read;
mod render;
mod script;
mod server;
mod tools;
mod worker;

const STACK: usize = catpaw_engine::PAGE_STACK_SIZE;

fn dispatch() -> anyhow::Result<u8> {
    let args: Vec<String> = std::env::args().skip(1).collect();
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
    if std::env::args().nth(1).as_deref() == Some("serve") {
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
