//! Knihovna kopií zdrojových obrázků v úložišti aplikace: stejný obrázek se uloží jednou
//! pod názvem podle obsahu a sestavy na něj odkazují relativní cestou.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use image::ImageEncoder;
use image::RgbImage;
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;

use crate::slice::{ImageKind, SliceError, decode_image};
use crate::store::{Store, StoreError, fnv1a64, io_error, is_plain_relative, write_synced};

/// Podadresář úložiště s kopiemi obrázků.
const LIBRARY_DIR: &str = "library";
/// Podadresář knihovny s náhledy pro okno.
const PREVIEW_DIR: &str = "nahledy";
/// Nejdelší strana náhledu v pixelech.
pub const PREVIEW_MAX_PX: u32 = 1600;
/// Kvalita JPEG náhledu.
const PREVIEW_QUALITY: u8 = 85;

/// Uloží kopii obrázku do `library/<hash16>.<přípona>` a vrátí cestu relativní k úložišti.
/// Hash je FNV-1a 64 obsahu; už existující soubor se nepřepisuje. Zápis jde přes dočasný
/// soubor a přejmenování, takže se nikdy neobjeví napůl zapsaná kopie.
pub fn import(store: &Store, bytes: &[u8], kind: ImageKind) -> Result<String, StoreError> {
    let relative = format!("{LIBRARY_DIR}/{:016x}.{}", fnv1a64(bytes), kind.extension());
    let path = store.absolute(&relative);
    // Soubor pojmenovaný obsahem se bere za shodný, když sedí délka. Kolizi 64bitového
    // hashe u dvou různých obrázků stejné délky přijímáme jako zanedbatelné riziko.
    match std::fs::metadata(&path) {
        Ok(meta) if meta.len() == bytes.len() as u64 => return Ok(relative),
        // Jiná délka: soubor je poškozený (např. přerušený zápis), přepíšeme ho.
        Ok(_) => {}
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => return Err(io_error(path, &e)),
    }
    let dir = store.absolute(LIBRARY_DIR);
    std::fs::create_dir_all(&dir).map_err(|e| io_error(dir, &e))?;
    // Dočasný název je pro stejný obsah vždy stejný; souběžný import téhož obrázku
    // vylučuje to, že se v aplikaci krájí vždy jen jeden obrázek najednou.
    let tmp = path.with_extension("tmp");
    let result = write_synced(&tmp, bytes)
        .map_err(|e| io_error(tmp.clone(), &e))
        .and_then(|()| std::fs::rename(&tmp, &path).map_err(|e| io_error(path, &e)));
    if result.is_err() {
        // Úklid dočasného souboru, chyba zápisu se vrací dál.
        let _ = std::fs::remove_file(&tmp);
    }
    result.map(|()| relative)
}

/// Relativní cesta náhledu kopie `image`: `library/nahledy/<název bez přípony>.jpg`.
pub fn preview_file(image: &str) -> String {
    let name = image.rsplit('/').next().unwrap_or(image);
    let stem = name.split_once('.').map_or(name, |(stem, _)| stem);
    format!("{LIBRARY_DIR}/{PREVIEW_DIR}/{stem}.jpg")
}

/// Absolutní cesta náhledu kopie `image` (relativní k úložišti); chybí-li, vytvoří ho
/// z kopie (zmenšený na nejvýš `PREVIEW_MAX_PX`, JPEG).
pub fn preview(store: &Store, image: &str) -> Result<PathBuf, SliceError> {
    if !is_plain_relative(image) {
        return Err(foreign_path(image));
    }
    let path = store.absolute(&preview_file(image));
    if path.is_file() {
        return Ok(path);
    }
    let bytes = std::fs::read(store.absolute(image))?;
    let loaded = decode_image(&bytes)?;
    write_preview(store, image, &loaded.pixels, loaded.icc_profile.as_deref())
}

