//! Nastavení a čtení pozadí (běží v hlavním vlákně, `harness = false`). Testy pozadí nemění:
//! skutečné nastavení se ověřuje ručně přes `awp-probe set`.

#[cfg(target_os = "macos")]
mod cases {
    use std::path::Path;

    use awp_macos::{MacError, MainThreadMarker, current_wallpaper, displays, set_wallpaper};

    pub fn set_wallpaper_missing_file_is_error(mtm: MainThreadMarker) {
        let id = displays(mtm).expect("výpis displejů")[0].system_id;
        let before = current_wallpaper(mtm, id).expect("pozadí před");
        let err = set_wallpaper(mtm, id, Path::new("/neexistuje/obrazek.png"))
            .expect_err("neexistující soubor");
        assert!(matches!(err, MacError::FileNotReadable(_)), "{err:?}");
        let after = current_wallpaper(mtm, id).expect("pozadí po");
        assert_eq!(before, after, "pozadí se nesmí změnit");
    }

    // Neznámý displej: kdyby kontrola souboru selhala, skončí to DisplayNotFound a pozadí se
    // nezmění ani při chybě v kódu.
    pub fn set_wallpaper_directory_is_error(mtm: MainThreadMarker) {
        let err = set_wallpaper(mtm, 0xFFFF_FFF0, &std::env::temp_dir()).expect_err("složka");
        assert!(matches!(err, MacError::FileNotReadable(_)), "{err:?}");
    }

    pub fn set_wallpaper_relative_path_is_error(mtm: MainThreadMarker) {
        // Cesta existuje relativně ke kořeni crate, kde cargo testy spouští.
        let relative = Path::new("tests/fixtures/1x1.png");
        assert!(relative.is_file());
        let err = set_wallpaper(mtm, 0xFFFF_FFF0, relative).expect_err("relativní cesta");
        assert!(matches!(err, MacError::RelativePath(_)), "{err:?}");
    }

    pub fn set_wallpaper_unknown_display_is_error(mtm: MainThreadMarker) {
        let img = std::env::temp_dir().join("awp-test.png");
        std::fs::write(&img, include_bytes!("fixtures/1x1.png"))
            .expect("zápis testovacího obrázku");
        let err = set_wallpaper(mtm, 0xFFFF_FFF0, &img).expect_err("neznámý displej");
        assert!(
            matches!(err, MacError::DisplayNotFound(0xFFFF_FFF0)),
            "{err:?}"
        );
    }

    pub fn current_wallpaper_reads_every_display(mtm: MainThreadMarker) {
        // Zrcadlený displej nemá vlastní obrazovku ani pozadí (viz `set_wallpaper`).
        for d in displays(mtm)
            .expect("výpis displejů")
            .into_iter()
            .filter(|d| d.mirror_of.is_none())
        {
            current_wallpaper(mtm, d.system_id).expect("čtení pozadí");
        }
    }
}

#[cfg(target_os = "macos")]
fn main() {
    let mtm = awp_macos::MainThreadMarker::new().expect("hlavní vlákno");
    cases::set_wallpaper_missing_file_is_error(mtm);
    cases::set_wallpaper_directory_is_error(mtm);
    cases::set_wallpaper_relative_path_is_error(mtm);
    cases::set_wallpaper_unknown_display_is_error(mtm);
    cases::current_wallpaper_reads_every_display(mtm);
    println!("ok");
}

#[cfg(not(target_os = "macos"))]
fn main() {}
