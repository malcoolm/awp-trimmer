//! Knihovna kopií zdrojových obrázků v úložišti aplikace: stejný obrázek se uloží jednou
//! pod názvem podle obsahu a sestavy na něj odkazují relativní cestou.

use std::io::ErrorKind;

use crate::slice::ImageKind;
use crate::store::{Store, StoreError, fnv1a64, io_error, write_synced};

/// Podadresář úložiště s kopiemi obrázků.
const LIBRARY_DIR: &str = "library";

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

#[cfg(test)]
mod tests {
    use super::*;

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
