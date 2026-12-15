//! `cargo xtask dist`: ad-hoc podepsaná `AWP Trimmer.app` (Apple Silicon) v zipu pro GitHub Release.

use std::path::Path;
use std::{env, fs};

use anyhow::{Context, Result};

use crate::{Step, root, run_steps};

pub(crate) const TARGET: &str = "aarch64-apple-darwin";
pub(crate) const APP_NAME: &str = "AWP Trimmer";
pub(crate) const BINARY: &str = "awp-trimmer";
pub(crate) const BUNDLE_ID: &str = "cz.malcoolm.awp-trimmer";

/// Fáze sestavení v pořadí, v jakém `run` běží.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Phase {
    Build,
    Assemble,
    Icon,
    Sign,
    Zip,
}

pub(crate) const PHASES: [Phase; 5] = [
    Phase::Build,
    Phase::Assemble,
    Phase::Icon,
    Phase::Sign,
    Phase::Zip,
];

fn s(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

pub(crate) fn build_steps() -> Vec<Step> {
    vec![
        Step::new("trunk", &["build", "--release", "--locked"], "crates/ui"),
        Step::new(
            "cargo",
            &[
                "build",
                "--release",
                "--locked",
                "--target",
                TARGET,
                "-p",
                "awp-trimmer",
                "--features",
                "custom-protocol",
            ],
            "",
        ),
    ]
}

/// Ikona aplikace: iconset ze zdrojového PNG přes `sips`, pak `iconutil` do `.icns`.
pub(crate) fn icon_steps(png: &Path, iconset: &Path, icns: &Path) -> Vec<Step> {
    let mut steps = Vec::new();
    let mut sips = |size: u32, name: String| {
        let n = size.to_string();
        let out = s(&iconset.join(name));
        steps.push(Step::new("sips", &["-z", &n, &n, &s(png), "--out", &out], ""));
    };
    for size in [16, 32, 128, 256, 512] {
        sips(size, format!("icon_{size}x{size}.png"));
    }
    for size in [16, 32, 128, 256] {
        sips(size * 2, format!("icon_{size}x{size}@2x.png"));
    }
    steps.push(Step::new(
        "iconutil",
        &["-c", "icns", &s(iconset), "-o", &s(icns)],
        "",
    ));
    steps
}

pub(crate) fn sign_steps(app: &Path, identity: &str) -> Vec<Step> {
    let app = s(app);
    vec![
        Step::new(
            "codesign",
            &["--force", "--sign", identity, "--timestamp=none", &app],
            "",
        ),
        Step::new(
            "codesign",
            &["--verify", "--strict", "--verbose=2", &app],
            "",
        ),
    ]
}

pub(crate) fn zip_step(dist_dir: &Path, zip: &str) -> Step {
    Step::new(
        "ditto",
        &["-c", "-k", "--keepParent", &format!("{APP_NAME}.app"), zip],
        &s(dist_dir),
    )
}

/// Identita podpisu: prázdná nebo chybějící proměnná znamená ad-hoc (`-`).
pub(crate) fn sign_identity(var: Option<String>) -> String {
    match var {
        Some(v) if !v.is_empty() => v,
        _ => "-".to_string(),
    }
}

pub(crate) fn zip_name(version: &str) -> String {
    format!("AWP-Trimmer-{version}-arm64.zip")
}

pub(crate) fn info_plist(version: &str) -> String {
    let strings = [
        ("CFBundleName", APP_NAME),
        ("CFBundleDisplayName", APP_NAME),
        ("CFBundleIdentifier", BUNDLE_ID),
        ("CFBundleExecutable", BINARY),
        ("CFBundleIconFile", "AppIcon"),
        ("CFBundlePackageType", "APPL"),
        ("CFBundleShortVersionString", version),
        ("CFBundleVersion", version),
        ("CFBundleInfoDictionaryVersion", "6.0"),
        ("LSMinimumSystemVersion", "14.0"),
    ];
    let mut body = String::new();
    for (key, value) in strings {
        body.push_str(&format!("\t<key>{key}</key>\n\t<string>{value}</string>\n"));
    }
    for key in ["LSUIElement", "NSHighResolutionCapable"] {
        body.push_str(&format!("\t<key>{key}</key>\n\t<true/>\n"));
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \
         \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n<dict>\n{body}</dict>\n</plist>\n"
    )
}

/// Sestaví zip s aplikací v `target/dist` (volá se jen na macOS, viz `main::dist`).
pub(crate) fn run() -> Result<()> {
    let version = env!("CARGO_PKG_VERSION");
    let root = root();
    let dist_dir = root.join("target/dist");
    let app = dist_dir.join(format!("{APP_NAME}.app"));
    let contents = app.join("Contents");
    let iconset = dist_dir.join("AppIcon.iconset");
    let zip = zip_name(version);
    for phase in PHASES {
        match phase {
            Phase::Build => run_steps(build_steps(), "sestavení selhalo")?,
            Phase::Assemble => {
                if dist_dir.exists() {
                    fs::remove_dir_all(&dist_dir).context("smazání target/dist")?;
                }
                fs::create_dir_all(contents.join("MacOS"))?;
                fs::create_dir_all(contents.join("Resources"))?;
                fs::copy(
                    root.join(format!("target/{TARGET}/release/{BINARY}")),
                    contents.join("MacOS").join(BINARY),
                )
                .context("kopie binárky")?;
                fs::write(contents.join("Info.plist"), info_plist(version))?;
            }
            Phase::Icon => {
                fs::create_dir_all(&iconset)?;
                let steps = icon_steps(
                    &root.join("crates/app/icons/icon.png"),
                    &iconset,
                    &contents.join("Resources/AppIcon.icns"),
                );
                run_steps(steps, "ikona selhala")?;
                fs::remove_dir_all(&iconset)?;
            }
            Phase::Sign => {
                let identity = sign_identity(env::var("AWP_SIGN_IDENTITY").ok());
                run_steps(sign_steps(&app, &identity), "podpis selhal")?;
            }
            Phase::Zip => {
                run_steps(vec![zip_step(&dist_dir, &zip)], "zip selhal")?;
            }
        }
    }
    println!("hotovo: target/dist/{zip}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn zip_name_has_version_and_arch() {
        assert_eq!(zip_name("0.2.0"), "AWP-Trimmer-0.2.0-arm64.zip");
    }

    #[test]
    fn sign_identity_defaults_to_adhoc() {
        assert_eq!(sign_identity(None), "-");
        assert_eq!(sign_identity(Some(String::new())), "-");
        assert_eq!(
            sign_identity(Some("Developer ID Application: X".into())),
            "Developer ID Application: X"
        );
    }

    #[test]
    fn info_plist_keys() {
        let plist = info_plist("0.2.0");
        // Bílé znaky mezi tagy nehrají roli.
        let compact: String = plist.split_whitespace().collect();
        assert!(plist.starts_with("<?xml"));
        assert!(plist.contains("<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\""));
        for pair in [
            "<key>CFBundleIdentifier</key><string>cz.malcoolm.awp-trimmer</string>",
            "<key>CFBundleShortVersionString</key><string>0.2.0</string>",
            "<key>CFBundleVersion</key><string>0.2.0</string>",
            "<key>LSUIElement</key><true/>",
            "<key>LSMinimumSystemVersion</key><string>14.0</string>",
            "<key>CFBundleExecutable</key><string>awp-trimmer</string>",
            "<key>CFBundleName</key><string>AWPTrimmer</string>",
            "<key>CFBundleDisplayName</key><string>AWPTrimmer</string>",
            "<key>CFBundleIconFile</key><string>AppIcon</string>",
            "<key>NSHighResolutionCapable</key><true/>",
            "<key>CFBundlePackageType</key><string>APPL</string>",
        ] {
            assert!(compact.contains(pair), "chybí {pair}");
        }
    }

    #[test]
    fn build_steps_release_arm64() {
        assert_eq!(
            build_steps(),
            vec![
                Step::new("trunk", &["build", "--release", "--locked"], "crates/ui"),
                Step::new(
                    "cargo",
                    &[
                        "build",
                        "--release",
                        "--locked",
                        "--target",
                        "aarch64-apple-darwin",
                        "-p",
                        "awp-trimmer",
                        "--features",
                        "custom-protocol"
                    ],
                    ""
                ),
            ]
        );
    }

    #[test]
    fn icon_steps_sizes() {
        let steps = icon_steps(
            Path::new("in.png"),
            Path::new("set.iconset"),
            Path::new("out.icns"),
        );
        assert_eq!(steps.len(), 10);
        let sips: Vec<(String, String)> = steps[..9]
            .iter()
            .map(|st| {
                assert_eq!(st.program, "sips");
                assert_eq!(st.args[0], "-z");
                assert_eq!(st.args[1], st.args[2]);
                assert_eq!(st.args[3], "in.png");
                assert_eq!(st.args[4], "--out");
                (st.args[1].clone(), st.args[5].clone())
            })
            .collect();
        let expected = [
            ("16", "icon_16x16.png"),
            ("32", "icon_32x32.png"),
            ("128", "icon_128x128.png"),
            ("256", "icon_256x256.png"),
            ("512", "icon_512x512.png"),
            ("32", "icon_16x16@2x.png"),
            ("64", "icon_32x32@2x.png"),
            ("256", "icon_128x128@2x.png"),
            ("512", "icon_256x256@2x.png"),
        ];
        for ((size, out), (esize, name)) in sips.iter().zip(expected) {
            assert_eq!(size, esize);
            assert_eq!(PathBuf::from(out), Path::new("set.iconset").join(name));
        }
        assert_eq!(steps[9].program, "iconutil");
        assert_eq!(
            steps[9].args,
            vec!["-c", "icns", "set.iconset", "-o", "out.icns"]
        );
    }

    #[test]
    fn sign_steps_sign_then_verify() {
        let steps = sign_steps(Path::new("A.app"), "Ident");
        assert_eq!(
            steps,
            vec![
                Step::new(
                    "codesign",
                    &["--force", "--sign", "Ident", "--timestamp=none", "A.app"],
                    ""
                ),
                Step::new(
                    "codesign",
                    &["--verify", "--strict", "--verbose=2", "A.app"],
                    ""
                ),
            ]
        );
    }

    #[test]
    fn zip_step_runs_in_dist_dir() {
        let st = zip_step(Path::new("/d"), "x.zip");
        assert_eq!(st.program, "ditto");
        assert_eq!(
            st.args,
            vec!["-c", "-k", "--keepParent", "AWP Trimmer.app", "x.zip"]
        );
        assert_eq!(st.dir, PathBuf::from("/d"));
    }

    #[test]
    fn dist_steps_order() {
        assert_eq!(
            PHASES,
            [
                Phase::Build,
                Phase::Assemble,
                Phase::Icon,
                Phase::Sign,
                Phase::Zip
            ]
        );
        // Podpis až po doplnění všech souborů, zip až po podpisu.
        let pos = |p: Phase| PHASES.iter().position(|x| *x == p).unwrap();
        assert!(pos(Phase::Sign) > pos(Phase::Icon));
        assert!(pos(Phase::Sign) > pos(Phase::Assemble));
        assert!(pos(Phase::Zip) > pos(Phase::Sign));
        assert_eq!(pos(Phase::Zip), PHASES.len() - 1);
    }
}
