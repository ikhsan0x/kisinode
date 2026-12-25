//! `kisinode`: runs a node and offers a simple wallet on the command line.

mod cli;

use clap::Parser;

fn main() {
    if let Err(error) = cli::run(cli::Cli::parse()) {
        eprintln!("Error: {error:#}");
        std::process::exit(1);
    }
}
