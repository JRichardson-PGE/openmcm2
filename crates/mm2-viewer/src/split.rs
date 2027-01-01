//! Split screen (the fork's, from the Multiplayer menu's Split Screen
//! lobby): up to four players at one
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
    fn areas_cover_the_window() {
        assert_eq!(area(0, 2, (1920, 1080)), (0, 0, 1920, 540));
        assert_eq!(area(1, 2, (1920, 1080)), (0, 540, 1920, 540));
        assert_eq!(area(0, 4, (1920, 1080)), (0, 0, 960, 540));
        assert_eq!(area(3, 4, (1920, 1080)), (960, 540, 960, 540));
        assert_eq!(area(2, 3, (1920, 1080)), (0, 540, 960, 540));
    }
}
