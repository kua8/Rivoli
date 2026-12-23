use std::path::{Path, PathBuf};
use std::sync::LazyLock;

pub const OVERRIDE: &str = "RIVOLI_HOME";
const BESIDE: &str = "Rivoli-data";

static BY_THE_APP: LazyLock<Option<PathBuf>> = LazyLock::new(|| beside(&std::env::current_exe().ok()?));

// A portable copy goes by its name, and later by the folder it made, so renaming it is fine.
fn beside(exe: &Path) -> Option<PathBuf> {
    let data = exe.parent()?.join(BESIDE);
    let named = exe.file_stem()?.to_string_lossy().to_lowercase().contains("portable");
    (named || data.is_dir()).then_some(data)
}

pub fn portable() -> bool {
    BY_THE_APP.is_some()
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
}
