//! `http-check`: one-request checks of the Rust HTTP client that the checker is to use (D35,
//! E0.2-T02-S02).
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **Each run MUST make exactly one request**: no loops, no retries, and no redirect followed,
//!   since following one is another request. A redirect is reported by its status and by the
//!   scheme, host and path of its `Location`, never its query string.
//! - **A run MUST NOT print a cookie's value or any secret.** A response's cookies are printed by
//!   name only, and a header's value is printed only when it is on [`output`]'s allowlist.
//! - **A request MUST NOT carry `X-Forwarded-For` or any other address it was not sent from.**
//! - The TLS backend is chosen when the binary is built, by the `rustls` (default) and
//!   `native-tls` features. When both are built in, `--tls` picks one for the run.

#[cfg(not(any(feature = "rustls", feature = "native-tls")))]
compile_error!(
    "http-check needs a TLS backend: build it with the `rustls` or `native-tls` feature."
);

mod akamai;
mod celebrity;
mod client;
mod norwegian;
mod output;
mod tls_echo;
mod utc;

use std::path::PathBuf;
use std::process::ExitCode;

use client::Backend;

const USAGE: &str = "\
Usage: http-check <command> [--tls <backend>] [--body-out <path>]

Each command makes exactly one request and prints its status, the relevant headers and a summary.

Commands:
  tls-echo      GET https://tls.peet.ws/api/all, a public TLS fingerprint echo
  akamai-echo   GET https://whatismyip.akamai.com/advanced?debug, Akamai's own echo
  celebrity     POST Celebrity's cruiseSearch GraphQL query for Terry's example search
  norwegian     GET Norwegian's search API for the same trip
  backends      List the TLS backends built in; makes no request

Options:
  --tls <backend>     rustls or native-tls, from those built in (default: rustls when built in)
  --body-out <path>   Also write the response body, decompressed, to this file
";

/// What one run is asked to do.
struct Invocation {
    command: String,
    backend: Backend,
    body_out: Option<PathBuf>,
}

fn parse(args: &[String]) -> Result<Invocation, String> {
    let mut command = None;
    let mut tls = None;
    let mut body_out = None;
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--tls" => tls = Some(rest.next().ok_or("--tls needs a backend name")?.clone()),
            "--body-out" => {
                body_out = Some(PathBuf::from(rest.next().ok_or("--body-out needs a path")?));
            }
            "-h" | "--help" => return Err(String::new()),
            flag if flag.starts_with('-') => return Err(format!("Unknown flag {flag}")),
            name if command.is_none() => command = Some(name.to_owned()),
            extra => return Err(format!("Unexpected argument {extra}")),
        }
    }
    Ok(Invocation {
        command: command.ok_or("No command given")?,
        backend: Backend::parse(tls.as_deref())?,
        body_out,
    })
}

fn run(invocation: &Invocation) -> Result<(), String> {
    let backend = invocation.backend;
    let exchange = match invocation.command.as_str() {
        "backends" => {
            println!("Built in: {}", Backend::built_in().join(", "));
            return Ok(());
        }
        "tls-echo" => tls_echo::fetch(backend)?,
        "akamai-echo" => akamai::fetch(backend)?,
        "celebrity" => celebrity::fetch(backend)?,
        "norwegian" => norwegian::fetch(backend)?,
        other => return Err(format!("Unknown command {other}")),
    };
    output::print_exchange(&exchange);
    if let Some(path) = &invocation.body_out {
        std::fs::write(path, &exchange.body)
            .map_err(|error| format!("Could not write the body to {}: {error}", path.display()))?;
        println!("Body written to {}", path.display());
    }
    println!();
    match invocation.command.as_str() {
        "tls-echo" => tls_echo::summarise(&exchange),
        "akamai-echo" => akamai::summarise(&exchange),
        "celebrity" => celebrity::summarise(&exchange),
        _ => norwegian::summarise(&exchange),
    }
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let invocation = match parse(&args) {
        Ok(invocation) => invocation,
        Err(message) => {
            if !message.is_empty() {
                eprintln!("Error: {message}\n");
            }
            eprint!("{USAGE}");
            return if message.is_empty() {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(2)
            };
        }
    };
    match run(&invocation) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("Error: {message}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::parse;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|arg| (*arg).to_owned()).collect()
    }

    #[test]
    fn a_command_parses_with_its_options() {
        let invocation = parse(&args(&["celebrity", "--body-out", "out.json"])).unwrap();
        assert_eq!(invocation.command, "celebrity");
        assert_eq!(invocation.body_out.unwrap().to_str(), Some("out.json"));
    }

    #[test]
    fn no_command_and_unknown_flags_are_refused() {
        assert!(parse(&[]).is_err());
        assert!(parse(&args(&["tls-echo", "--retry"])).is_err());
        assert!(parse(&args(&["tls-echo", "norwegian"])).is_err());
        assert!(parse(&args(&["tls-echo", "--tls", "schannel"])).is_err());
    }
}
