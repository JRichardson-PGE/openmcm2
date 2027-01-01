//! Split screen (the fork's, an extra): up to four players at one
//! computer, each with a controller and a part of the window. The race
//! keeps the other players in its seats ([`crate::race::Seat`]); here is
//! who plays with what and where each one's picture goes.

use crate::input::KeyAxis;
use crate::ride::Controls;

/// The most players on one screen.
pub const MOST: usize = 4;

/// One player at this computer: the pad they ride with (by
/// [`crate::pad::Pads::ids`]'s number), whether the keyboard is theirs,
/// and their own copies of the input state the game keeps for its one
/// player.
#[derive(Debug, Clone, Default)]
pub struct Player {
    pub pad: Option<usize>,
    pub keyboard: bool,
    pub steer_keys: KeyAxis,
    pub lean_keys: KeyAxis,
    pub stick: Controls,
    pub pad_smooth: (f32, Option<web_time::Instant>),
    /// The pad's buttons down last frame, a bit each, to see presses.
    pub buttons: u32,
}

/// Who plays with what, for the pads plugged in: a player for each pad
/// and, with `keyboard_rider`, the keyboard, up to [`MOST`]. With a pad
/// for every player the first has the keyboard too; otherwise the
/// keyboard is the first player's alone and the pads go to the others.
/// Without `keyboard_rider` only pads get players, the keyboard with the
/// first. Fewer than two players is no split screen (empty).
pub fn players(pads: &[usize], room: usize, keyboard_rider: bool) -> Vec<Player> {
    let most = MOST.min(room);
    let pads = &pads[..pads.len().min(most)];
    let mut out: Vec<Player> = Vec::new();
    if keyboard_rider && pads.len() < most {
        out.push(Player { keyboard: true, ..Default::default() });
    }
    for &p in pads {
        out.push(Player { pad: Some(p), keyboard: out.is_empty(), ..Default::default() });
    }
    if out.len() < 2 {
        return Vec::new();
    }
    out
}

/// The players the Split Screen lobby had join, in order: each the pad
/// they ride with, or none for the keyboard, up to [`MOST`] and `room`.
/// If the keyboard didn't join, it rides with the first player too.
/// Fewer than two is no split screen (empty).
#[cfg_attr(not(feature = "pads"), allow(dead_code))]
pub fn from_lobby(joined: &[Option<usize>], room: usize) -> Vec<Player> {
    let mut out: Vec<Player> = joined
        .iter()
        .take(MOST.min(room))
        .map(|&pad| Player { pad, keyboard: pad.is_none(), ..Default::default() })
        .collect();
    if out.len() < 2 {
        return Vec::new();
    }
    if !out.iter().any(|p| p.keyboard) {
        out[0].keyboard = true;
    }
    out
}

/// Where player `k` of `n` goes in a `width × height` window: x, y,
/// width, height. Two share it top and bottom; three and four take a
/// quarter each (the fourth corner black with three).
pub fn area(k: usize, n: usize, (width, height): (u32, u32)) -> (u32, u32, u32, u32) {
    let (hw, hh) = (width / 2, height / 2);
    match n {
        0 | 1 => (0, 0, width, height),
        2 => (0, k as u32 * hh, width, hh),
        _ => ((k as u32 % 2) * hw, (k as u32 / 2) * hh, hw, hh),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn players_as_they_joined() {
        // One rider: no split screen.
        assert!(from_lobby(&[Some(3)], 8).is_empty());
        // Two pads: the keyboard with the first.
        let p = from_lobby(&[Some(5), Some(2)], 8);
        assert_eq!(p.len(), 2);
        assert_eq!((p[0].pad, p[0].keyboard), (Some(5), true));
        assert_eq!((p[1].pad, p[1].keyboard), (Some(2), false));
        // The keyboard joined second: the keyboard is that rider's alone.
        let p = from_lobby(&[Some(5), None, Some(1)], 8);
        assert_eq!(p.len(), 3);
        assert!(!p[0].keyboard && p[1].keyboard && p[1].pad.is_none() && !p[2].keyboard);
        // No more than there's room for.
        assert_eq!(from_lobby(&[Some(1), Some(2), Some(3), Some(4), None], 8).len(), MOST);
        assert_eq!(from_lobby(&[Some(1), Some(2), Some(3)], 2).len(), 2);
    }

    #[test]
    fn players_for_the_pads_plugged_in() {
        // No pad: one player, no split screen.
        assert!(players(&[], 8, true).is_empty());
        // One pad: the keyboard and the pad.
        let p = players(&[7], 8, true);
        assert_eq!(p.len(), 2);
        assert!(p[0].keyboard && p[0].pad.is_none());
        assert_eq!((p[1].pad, p[1].keyboard), (Some(7), false));
        // Three pads: four players.
        assert_eq!(players(&[1, 2, 3], 8, true).len(), 4);
        // Four pads: a pad each, the keyboard with the first.
        let p = players(&[1, 2, 3, 4], 8, true);
        assert_eq!(p.len(), 4);
        assert_eq!((p[0].pad, p[0].keyboard), (Some(1), true));
        assert!(p[1..].iter().all(|p| !p.keyboard));
        // Five: still four.
        assert_eq!(players(&[1, 2, 3, 4, 5], 8, true).len(), 4);
        // Only two riders in the race: two players.
        assert_eq!(players(&[1, 2, 3], 2, true).len(), 2);
        assert!(players(&[1, 2, 3], 1, true).is_empty());
    }

    #[test]
    fn pads_only_when_the_keyboard_shares() {
        // Two pads: two players, the keyboard with the first.
        let p = players(&[4, 9], 8, false);
        assert_eq!(p.len(), 2);
        assert_eq!((p[0].pad, p[0].keyboard), (Some(4), true));
        assert_eq!((p[1].pad, p[1].keyboard), (Some(9), false));
        // One pad: no split screen.
        assert!(players(&[4], 8, false).is_empty());
    }

    #[test]
    fn areas_cover_the_window() {
        assert_eq!(area(0, 2, (1920, 1080)), (0, 0, 1920, 540));
        assert_eq!(area(1, 2, (1920, 1080)), (0, 540, 1920, 540));
        assert_eq!(area(0, 4, (1920, 1080)), (0, 0, 960, 540));
        assert_eq!(area(3, 4, (1920, 1080)), (960, 540, 960, 540));
        assert_eq!(area(2, 3, (1920, 1080)), (0, 540, 960, 540));
    }
}
