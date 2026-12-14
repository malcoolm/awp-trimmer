//! Vývojové úlohy: `cargo xtask check`, `cargo xtask testovaci-obrazec`.

use std::path::{Path, PathBuf};
use std::process::Command;

mod obrazec;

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
    /// Kontrolní obrazec pro rozložení ze stdin (`awp-probe layout | cargo xtask
    /// testovaci-obrazec obrazec.png`).
    TestovaciObrazec {
        /// Výstupní soubor PNG.
        vystup: PathBuf,
        /// Hustota v pixelech na mm (výchozí víc než Retina, nikde se nezvětšuje).
        #[arg(long, default_value_t = 10.5)]
        px_na_mm: f64,
    },
}

fn main() -> Result<()> {
    match Cli::parse().cmd {
        Cmd::Check => check(),
        Cmd::TestovaciObrazec { vystup, px_na_mm } => obrazec::run(&vystup, px_na_mm),
    }
}

/// Jeden krok kontrol: program, argumenty a podadresář kořene, kde se spustí (`""` = kořen).
#[derive(Debug, PartialEq)]
struct Step {
    program: &'static str,
    args: Vec<&'static str>,
    dir: &'static str,
}

/// Kroky kontrol v pořadí, v jakém běží; stejné jako job `checks` v CI
/// (včetně `--locked`: neaktuální Cargo.lock je chyba, ne tichá změna).
fn check_steps(macos: bool) -> Vec<Step> {
    let cargo = |args: &[&'static str]| Step {
        program: "cargo",
        args: args.to_vec(),
        dir: "",
    };
    let clippy = cargo(&[
        "clippy",
        "--workspace",
        "--all-targets",
        "--locked",
        "--",
        "-D",
        "warnings",
    ]);
    let deny = cargo(&["deny", "check"]);
    let test = cargo(&["test", "--workspace", "--locked"]);
    if !macos {
        return vec![clippy, deny, test];
    }
    // Aplikace (Tauri) vkládá `crates/ui/dist`, takže ho na Macu sestavíme před clippy;
    // zároveň se tím ověří, že UI jde přeložit pro WASM.
    let trunk = Step {
        program: "trunk",
        args: vec!["build"],
        dir: "crates/ui",
    };
    let clippy_wasm = cargo(&[
        "clippy",
        "-p",
        "awp-ui",
        "--target",
        "wasm32-unknown-unknown",
        "--locked",
        "--",
        "-D",
        "warnings",
    ]);
    vec![trunk, clippy, clippy_wasm, deny, test]
}

fn check() -> Result<()> {
    for step in check_steps(cfg!(target_os = "macos")) {
        let cmd = format!("{} {}", step.program, step.args.join(" "));
        println!("▶ {cmd}");
        let status = Command::new(step.program)
            .args(&step.args)
            .current_dir(root().join(step.dir))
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

    fn cargo(args: &[&'static str]) -> Step {
        Step {
            program: "cargo",
            args: args.to_vec(),
            dir: "",
        }
    }

    fn spolecne_kroky() -> (Step, Step, Step) {
        (
            cargo(&[
                "clippy",
                "--workspace",
                "--all-targets",
                "--locked",
                "--",
                "-D",
                "warnings",
            ]),
            cargo(&["deny", "check"]),
            cargo(&["test", "--workspace", "--locked"]),
        )
    }

    #[test]
    fn check_steps_other_os() {
        let (clippy, deny, test) = spolecne_kroky();
        assert_eq!(check_steps(false), vec![clippy, deny, test]);
    }

    #[test]
    fn check_steps_macos() {
        let (clippy, deny, test) = spolecne_kroky();
        let trunk = Step {
            program: "trunk",
            args: vec!["build"],
            dir: "crates/ui",
        };
        let clippy_wasm = cargo(&[
            "clippy",
            "-p",
            "awp-ui",
            "--target",
            "wasm32-unknown-unknown",
            "--locked",
            "--",
            "-D",
            "warnings",
        ]);
        assert_eq!(
            check_steps(true),
            vec![trunk, clippy, clippy_wasm, deny, test]
        );
    }
}
