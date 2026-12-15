//! Vývojové úlohy: `cargo xtask check`, `cargo xtask dev`, `cargo xtask dist`,
//! `cargo xtask testovaci-obrazec`.

use std::path::{Path, PathBuf};
use std::process::Command;

mod dist;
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
    /// Spustí aplikaci: Trunk sestaví UI, pak cargo run.
    Dev,
    /// Zip s ad-hoc podepsanou aplikací pro GitHub Release (jen macOS, Apple Silicon).
    Dist,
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
        Cmd::Dev => dev(),
        Cmd::Dist => dist(),
        Cmd::TestovaciObrazec { vystup, px_na_mm } => obrazec::run(&vystup, px_na_mm),
    }
}

/// Jeden krok úlohy: program, argumenty a adresář, kde se spustí: relativní ke kořeni
/// (`""` = kořen) nebo absolutní.
#[derive(Debug, PartialEq)]
struct Step {
    program: String,
    args: Vec<String>,
    dir: PathBuf,
}

impl Step {
    fn new(program: &str, args: &[&str], dir: &str) -> Self {
        Step {
            program: program.to_string(),
            args: args.iter().map(|a| a.to_string()).collect(),
            dir: PathBuf::from(dir),
        }
    }
}

/// Kroky kontrol v pořadí, v jakém běží; stejné jako job `checks` v CI
/// (včetně `--locked`: neaktuální Cargo.lock je chyba, ne tichá změna).
fn check_steps(macos: bool) -> Vec<Step> {
    let cargo = |args: &[&str]| Step::new("cargo", args, "");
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
    let trunk = Step::new("trunk", &["build", "--locked"], "crates/ui");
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
    run_steps(check_steps(cfg!(target_os = "macos")), "kontrola selhala")?;
    println!("všechny kontroly prošly");
    Ok(())
}

/// Kroky spuštění aplikace: UI (`crates/ui/dist`), které aplikace vkládá, pak aplikace.
fn dev_steps() -> Vec<Step> {
    vec![
        Step::new("trunk", &["build", "--locked"], "crates/ui"),
        Step::new("cargo", &["run", "-p", "awp-trimmer"], ""),
    ]
}

fn dev() -> Result<()> {
    if !cfg!(target_os = "macos") {
        bail!("cargo xtask dev je jen pro macOS");
    }
    run_steps(dev_steps(), "krok selhal")
}

fn dist() -> Result<()> {
    if !cfg!(target_os = "macos") {
        bail!("cargo xtask dist je jen pro macOS");
    }
    dist::run()
}

/// Spustí kroky po řadě; první neúspěšný ukončí úlohu chybou `{failure}: {příkaz}`.
fn run_steps(steps: Vec<Step>, failure: &str) -> Result<()> {
    for step in steps {
        let cmd = format!("{} {}", step.program, step.args.join(" "));
        println!("▶ {cmd}");
        let status = Command::new(&step.program)
            .args(&step.args)
            .current_dir(root().join(step.dir))
            .status()
            .with_context(|| format!("spuštění {cmd}"))?;
        if !status.success() {
            bail!("{failure}: {cmd}");
        }
    }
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

    fn cargo(args: &[&str]) -> Step {
        Step::new("cargo", args, "")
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
        let trunk = Step::new("trunk", &["build", "--locked"], "crates/ui");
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

    #[test]
    fn dev_steps_build_ui_then_run() {
        let trunk = Step::new("trunk", &["build", "--locked"], "crates/ui");
        assert_eq!(
            dev_steps(),
            vec![trunk, cargo(&["run", "-p", "awp-trimmer"])]
        );
    }
}
