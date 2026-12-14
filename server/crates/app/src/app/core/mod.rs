//! The objects as their views read them (DC1a, OBJECT-MAP-2): each object's facts read once, for the domain to work out.

pub mod artists;
pub mod credit_hand;
pub mod labels;
pub mod records;
pub mod upgrade;

/// The page's generated types (ts-rs), as the page imports them from `web/src/lib/generated`: each a file of its own, pinned by the
/// shape its declaration holds.
#[cfg(test)]
pub(crate) mod generated {
    use std::path::PathBuf;

    /// Where the page's generated types are kept.
    pub fn dir() -> PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../web/src/lib/generated")
    }

    /// A generated type's file as kept, its line ends as ts-rs writes them; empty where there is none.
    pub fn kept(name: &str) -> String {
        std::fs::read_to_string(dir().join(format!("{name}.ts"))).unwrap_or_default().replace('\r', "")
    }

    /// The types `T` declares and depends on, written afresh by ts-rs to a scratch folder, are the ones kept, byte for byte: a stale
    /// one fails.
    pub fn current<T: ts_rs::TS + 'static>(scratch: &str) {
        let out = std::env::temp_dir().join(format!("cratarr-{scratch}-{}", std::process::id()));
        T::export_all(&ts_rs::Config::from_env().with_out_dir(&out)).unwrap();
        for entry in std::fs::read_dir(&out).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            let fresh = std::fs::read_to_string(&path).unwrap();
            assert_eq!(kept(name.trim_end_matches(".ts")), fresh, "web/src/lib/generated/{name} is not the server's type: write it again");
        }
        std::fs::remove_dir_all(&out).ok();
    }

    /// Each type is kept in a file of its own that declares it, its declaration holding each of its pins.
    pub fn pinned(shapes: &[(&str, &[&str])]) {
        for (name, pins) in shapes {
            let text = kept(name);
            assert!(text.contains(&format!("export type {name} = ")), "{name} in web/src/lib/generated");
            for pin in *pins {
                assert!(text.contains(pin), "{name}'s shape holds `{pin}`:\n{text}");
            }
        }
    }
}
