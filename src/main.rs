//! herdr-usage: usage limits of every herdr agent CLI logged in on this machine.

mod cache;
mod model;
mod providers;
mod render;
mod tui;
mod util;

use std::io::IsTerminal;

const HELP: &str = "herdr-usage — usage limits of the agent CLIs logged in on this machine

Usage: herdr-usage [COMMAND] [--force]

Commands:
  tui     Interactive view (default in a terminal)
  table   Plain text table (default when not a terminal)
  line    One line for the herdr tab bar
  json    Reports as JSON

Options:
  --force     Fetch now instead of using results younger than 5 minutes
  --version   Print version";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let force = args.iter().any(|a| a == "--force");
    let cmd = args.iter().find(|a| !a.starts_with('-')).map(String::as_str);
    if args.iter().any(|a| a == "-h" || a == "--help") {
        println!("{HELP}");
        return;
    }
    if args.iter().any(|a| a == "-V" || a == "--version") {
        println!("herdr-usage {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    let collect = || cache::collect(&providers::all(), force);
    let interactive = std::io::stdout().is_terminal() && std::env::var("TERM").map_or(true, |t| t != "dumb");
    match cmd.unwrap_or(if interactive { "tui" } else { "table" }) {
        "tui" if interactive => {
            if let Err(e) = tui::run() {
                eprintln!("herdr-usage: {e}");
                std::process::exit(1);
            }
        }
        "tui" | "table" => println!("{}", render::table(&collect(), util::now())),
        "line" => println!("{}", render::line(&collect(), util::now())),
        "json" => println!("{}", serde_json::to_string_pretty(&collect()).unwrap_or_default()),
        other => {
            eprintln!("unknown command: {other}\n\n{HELP}");
            std::process::exit(2);
        }
    }
}
