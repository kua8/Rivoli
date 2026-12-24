use std::path::{Path, PathBuf};
use std::sync::LazyLock;

pub const OVERRIDE: &str = "RIVOLI_HOME";
const BESIDE: &str = "Rivoli-data";

static BY_THE_APP: LazyLock<Option<PathBuf>> = LazyLock::new(|| beside(&std::env::current_exe().ok()?));

// A portable copy goes by its name, and later by the folder it made, so renaming it is fine.
fn beside(exe: &Path) -> Option<PathBuf> {
    let data = exe.parent()?.join(BESIDE);
    let named = exe.file_stem()?.to_string_lossy().to_lowercase().contains("portable");
    (named || data.is_dir() || being_built(exe)).then_some(data)
}

// A copy still in cargo's folder stays away from the history of the Rivoli someone really uses.
fn being_built(exe: &Path) -> bool {
    exe.ancestors().skip(2).take(6).any(|dir| dir.join("CACHEDIR.TAG").is_file())
}

pub fn portable() -> bool {
    BY_THE_APP.is_some() && !std::env::current_exe().is_ok_and(|exe| being_built(&exe))
}

pub fn home() -> PathBuf {
    if let Some(dir) = std::env::var_os(OVERRIDE) {
        return dir.into();
    }
    BY_THE_APP.clone().unwrap_or_else(|| std::env::var_os("LOCALAPPDATA").map_or_else(std::env::temp_dir, PathBuf::from).join("Rivoli"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_portable_copy_keeps_its_files_beside_it() {
        let dir = std::env::temp_dir().join(format!("rivoli-home-{}", std::process::id()));
        let data = dir.join(BESIDE);
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(beside(&dir.join("Rivoli.exe")), None);
        assert_eq!(beside(&dir.join("Rivoli-Portable (1).exe")), Some(data.clone()));
        std::fs::create_dir_all(&data).unwrap();
        assert_eq!(beside(&dir.join("Rivoli.exe")), Some(data));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_copy_being_built_keeps_away_from_the_real_history() {
        let real = std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("Rivoli"));
        assert_ne!(Some(home()), real);
        let dir = std::env::temp_dir().join(format!("rivoli-built-{}", std::process::id()));
        let exe = dir.join("target").join("release").join("Rivoli.exe");
        std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
        assert_eq!(beside(&exe), None);
        std::fs::write(dir.join("target").join("CACHEDIR.TAG"), "").unwrap();
        assert_eq!(beside(&exe), Some(exe.with_file_name(BESIDE)));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
