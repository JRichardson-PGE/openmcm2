//! Tricks players made: `.trx` files whose motions play in place of the
//! game's own for a stunt. Each goes in the game folder's `TRICKS`, and
//! the game lays them over `BIKE.RES` as it reads it, so the game's own
//! files are never changed and taking a trick out brings the stock stunt
//! back. They're numbered as they come: the newest wins a stunt two of
//! them change.

use crate::game::find_ci;
use crate::unpack;
use mm2_formats::trx;
use std::path::Path;

/// The folder tricks go in, in the game folder.
pub const FOLDER: &str = "TRICKS";
/// What a trick added from the player's own disk is kept under.
pub const OWN: &str = "file:";

/// The stunts as the game names them (`mm2_physics::stunt::TRICKS`).
const STUNTS: [&str; 16] = [
    "BarKneel", "SplitX", "BKahuna", "Cordova", "HeelClicker", "NacNac", "SuperMan", "AirWalk", "BarHop", "SeatGrab", "SaranWrap", "CliffHanger", "HeartAttack", "TailGrab", "LazyBoy", "DCanCan",
];

/// Puts the tricks in the download `bytes` (its file called `file`) into
/// `game/TRICKS`. The Free Pack alone has no stunts to change.
pub fn install(bytes: &[u8], file: &str, name: &str, game: &Path) -> Result<Vec<String>, String> {
    if find_ci(game, "RES/BIKE.RES").is_none() {
        return Ok(Vec::new());
    }
    let inside = unpack::open(bytes, file, |n| n.to_ascii_lowercase().ends_with(".trx"))?;
    let good: Vec<_> = inside.into_iter().filter(|f| trx::motions(&f.data).is_ok_and(|m| !m.is_empty())).collect();
    if good.is_empty() {
        return Err("there's no trick the game can use (.trx) in the download".into());
    }
    let dir = find_ci(game, FOLDER).unwrap_or_else(|| game.join(FOLDER));
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let number = |n: &str| n.split(' ').next().and_then(|d| d.parse::<u32>().ok()).unwrap_or(0);
    let last = std::fs::read_dir(&dir).map(|l| l.flatten().map(|e| number(&e.file_name().to_string_lossy())).max().unwrap_or(0)).unwrap_or(0);
    let mut files = Vec::new();
    for (i, f) in good.iter().enumerate() {
        let out = format!("{:05} {name}.trx", last.saturating_add(1 + i as u32));
        std::fs::write(dir.join(&out), &f.data).map_err(|e| format!("{}: {e}", dir.display()))?;
        files.push(format!("{FOLDER}/{out}"));
    }
    Ok(files)
}

/// The stunts the trick `files` in `game` change, each once.
pub fn changes(game: &Path, files: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for f in files {
        for (name, _) in std::fs::read(game.join(f)).ok().and_then(|b| trx::motions(&b).ok()).unwrap_or_default() {
            let s = trx::stunt(&name, &STUNTS);
            if !out.contains(&s) {
                out.push(s);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_tricks_as_they_come() {
        let game = std::env::temp_dir().join(format!("mm2-tricks-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&game);
        let mut mot = [1u32.to_le_bytes(), 1u32.to_le_bytes()].concat();
        mot.push(1);
        mot.extend([0u8; 36]);
        let trx = mm2_formats::rs2::build(&[("bAirwalk.mot", &mot), ("Airwalk.mot", &mot)]);
        assert!(install(&trx, "w.trx", "Whip", &game).unwrap().is_empty());
        std::fs::create_dir_all(game.join("RES")).unwrap();
        std::fs::write(game.join("RES/BIKE.RES"), b"x").unwrap();
        assert_eq!(install(&trx, "w.trx", "Whip", &game).unwrap(), ["TRICKS/00001 Whip.trx"]);
        let second = install(&trx, "w.trx", "Flip", &game).unwrap();
        assert_eq!(second, ["TRICKS/00002 Flip.trx"]);
        assert_eq!(changes(&game, &second), ["AirWalk"]);
        assert!(install(b"junk", "w.trx", "Bad", &game).unwrap_err().contains("no trick"));
        std::fs::remove_dir_all(&game).unwrap();
    }
}
