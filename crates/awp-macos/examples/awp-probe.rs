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
                    gap(mezera)?,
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

    /// Nakrájí obrázek pro aktuální sestavu a nastaví řezy. Zrcadlená skupina dostane jeden
    /// řez: nastaví se kořeni skupiny (zrcadlící displej nemá vlastní obrazovku a zobrazí
    /// totéž). Vypíše řezy a upozornění na nízké rozlišení jako JSON.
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
        let layout = awp_core::layout::derive_layout(
            &setup,
            gap(mezera)?,
            &std::collections::BTreeMap::new(),
        );
        let members: std::collections::BTreeSet<_> =
            setup.displays.iter().map(|d| d.member.clone()).collect();
        let area = continuous_area(&layout, &members).ok_or("žádný displej")?;
        let loaded = load_image(image)?;
        let size = PixelSize {
            width: loaded.pixels.width(),
            height: loaded.pixels.height(),
        };
        let crop = default_crop(size, area.width / area.height);
        let root_of = |m: &awp_core::setup::SetupMember| {
            setup
                .displays
                .iter()
                .find(|d| &d.member == m)
                .map(|d| &d.display)
        };
        let warnings: Vec<_> = low_resolution(&setup, &layout, &members, area, crop, size)
            .iter()
            .map(|w| {
                let name = root_of(&w.member)
                    .map(|d| d.name.clone())
                    .unwrap_or_default();
                serde_json::json!({ "name": name, "magnification": w.magnification })
            })
            .collect();

        // Nejdřív stav (nečitelný state.json = konec bez zápisu), pak všechny řezy na disk;
        // když se některý nepovede, smažou se a pozadí zůstane.
        let store = awp_core::store::Store::new(awp_macos::app_support_dir()?);
        let mut state = store.load()?;
        let id = setup.id();
        let run = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_millis();
        // Všechna hledání, která mohou selhat, před prvním zápisem.
        let mut targets = Vec::new();
        for s in slice(&loaded.pixels, &setup, &layout, &members, area, crop) {
            let index = setup
                .displays
                .iter()
                .position(|d| d.member == s.member)
                .ok_or("displej řezu nenalezen")?;
            targets.push((s, index));
        }
        store.ensure_setup_dir(&id)?;
        let mut written = Vec::new();
        let mut stored = Vec::new();
        for (s, index) in targets {
            let root = &setup.displays[index].display;
            let file = awp_core::store::Store::slice_file(&id, run, index);
            let path = store.absolute(&file);
            if let Err(e) = save_png(&s.image, loaded.icc_profile.as_deref(), &path) {
                for (_, p) in &written {
                    let _ = std::fs::remove_file(p);
                }
                return Err(e.into());
            }
            stored.push(awp_core::store::StoredSlice {
                member: s.member.clone(),
                file,
                pixel_size: PixelSize {
                    width: s.image.width(),
                    height: s.image.height(),
                },
            });
            written.push((root, path));
        }
        state.record(awp_core::store::StoredSetup {
            id: id.clone(),
            slices: stored,
            image: None,
        });
        if let Err(e) = store.save(&state) {
            for (_, p) in &written {
                let _ = std::fs::remove_file(p);
            }
            return Err(e.into());
        }
        // Stav je už uložený s novou generací. Když nastavení některého displeje selže, ostatní
        // můžou zůstat se starým obrázkem a soubory zůstanou (nic nevisí do prázdna); nové
        // spuštění nebo aplikace (#10) je nastaví znovu.
        let mut out = Vec::new();
        for (root, path) in written {
            awp_macos::set_wallpaper(mtm, root.system_id, &path)?;
            let mirrors: Vec<u32> = displays
                .iter()
                .filter(|d| d.mirror_of == Some(root.system_id))
                .map(|d| d.system_id)
                .collect();
            out.push(serde_json::json!({
                "system_id": root.system_id,
                "mirrored_by": mirrors,
                "name": root.name,
                "path": path,
            }));
        }
        store.prune(&id, run);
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
