use std::path::PathBuf;

/// Chyby macOS vrstvy.
#[derive(Debug, thiserror::Error)]
pub enum MacError {
    #[error("displej {0} není připojený")]
    DisplayNotFound(u32),
    #[error("soubor obrázku nejde přečíst: {0}")]
    FileNotReadable(PathBuf),
    #[error("cesta k obrázku musí být absolutní: {0}")]
    RelativePath(PathBuf),
    #[error("chyba macOS: {0}")]
    Api(String),
}