/// Zapíše náhled kopie `image` z dekódovaných `pixels` (atomicky) a vrátí jeho cestu.
pub(crate) fn write_preview(
    store: &Store,
    image: &str,
    pixels: &RgbImage,
    icc_profile: Option<&[u8]>,
) -> Result<PathBuf, SliceError> {
    if !is_plain_relative(image) {
        return Err(foreign_path(image));
    }
    let path = store.absolute(&preview_file(image));
    let (w, h) = pixels.dimensions();
    let longest = w.max(h);
    let resized;
    let small = if longest > PREVIEW_MAX_PX {
        let scale = f64::from(PREVIEW_MAX_PX) / f64::from(longest);
        let size = |v: u32| ((f64::from(v) * scale).round() as u32).max(1);
        resized = image::imageops::resize(pixels, size(w), size(h), FilterType::Triangle);
        &resized
    } else {
        pixels
    };
    let mut jpeg = Vec::new();
    let mut encoder = JpegEncoder::new_with_quality(&mut jpeg, PREVIEW_QUALITY);
    if let Some(icc) = icc_profile {
        // Bez profilu by náhled fotky v P3 vypadal mdleji než nastavené pozadí.
        encoder
            .set_icc_profile(icc.to_vec())
            .map_err(|e| SliceError::Encode(e.to_string()))?;
    }
    small
        .write_with_encoder(encoder)
        .map_err(|e| SliceError::Encode(e.to_string()))?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    write_atomically(&path, &jpeg)?;
    Ok(path)
}

/// Dočasný soubor vedle `path` s jedinečným názvem (proces a pořadí): náhled může souběžně
/// zapisovat krájení i okno.
fn temporary(path: &Path) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    path.with_extension(format!("{}-{n}.tmp", std::process::id()))
}

