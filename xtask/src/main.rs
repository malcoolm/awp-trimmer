//! Vývojové úlohy: `cargo xtask check`.

use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};

#[derive(Parser)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Kontroly před commitem a v CI: clippy, cargo deny, testy.
    Check,
}

fn main() -> Result<()> {
    match Cli::parse().cmd {
        Cmd::Check => check(),
    }
}

/// Argumenty `cargo` pro kontroly v pořadí, v jakém běží; stejné jako job `checks` v CI
/// (včetně `--locked`: neaktuální Cargo.lock je chyba, ne tichá změna).
fn check_steps() -> Vec<Vec<&'static str>> {
    vec![
        vec![
            "clippy",
            "--workspace",
            "--all-targets",
            "--locked",
            "--",
            "-D",
            "warnings",
        ],
        vec!["deny", "check"],
        vec!["test", "--workspace", "--locked"],
    ]
}

fn check() -> Result<()> {
    for args in check_steps() {
        let cmd = format!("cargo {}", args.join(" "));
        println!("▶ {cmd}");
        let status = Command::new("cargo")
            .args(&args)
            .current_dir(root())
            .status()
            .with_context(|| format!("spuštění {cmd}"))?;
        if !status.success() {
            bail!("kontrola selhala: {cmd}");
        }
    }
    println!("všechny kontroly prošly");
    Ok(())
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask leží v kořeni workspace")
        .to_path_buf()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn check_runs_clippy_deny_and_tests() {
        assert_eq!(
            check_steps(),
            vec![
                vec![
                    "clippy",
                    "--workspace",
                    "--all-targets",
                    "--locked",
                    "--",
                    "-D",
                    "warnings"
                ],
                vec!["deny", "check"],
                vec!["test", "--workspace", "--locked"],
            ]
        );
    }
}
