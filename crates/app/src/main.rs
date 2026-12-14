//! AWP Trimmer: aplikace v liště macOS. Na jiných OS jen vypíše, že je jen pro macOS.

#[cfg(target_os = "macos")]
mod mac;

#[cfg(target_os = "macos")]
fn main() {
    mac::run();
}

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("AWP Trimmer je jen pro macOS");
    std::process::exit(1);
}
