//! The only module in the workspace that reads the environment and the
//! command line.
#![expect(
    clippy::disallowed_methods,
    reason = "configuration is read here and nowhere else"
)]

use std::env;
use std::path::PathBuf;

use anyhow::{Context, bail};

const DEFAULT_PORT: u16 = 8080;
const DEFAULT_SEEDS_DIR: &str = "/app/seeds";

/// What the binary was asked to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    /// Migrate, seed, then serve HTTP until SIGTERM/SIGINT (default).
    Serve,
    /// Migrate, seed, then exit.
    Seed,
}

#[derive(Debug)]
pub struct Config {
    pub command: Command,
    pub database_url: String,
    pub port: u16,
    pub seeds_dir: PathBuf,
}

impl Config {
    pub fn from_env_and_args() -> anyhow::Result<Self> {
        let command = parse_command(env::args().skip(1))?;
        let database_url = env::var("DATABASE_URL").context("DATABASE_URL is required")?;
        let port = match env::var("PORT") {
            Ok(raw) => raw
                .parse()
                .with_context(|| format!("PORT must be a port number, got \"{raw}\""))?,
            Err(_) => DEFAULT_PORT,
        };
        let seeds_dir = env::var("SEEDS_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from(DEFAULT_SEEDS_DIR));

        Ok(Self {
            command,
            database_url,
            port,
            seeds_dir,
        })
    }
}

fn parse_command(mut args: impl Iterator<Item = String>) -> anyhow::Result<Command> {
    let command = match args.next().as_deref() {
        None | Some("serve") => Command::Serve,
        Some("seed") => Command::Seed,
        Some(other) => bail!("unknown command \"{other}\"; expected \"serve\" or \"seed\""),
    };
    if let Some(extra) = args.next() {
        bail!("unexpected argument \"{extra}\"");
    }
    Ok(command)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> anyhow::Result<Command> {
        parse_command(args.iter().map(|a| (*a).to_owned()))
    }

    #[test]
    fn no_argument_means_serve() {
        assert_eq!(parse(&[]).unwrap(), Command::Serve);
    }

    #[test]
    fn explicit_subcommands_are_recognised() {
        assert_eq!(parse(&["serve"]).unwrap(), Command::Serve);
        assert_eq!(parse(&["seed"]).unwrap(), Command::Seed);
    }

    #[test]
    fn unknown_subcommand_is_rejected() {
        let err = parse(&["migrate"]).unwrap_err();
        assert!(err.to_string().contains("migrate"));
    }

    #[test]
    fn extra_arguments_are_rejected() {
        assert!(parse(&["seed", "now"]).is_err());
    }
}
