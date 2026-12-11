//! Výpis displejů na skutečném Macu (běží v hlavním vlákně, `harness = false`).

#[cfg(target_os = "macos")]
fn lists_displays_in_displayed_orientation(mtm: awp_macos::MainThreadMarker) {
    let list = awp_macos::displays(mtm).expect("výpis displejů");
    assert!(!list.is_empty());
    for d in &list {
        assert!(d.pixel_size.width > 0 && d.pixel_size.height > 0);
        let px_portrait = d.pixel_size.height > d.pixel_size.width;
        let frame_portrait = d.frame.height > d.frame.width;
        assert_eq!(
            px_portrait, frame_portrait,
            "{}: pixely a frame mají různou orientaci",
            d.name
        );
        assert!(!d.name.is_empty());
    }
    let ids: std::collections::HashSet<_> = list.iter().map(|d| d.system_id).collect();
    assert_eq!(ids.len(), list.len(), "system_id se nesmí opakovat");
}

#[cfg(target_os = "macos")]
fn main() {
    let mtm = awp_macos::MainThreadMarker::new().expect("hlavní vlákno");
    lists_displays_in_displayed_orientation(mtm);
    println!("ok");
}

#[cfg(not(target_os = "macos"))]
fn main() {}
