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
            /// Mezera mezi sousedními displeji v mm (rámečky), výchozí 15.
            #[arg(long, default_value_t = awp_core::cut::DEFAULT_GAP_MM)]
            mezera: f64,
        },
        /// Nakrájí obrázek pro aktuální sestavu (výchozí výřez) a nastaví řezy na displeje.
        Slice {
            /// Cesta k obrázku (JPEG, PNG, WebP).
            image: std::path::PathBuf,
            /// Mezera mezi sousedy v mm pro nově odvozené rozmístění (uložené rozmístění
            /// sestavy má přednost), výchozí 15.
            #[arg(long, default_value_t = awp_core::cut::DEFAULT_GAP_MM)]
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
                    gap(mezera)?,
                    &std::collections::BTreeMap::new(),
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

    /// Mezera v mm z příkazové řádky: 0 nebo kladné číslo do 1000 (jádro by jinou hodnotu
    /// potichu bralo jako 0).
    fn gap(mezera: f64) -> Result<f64, Box<dyn std::error::Error>> {
        if mezera == 0.0 || (mezera > 0.0 && mezera <= 1000.0) {
            Ok(mezera)
        } else {
            Err(format!("mezera {mezera} mm není v rozsahu 0–1000").into())
        }
    }

    /// Nakrájí obrázek pro aktuální sestavu sdíleným krájením z `awp-core` a nastaví řezy.
    /// Zrcadlená skupina dostane jeden řez: nastaví se kořeni skupiny (zrcadlící displej
    /// nemá vlastní obrazovku a zobrazí totéž). Vypíše řezy a upozornění na nízké rozlišení
    /// jako JSON.
    fn slice(
        mtm: awp_macos::MainThreadMarker,
        image: &std::path::Path,
        mezera: f64,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let displays = awp_macos::displays(mtm)?;
        let setup = awp_core::setup::Setup::from_displays(&displays);
        let store = awp_core::store::Store::new(awp_macos::app_support_dir()?);
        let result = awp_core::cut::cut_for_setup(&store, &setup, image, gap(mezera)?)?;
        // Řezy i `state.json` jsou už zapsané; chyby níže to musí říct.
        let applied = |e: String| format!("Obrázek je nakrájený, ale pozadí nejde nastavit: {e}");
        let state = store.load().map_err(|e| applied(e.to_string()))?;
        let stored = state
            .find(&result.setup_id)
            .ok_or_else(|| applied("záznam sestavy po krájení chybí".into()))?;
        let assignments = store
            .assignments(&setup, stored)
            .map_err(|e| applied(e.to_string()))?;
        // Stav je už uložený s novou generací. Když nastavení některého displeje selže, ostatní
        // můžou zůstat se starým obrázkem a soubory zůstanou (nic nevisí do prázdna); nové
        // spuštění nebo aplikace je nastaví znovu.
        let mut out = Vec::new();
        // `assignments` vrací položky ve stejném pořadí jako `setup.displays`.
        for (a, d) in assignments.iter().zip(&setup.displays) {
            awp_macos::set_wallpaper(mtm, a.system_id, &a.path)
                .map_err(|e| applied(e.to_string()))?;
            let name = &d.display.name;
            let mirrors: Vec<u32> = displays
                .iter()
                .filter(|other| other.mirror_of == Some(a.system_id))
                .map(|other| other.system_id)
                .collect();
            out.push(serde_json::json!({
                "system_id": a.system_id,
                "mirrored_by": mirrors,
                "name": name,
                "path": a.path,
            }));
        }
        store.prune(&result.setup_id, result.run);
        let warnings: Vec<_> = result
            .low_resolution
            .iter()
            .map(|w| serde_json::json!({ "name": w.name, "magnification": w.magnification }))
            .collect();
        let result = serde_json::json!({ "slices": out, "low_resolution": warnings });
        println!("{}", serde_json::to_string_pretty(&result)?);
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
