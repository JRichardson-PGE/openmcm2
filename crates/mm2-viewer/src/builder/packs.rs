//! The object packs the launcher gets (`mm2-launcher`'s `objects.rs`):
//! each a folder of `.slt` models and their `.tga` pictures in the game
//! folder's `OBJECTS`, or the Free Pack's when there's no game.

use crate::fs;
use crate::pick::Picked;
use std::path::{Path, PathBuf};

pub struct Pack {
    pub name: String,
    /// Its `.slt` files, by name.
    pub models: Vec<PathBuf>,
}

/// The packs in the first of the game's and the Free Pack's folders that
/// has any, by name.
pub fn list(game: Option<&Path>) -> Vec<Pack> {
    [game.map(Path::to_path_buf), crate::freepack::root()].into_iter().flatten().map(|home| packs_in(&home)).find(|p| !p.is_empty()).unwrap_or_default()
}

fn packs_in(home: &Path) -> Vec<Pack> {
    let inside = |dir: &Path| -> Vec<PathBuf> { fs::read_dir(dir).map(|l| l.flatten().map(|e| e.path()).collect()).unwrap_or_default() };
    let Some(top) = inside(home).into_iter().find(|p| p.file_name().is_some_and(|n| n.eq_ignore_ascii_case("OBJECTS"))) else {
        return Vec::new();
    };
    let mut packs: Vec<Pack> = inside(&top)
        .into_iter()
        .filter_map(|dir| {
            let name = dir.file_name()?.to_string_lossy().into_owned();
            let mut models: Vec<PathBuf> = inside(&dir).into_iter().filter(|p| ends(p, "slt")).collect();
            models.sort_by_key(|p| p.to_string_lossy().to_ascii_lowercase());
            (!models.is_empty()).then_some(Pack { name, models })
        })
        .collect();
    packs.sort_by_key(|p| p.name.to_ascii_lowercase());
    packs
}

fn ends(p: &Path, ext: &str) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case(ext))
}

/// A model's own file and every picture beside it, as if picked by hand
/// (the builder keeps the pictures it names).
pub fn files(model: &Path) -> Vec<Picked> {
    let beside = model.parent().and_then(|d| fs::read_dir(d).ok());
    std::iter::once(model.to_path_buf())
        .chain(beside.into_iter().flatten().flatten().map(|e| e.path()).filter(|p| ends(p, "tga")))
        .filter_map(|p| Some((p.file_name()?.to_string_lossy().into_owned(), fs::read(&p).ok()?)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_packs_and_reads_a_model_with_its_pictures() {
        let home = std::env::temp_dir().join(format!("mm2-packs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        for (f, d) in [("Objects/Tents/B.SLT", "b"), ("Objects/Tents/a.slt", "a"), ("Objects/Tents/a.tga", "t"), ("Objects/Empty/x.tga", "x")] {
            let f = home.join(f);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, d).unwrap();
        }
        let l = packs_in(&home);
        assert_eq!(l.len(), 1);
        assert_eq!((l[0].name.as_str(), l[0].models.len()), ("Tents", 2));
        assert_eq!(files(&l[0].models[0]), [("a.slt".to_string(), b"a".to_vec()), ("a.tga".to_string(), b"t".to_vec())]);
        std::fs::remove_dir_all(&home).unwrap();
    }
}