/// Zápis přes dočasný soubor a přejmenování; dočasný soubor po chybě smaže.
fn write_atomically(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = temporary(path);
    let result = write_synced(&tmp, bytes).and_then(|()| std::fs::rename(&tmp, path));
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

fn foreign_path(image: &str) -> SliceError {
    SliceError::Read(std::io::Error::new(
        ErrorKind::InvalidInput,
        format!("cesta mimo úložiště: {image}"),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{pattern, png_bytes};

    /// Kopie obrázku `w`×`h` v knihovně (relativní cesta).
    fn copy(store: &Store, w: u32, h: u32) -> String {
        import(store, &png_bytes(&pattern(w, h), None), ImageKind::Png).unwrap()
    }

    #[test]
    fn temporary_names_differ() {
        let path = Path::new("/x/library/nahledy/a.jpg");
        let (a, b) = (temporary(path), temporary(path));
        assert_ne!(a, b);
        assert_eq!(a.parent(), path.parent());
        assert!(a.extension().is_some_and(|e| e == "tmp"));
    }

    #[test]
    fn preview_keeps_color_profile() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path().to_path_buf());
        let image = copy(&store, 64, 32);
        let path = write_preview(&store, &image, &pattern(64, 32), Some(b"profil")).unwrap();
        let loaded = decode_image(&std::fs::read(path).unwrap()).unwrap();
        assert_eq!(loaded.icc_profile.as_deref(), Some(&b"profil"[..]));
    }

    #[test]
    fn preview_file_name() {
        assert_eq!(
            preview_file("library/0123456789abcdef.png"),
            "library/nahledy/0123456789abcdef.jpg"
        );
    }

    #[test]
    fn preview_fits_max_size() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path().to_path_buf());
        let image = copy(&store, 4000, 1000);
        let path = preview(&store, &image).unwrap();
        assert_eq!(path, store.absolute(&preview_file(&image)));
        assert_eq!(image::image_dimensions(&path).unwrap(), (1600, 400));
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(&bytes[..2], &[0xFF, 0xD8], "náhled je JPEG");
    }

    #[test]
    fn small_image_preview_keeps_size() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path().to_path_buf());
        let image = copy(&store, 800, 600);
        let path = preview(&store, &image).unwrap();
        assert_eq!(image::image_dimensions(&path).unwrap(), (800, 600));
    }

    #[test]
    fn preview_is_cached() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path().to_path_buf());
        let image = copy(&store, 800, 600);
        let first = preview(&store, &image).unwrap();
        std::fs::remove_file(store.absolute(&image)).unwrap();
        assert_eq!(preview(&store, &image).unwrap(), first);
    }

    #[test]
    fn preview_missing_copy_is_error() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path().to_path_buf());
        let err = preview(&store, "library/0000000000000000.png").unwrap_err();
        assert!(matches!(err, SliceError::Read(_)), "{err}");
    }

    #[test]
    fn preview_rejects_foreign_path() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path().join("store"));
        std::fs::write(
            dir.path().join("venku.png"),
            png_bytes(&pattern(10, 10), None),
        )
        .unwrap();
        assert!(preview(&store, "../venku.png").is_err());
        assert!(!dir.path().join("nahledy").exists());
    }

    fn tmp_files(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
        std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|e| e == "tmp"))
            .collect()
    }

    #[test]
    fn import_writes_hash_named_copy() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path().to_path_buf());
        let bytes = b"obsah obrazku";
        let rel = import(&store, bytes, ImageKind::Png).unwrap();
        let name = rel.strip_prefix("library/").unwrap();
        let stem = name.strip_suffix(".png").unwrap();
        assert_eq!(stem.len(), 16);
        assert!(stem.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')));
        assert_eq!(std::fs::read(store.absolute(&rel)).unwrap(), bytes);
    }

    #[test]
    fn extension_follows_kind() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path().to_path_buf());
        assert!(
            import(&store, b"a", ImageKind::Jpeg)
                .unwrap()
                .ends_with(".jpg")
        );
        assert!(
            import(&store, b"a", ImageKind::WebP)
                .unwrap()
                .ends_with(".webp")
        );
    }

    #[test]
    fn same_image_is_copied_once() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path().to_path_buf());
        let first = import(&store, b"jedna", ImageKind::Png).unwrap();
        let again = import(&store, b"jedna", ImageKind::Png).unwrap();
        assert_eq!(first, again);
        assert_eq!(
            std::fs::read_dir(dir.path().join("library"))
                .unwrap()
                .count(),
            1
        );
        let other = import(&store, b"dva", ImageKind::Png).unwrap();
        assert_ne!(first, other);
        assert_eq!(
            std::fs::read_dir(dir.path().join("library"))
                .unwrap()
                .count(),
            2
        );
    }

    #[test]
    fn import_leaves_no_tmp_file() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path().to_path_buf());
        import(&store, b"jedna", ImageKind::Png).unwrap();
        import(&store, b"jedna", ImageKind::Png).unwrap();
        assert!(tmp_files(&dir.path().join("library")).is_empty());
    }

    #[test]
    fn wrong_length_copy_is_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path().to_path_buf());
        let rel = import(&store, b"cely obsah", ImageKind::Png).unwrap();
        std::fs::write(store.absolute(&rel), b"cely").unwrap();
        assert_eq!(import(&store, b"cely obsah", ImageKind::Png).unwrap(), rel);
        assert_eq!(std::fs::read(store.absolute(&rel)).unwrap(), b"cely obsah");
        assert!(tmp_files(&dir.path().join("library")).is_empty());
    }

    #[test]
    fn failed_import_removes_tmp_file() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path().to_path_buf());
        let rel = import(&store, b"obsah", ImageKind::Png).unwrap();
        // Poškozená kopie (jiná délka) se přepisuje, ale cíl přejmenování je adresář.
        let target = store.absolute(&rel);
        std::fs::remove_file(&target).unwrap();
        std::fs::create_dir(&target).unwrap();
        std::fs::write(target.join("x"), b"x").unwrap();
        assert!(matches!(
            import(&store, b"obsah", ImageKind::Png),
            Err(StoreError::Io { .. })
        ));
        assert!(tmp_files(&dir.path().join("library")).is_empty());
    }
}
