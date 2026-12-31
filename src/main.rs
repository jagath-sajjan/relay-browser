#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod desktop;
mod fixture;

const USAGE: &str = "Usage: relay [URL | FILE.relay | --fixture PORT]";

fn start() -> Result<(), Box<dyn std::error::Error>> {
    use desktop::Startup;
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    match args.as_slice() {
        [] => desktop::run(None),
        [flag, port] if flag == "--fixture" => {
            let port = port.to_str().ok_or(USAGE)?.parse()?;
            fixture::run(port, |port| println!("http://127.0.0.1:{port}"))?;
            Ok(())
        }
        [flag] if flag == "--help" || flag == "-h" => {
            println!("{USAGE}");
            Ok(())
        }
        [value] => {
            if let Some(url) = value.to_str().and_then(|s| relay::address::open(s).ok()) {
                desktop::run(Some(Startup::Page(url)))
            } else if std::path::Path::new(value)
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("relay"))
            {
                desktop::run(Some(Startup::Import(value.into())))
            } else {
                Err("Expected a local URL or .relay file".into())
            }
        }
        _ => Err(USAGE.into()),
    }
}

fn main() -> std::process::ExitCode {
    match start() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("RELAY: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}
