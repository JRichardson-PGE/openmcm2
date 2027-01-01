//! Object packs: models players made for their tracks, as the original
//! track editor's user models are (a `.slt` in text and the `.tga`
//! pictures it names). Each pack gets a folder of its own in the game
//! folder's `OBJECTS`, where the Course Builder's Objects tool lists them
//! to place.

use crate::game::find_ci;
use crate::unpack;
use std::path::Path;

/// The folder packs go in, in the game folder.
pub const FOLDER: &str = "OBJECTS";
/// The most models one pack may hold.
const MOST: usize = 1000;

/// Puts the models in the download `bytes` (its file called `file`) into
/// `game/OBJECTS/<pack>`. A model that doesn't read whole is left out.
pub fn install(bytes: &[u8], file: &str, pack: &str, game: &Path) -> Result<Vec<String>, String> {
    let is = |n: &str, e: &str| n.to_ascii_lowercase().ends_with(e);
    let inside = unpack::open(bytes, file, |n| is(n, ".slt") || (is(n, ".tga") && !is(n, "_art.tga")))?;
    let (models, pictures): (Vec<_>, Vec<_>) = inside.into_iter().partition(|f| is(&f.name, ".slt"));
    let models: Vec<_> = models.into_iter().filter(|m| reads_whole(&m.data)).take(MOST).collect();
    if models.is_empty() {
        return Err("there's no Motocross Madness 2 model (.slt) in the download".into());
    }
    let pictures = pictures.into_iter().filter(|p| mm2_formats::tga::parse(&p.data).is_ok());
    let top = find_ci(game, FOLDER).unwrap_or_else(|| game.join(FOLDER));
    let dir = top.join(pack);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut files = Vec::new();
    for f in models.into_iter().chain(pictures) {
        let out = dir.join(&f.name);
        std::fs::write(&out, &f.data).map_err(|e| format!("{}: {e}", out.display()))?;
        files.push(format!("{FOLDER}/{pack}/{}", f.name));
    }
    Ok(files)
}

/// Whether the game can draw the model: it reads, has something in it,
/// and its faces only use corners it has.
fn reads_whole(slt: &[u8]) -> bool {
    mm2_formats::slt::parse(slt).is_ok_and(|m| {
        let surfaces = || m.lods.iter().flat_map(|l| &l.surfaces);
        surfaces().any(|s| !s.faces.is_empty()) && surfaces().all(|s| s.faces.iter().flatten().all(|&i| (i as usize) < s.positions.len()))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn slt(face: &str) -> String {
        format!("[Materials]\nNumberOfMaterials=1\n[Material - 0]\nTextureMap=a.tga\n[LOD 0]\nNumberOfSurfaces=1\n[LOD 0 - Surface 0]\nMaterial#0=0\n[LOD 0 - Surface 0 - Vertices]\n{}[LOD 0 - Surface 0 - Faces]\n{face}\n", "0,0,0,0,1,0,0,0,0,0,1,0,1,1,1\n".repeat(3))
    }

    #[test]
    fn puts_a_pack_in_its_own_folder() {
        let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        let tga = [&[0u8, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 1, 0, 24, 0][..], &[1, 2, 3]].concat();
        for (name, data) in [("p/Tent.SLT", slt("0,1,2").into_bytes()), ("p/bad.slt", slt("0,1,9").into_bytes()), ("p/a.tga", tga.clone()), ("p/Tent_art.tga", tga), ("p/run.exe", b"no".to_vec())] {
            w.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
            w.write_all(&data).unwrap();
        }
        let zip = w.finish().unwrap().into_inner();
        let game = std::env::temp_dir().join(format!("mm2-objects-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&game);
        std::fs::create_dir_all(&game).unwrap();
        assert_eq!(install(&zip, "p.zip", "My pack", &game).unwrap(), ["OBJECTS/My pack/Tent.SLT", "OBJECTS/My pack/a.tga"]);
        assert!(install(b"\xff\xd8", "p.jpg", "Pic", &game).unwrap_err().contains("picture"));
        assert!(!game.join("OBJECTS/Pic").exists());
        std::fs::remove_dir_all(&game).unwrap();
    }
}
