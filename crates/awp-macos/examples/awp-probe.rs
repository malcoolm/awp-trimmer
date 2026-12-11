//! Ověřovací nástroj macOS vrstvy: `cargo run -p awp-macos --example awp-probe -- <příkaz>`.

#[cfg(target_os = "macos")]
mod probe {
    use clap::{Parser, Subcommand};

    #[derive(Parser)]
    struct Cli {
        #[command(subcommand)]
        cmd: Cmd,
    }

    #[derive(Subcommand)]
    enum Cmd {
        /// Vypíše připojené displeje jako JSON.
        List,
        /// Nastaví obrázek jako pozadí jednoho displeje.
        Set {
            /// `system_id` z výpisu `list`.
            system_id: u32,
            /// Cesta k obrázku.
            image: std::path::PathBuf,
        },
        /// Vypíše aktuální pozadí každého displeje.
        Current,
    }

    pub fn run() -> Result<(), Box<dyn std::error::Error>> {
        let mtm =
            awp_macos::MainThreadMarker::new().ok_or("awp-probe musí běžet v hlavním vlákně")?;
        match Cli::parse().cmd {
            Cmd::List => println!(
                "{}",
                serde_json::to_string_pretty(&awp_macos::displays(mtm)?)?
            ),
            Cmd::Set { system_id, image } => {
                let image = std::path::absolute(&image)?;
                awp_macos::set_wallpaper(mtm, system_id, &image)?;
                println!("displej {system_id}: {}", image.display());
            }
            Cmd::Current => {
                for d in awp_macos::displays(mtm)? {
                    let path = match awp_macos::current_wallpaper(mtm, d.system_id) {
                        Ok(Some(path)) => path.display().to_string(),
                        Ok(None) => "(žádné)".into(),
                        Err(err) => format!("({err})"),
                    };
                    println!("{} {}: {path}", d.system_id, d.name);
                }
            }
        }
        Ok(())
    }
}

#[cfg(target_os = "macos")]
fn main() {
    if let Err(err) = probe::run() {
        eprintln!("chyba: {err}");
        std::process::exit(1);
    }
}

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("awp-probe běží jen na macOS");
    std::process::exit(1);
}
