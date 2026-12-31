use std::path::{Path, PathBuf};

use anyhow::{Result, ensure};
use clap::Subcommand;
use kisinode::dashboard;

use super::cloudflare::{self, Server, Setup};

#[derive(Subcommand)]
pub enum Command {
    /// Make a new login code and show it. Older codes and their logins end.
    Code {
        /// Folder with the data of the node.
        dir: PathBuf,
    },
    /// Set the public name under which the dashboard is reached, such as through a
    /// tunnel. Without it, only localhost works.
    Host {
        /// Folder with the data of the node.
        dir: PathBuf,
        /// Such as validator.example.com.
        #[arg(required_unless_present = "remove", conflicts_with = "remove")]
        name: Option<String>,
        /// Allow only localhost again.
        #[arg(long)]
        remove: bool,
    },
    /// Reach the dashboard under a name of your own at Cloudflare, through a tunnel
    /// and behind a login by email. Needs root.
    Connect {
        /// Such as validator.example.com. Its domain must be at Cloudflare.
        name: String,
        /// Folder with the data of the node.
        #[arg(default_value = cloudflare::DATA)]
        dir: PathBuf,
    },
    /// Remove what `connect` made. Needs root.
    Disconnect {
        /// Folder with the data of the node, if it was moved.
        dir: Option<PathBuf>,
        /// Only remove what is on this server, without a token.
        #[arg(long)]
        local_only: bool,
    },
    /// Update the tunnel on this server after an update of the program. Needs root,
    /// and no token.
    Repair,
}

pub fn run(command: Command) -> Result<()> {
    // A typing mistake must not leave a code where no node looks for it
    let exists = |dir: &Path| {
        ensure!(dir.is_dir(), "there is no folder {}", dir.display());
        Ok(())
    };
    match command {
        Command::Code { dir } => {
            exists(&dir)?;
            let code = dashboard::make_code(&dir)?;
            println!("Login code of the dashboard:\n\n  {code}\n");
            println!("It is not stored anywhere, only its hash. Keep it like a password.");
            println!("Passkeys and logins of an older code have ended.");
        }
        Command::Connect { name, dir } => Setup::server(&mut Server)?.connect(&name, &dir)?,
        Command::Disconnect { dir, local_only } => {
            Setup::server(&mut Server)?.disconnect(dir.as_deref(), local_only)?;
        }
        Command::Repair => Setup::server(&mut Server)?.repair()?,
        Command::Host { dir, name, .. } => {
            exists(&dir)?;
            dashboard::write_host(&dir, name.as_deref())?;
            match name {
                Some(name) => println!("The dashboard now also answers to {name}."),
                None => println!("The dashboard only answers to localhost now."),
            }
        }
    }
    Ok(())
}
