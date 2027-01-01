#[cfg(target_os = "linux")]
mod accessibility;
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

fn dispatch(args: Vec<String>) -> anyhow::Result<u8> {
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
// Native libraries and thread startup still use glibc even with mimalloc
// as the Rust allocator. Each glibc arena can reserve 64 MiB of address
// space, leaving very little for the DOM, script heap and page stacks.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn configure_arenas() {
    if std::env::var_os("MALLOC_ARENA_MAX").is_some()
        || std::env::var_os("MALLOC_ARENA_TEST").is_some()
        || std::env::var_os("GLIBC_TUNABLES").is_some_and(|s| {
            s.to_string_lossy()
                .split(':')
                .any(|v| v.starts_with("glibc.malloc.arena_"))
        })
    {
        return;
    }
    let mut limit = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    // SAFETY: limit is writable and getrlimit does not retain the pointer.
    if unsafe { libc::getrlimit(libc::RLIMIT_AS, &mut limit) } != 0
        || limit.rlim_cur == libc::RLIM_INFINITY
    {
        return;
    }
    let count = limit.rlim_cur / (512 * 1024 * 1024);
    if count < 16 {
        // SAFETY: main runs before any browser thread. M_ARENA_MAX accepts
        // a positive int. Keep the process default on an unsupported libc.
        unsafe {
            libc::mallopt(libc::M_ARENA_MAX, count.max(1) as libc::c_int);
        }
    }
}

fn main() -> std::process::ExitCode {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    configure_arenas();
    // The CLI sizes a page thread for jobs that need one. Persistent controllers run
    // directly on a page thread, while the HTTP supervisor stays on the main thread.
    let args: Vec<_> = std::env::args().skip(1).collect();
    if !matches!(
        args.first().map(String::as_str),
        Some("__worker" | "mcp" | "agent" | "run")
    ) {
        return match dispatch(args) {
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
        .spawn(move || dispatch(args))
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
