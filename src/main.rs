mod capture;
mod cli;
mod job;
mod net;
mod page;
mod pdf;
mod read;
mod render;

const STACK: usize = 32 * 1024 * 1024;

fn dispatch() -> anyhow::Result<u8> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    cli::run(args)
}
fn main() -> std::process::ExitCode {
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
