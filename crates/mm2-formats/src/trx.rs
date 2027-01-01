//! `.trx` trick files, as players' trick makers saved them from 2003: an
//! archive like the game's own (`FAOE` over `RS2`, keyed as a `.res`)
//! with the `.mot` motions that take the place of `BIKE.RES`'s of the
//! same names, and a `TD.ini` that says who made it:
//!
//! ```text
//! Airwalk.mot    the rider's motion
//! bAirwalk.mot   the bike's
//! TD.ini         [Info] Files, Author, Name ... [File_1] maker, replaces
//! ```

use crate::anim::Motion;
use crate::{faoe, rs2, Result};

/// The most frames a trick's motion may have (the stock ones are under a
/// hundred).
const MOST_FRAMES: usize = 2000;

/// The motions in the trick file `bytes`: each one's name in `BIKE.RES`
/// and its data. Ones that don't read as motions are left out.
pub fn motions(bytes: &[u8]) -> Result<Vec<(String, Vec<u8>)>> {
    let plain = if bytes.starts_with(rs2::MAGIC) { bytes.to_vec() } else { faoe::decode(bytes, "bike.res")? };
    let ar = rs2::Archive::parse(&plain)?;
    Ok(ar
        .entries()
        .iter()
        .filter(|e| e.name.to_ascii_lowercase().ends_with(".mot"))
        .map(|e| (e.name.rsplit(['\\', '/']).next().unwrap_or(&e.name).to_string(), ar.data(e)))
        .filter(|(_, d)| keys(d).is_some())
        .map(|(n, d)| (n, d.to_vec()))
        .collect())
}

/// The model frames a motion moves, when every number in it is one and it
/// is of a sane length.
fn keys(mot: &[u8]) -> Option<Vec<usize>> {
    let m = Motion::parse(mot).ok()?;
    let first: Vec<usize> = m.frames.first()?.iter().map(|k| k.frame).collect();
    let good = m.frames.len() <= MOST_FRAMES
        && m.frames.iter().all(|f| f.iter().map(|k| k.frame).eq(first.iter().copied()) && f.iter().all(|k| k.look.iter().chain(&k.up).chain(&k.position).all(|v| v.is_finite())));
    good.then_some(first)
}

/// Whether the motion `new` can play in place of `stock`: it moves the
/// same parts of the model.
pub fn fits(new: &[u8], stock: &[u8]) -> bool {
    matches!((keys(new), keys(stock)), (Some(a), Some(b)) if a == b)
}

/// The stunt a motion file is for, by its name: `bAirwalk.mot` is the
/// bike's part of `Airwalk`.
pub fn stunt(file: &str, stunts: &[&str]) -> String {
    let stem = file.rsplit_once('.').map_or(file, |(s, _)| s);
    let known = |s: &str| {
        let (base, alt) = match s.to_ascii_lowercase().strip_suffix("alt") {
            Some(b) => (b.to_string(), " (alt)"),
            None => (s.to_ascii_lowercase(), ""),
        };
        stunts.iter().find(|t| t.eq_ignore_ascii_case(&base)).map(|t| format!("{t}{alt}"))
    };
    known(stem).or_else(|| known(stem.strip_prefix(['b', 'B'])?)).unwrap_or_else(|| stem.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mot(frames: u32, parts: &[u8], x: f32) -> Vec<u8> {
        let mut b = [frames.to_le_bytes(), (parts.len() as u32).to_le_bytes()].concat();
        for _ in 0..frames {
            for &p in parts {
                b.push(p);
                for f in [0.0, 0.0, 1.0, 0.0, 1.0, 0.0, x, 2.0, 3.0] {
                    b.extend_from_slice(&f32::to_le_bytes(f));
                }
            }
        }
        b
    }

    #[test]
    fn reads_the_motions_alone() {
        let (good, bad) = (mot(3, &[1, 2], 1.0), mot(3, &[1, 2], f32::NAN));
        let trx = rs2::build(&[("Airwalk.mot", &good), ("bAirwalk.mot", &bad), ("TD.ini", b"[Info]"), ("x.exe", b"no")]);
        assert_eq!(motions(&trx).unwrap(), [("Airwalk.mot".to_string(), good)]);
        assert!(motions(b"<html>").is_err());
    }

    #[test]
    fn fits_the_same_parts_at_any_length() {
        assert!(fits(&mot(9, &[1, 2], 0.0), &mot(3, &[1, 2], 0.0)));
        assert!(!fits(&mot(3, &[1], 0.0), &mot(3, &[1, 2], 0.0)));
    }

    #[test]
    fn names_the_stunt() {
        let l = ["BarKneel", "AirWalk"];
        assert_eq!(stunt("bAirwalk.mot", &l), "AirWalk");
        assert_eq!(stunt("BarKneel.mot", &l), "BarKneel");
        assert_eq!(stunt("bBarKneelAlt.mot", &l), "BarKneel (alt)");
        assert_eq!(stunt("Taunt1.mot", &l), "Taunt1");
    }
}
