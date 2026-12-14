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
        /// Vypisuje systémové události (změna displejů, přepnutí plochy, probuzení).
        Watch,
        /// Vypíše sestavu aktuálních displejů (zrcadlené sloučené) a její identitu jako JSON.
        Setup,
        /// Vypíše fyzické rozložení aktuální sestavy v mm a sousedství jako JSON.
        Layout {
            /// Mezera mezi sousedními displeji v mm (rámečky).
            #[arg(long, default_value_t = 0.0)]
            mezera: f64,
        },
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
            Cmd::Setup => {
                let setup = awp_core::setup::Setup::from_displays(&awp_macos::displays(mtm)?);
                let displays: Vec<_> = setup
                    .displays
                    .iter()
                    .map(|d| {
                        serde_json::json!({
                            "system_id": d.display.system_id,
                            "name": d.display.name,
                            "member": d.member,
                        })
                    })
                    .collect();
                let out = serde_json::json!({ "id": setup.id(), "displays": displays });
                println!("{}", serde_json::to_string_pretty(&out)?);
            }
            Cmd::Layout { mezera } => {
                let setup = awp_core::setup::Setup::from_displays(&awp_macos::displays(mtm)?);
                let layout = awp_core::layout::derive_layout(
                    &setup,
                    mezera,
                    &std::collections::BTreeMap::new(),
                );
                let rects: Vec<_> = setup
                    .displays
                    .iter()
                    .zip(&layout.displays)
                    .map(|(d, l)| {
                        serde_json::json!({
                            "system_id": d.display.system_id,
                            "name": d.display.name,
                            "rect": l.rect,
                        })
                    })
                    .collect();
                let out = serde_json::json!({
                    "layout": rects,
                    "adjacency": awp_core::adjacency::adjacencies(&setup),
                });
                println!("{}", serde_json::to_string_pretty(&out)?);
            }
            Cmd::Watch => {
                println!("hlídám události (čas UTC), ukončení Ctrl+C");
                let _watcher = awp_macos::watch(mtm, |event| println!("{} {event:?}", utc_time()));
                awp_macos::run_main_loop(mtm);
            }
        }
        Ok(())
    }

    /// Čas `HH:MM:SS.mmm` v UTC (stačí k měření odstupů mezi událostmi).
    fn utc_time() -> String {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default();
        let secs = now.as_secs() % 86_400;
        format!(
            "{:02}:{:02}:{:02}.{:03}",
            secs / 3600,
            secs / 60 % 60,
            secs % 60,
            now.subsec_millis()
        )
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
