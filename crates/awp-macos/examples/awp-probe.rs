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
        /// Nakrájí obrázek pro aktuální sestavu (výchozí výřez) a nastaví řezy na displeje.
        Slice {
            /// Cesta k obrázku (JPEG, PNG, WebP).
            image: std::path::PathBuf,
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
            Cmd::Slice { image, mezera } => slice(mtm, &image, mezera)?,
            Cmd::Watch => {
                println!("hlídám události (čas UTC), ukončení Ctrl+C");
                let _watcher = awp_macos::watch(mtm, |event| println!("{} {event:?}", utc_time()));
                awp_macos::run_main_loop(mtm);
            }
        }
        Ok(())
    }

    /// Nakrájí obrázek pro aktuální sestavu a nastaví řezy; zrcadlená skupina dostane jeden
    /// řez na všechny své displeje. Vypíše řezy a upozornění na nízké rozlišení jako JSON.
    fn slice(
        mtm: awp_macos::MainThreadMarker,
        image: &std::path::Path,
        mezera: f64,
    ) -> Result<(), Box<dyn std::error::Error>> {
        use awp_core::crop::{continuous_area, default_crop, low_resolution};
        use awp_core::display::PixelSize;
        use awp_core::slice::{load_image, save_png, slice};

        let displays = awp_macos::displays(mtm)?;
        let setup = awp_core::setup::Setup::from_displays(&displays);
        let layout =
            awp_core::layout::derive_layout(&setup, mezera, &std::collections::BTreeMap::new());
        let members: std::collections::BTreeSet<_> =
            setup.displays.iter().map(|d| d.member.clone()).collect();
        let area = continuous_area(&layout, &members).ok_or("žádný displej")?;
        let loaded = load_image(image)?;
        let size = PixelSize {
            width: loaded.pixels.width(),
            height: loaded.pixels.height(),
        };
        let crop = default_crop(size, area.width / area.height);
        let name_of = |m: &awp_core::setup::SetupMember| {
            setup
                .displays
                .iter()
                .find(|d| &d.member == m)
                .map(|d| d.display.name.clone())
                .unwrap_or_default()
        };
        let warnings: Vec<_> = low_resolution(&setup, &layout, &members, area, crop, size)
            .iter()
            .map(|w| serde_json::json!({ "name": name_of(&w.member), "magnification": w.magnification }))
            .collect();

        let dir = slice_dir()?;
        let run = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_millis();
        let mut out = Vec::new();
        for s in slice(&loaded.pixels, &setup, &layout, &members, area, crop) {
            let targets: Vec<u32> = displays
                .iter()
                .filter(|d| s.member.identities.iter().any(|m| m.identity == d.identity))
                .map(|d| d.system_id)
                .collect();
            let first = targets.first().ok_or("displej řezu nenalezen")?;
            let path = dir.join(format!("{run}-{first}.png"));
            save_png(&s.image, loaded.icc_profile.as_deref(), &path)?;
            for id in &targets {
                awp_macos::set_wallpaper(mtm, *id, &path)?;
            }
            out.push(serde_json::json!({
                "system_ids": targets,
                "name": name_of(&s.member),
                "path": path,
            }));
        }
        remove_old_runs(&dir)?;
        let result = serde_json::json!({ "slices": out, "low_resolution": warnings });
        println!("{}", serde_json::to_string_pretty(&result)?);
        Ok(())
    }

    /// Adresář řezů probe: `~/Library/Caches/awp-trimmer/probe/`.
    fn slice_dir() -> Result<std::path::PathBuf, Box<dyn std::error::Error>> {
        let home = std::env::var_os("HOME").ok_or("chybí proměnná HOME")?;
        let dir = std::path::PathBuf::from(home).join("Library/Caches/awp-trimmer/probe");
        std::fs::create_dir_all(&dir)?;
        Ok(dir)
    }

    /// Smaže řezy starších běhů; ponechá dva nejnovější (aktuální a jednu předchozí
    /// generaci, na kterou můžou odkazovat plochy, kam se ještě nepřepnulo; spec 7.5).
    fn remove_old_runs(dir: &std::path::Path) -> std::io::Result<()> {
        let run_of = |p: &std::path::Path| -> Option<u128> {
            if p.extension()? != "png" {
                return None;
            }
            p.file_stem()?.to_str()?.split('-').next()?.parse().ok()
        };
        let files: Vec<_> = std::fs::read_dir(dir)?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter_map(|p| run_of(&p).map(|run| (run, p)))
            .collect();
        let mut runs: Vec<u128> = files.iter().map(|(run, _)| *run).collect();
        runs.sort_unstable();
        runs.dedup();
        let keep: Vec<u128> = runs.iter().rev().take(2).copied().collect();
        for (run, path) in files {
            if !keep.contains(&run) {
                std::fs::remove_file(path)?;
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
