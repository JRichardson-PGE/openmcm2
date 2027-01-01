//! Controller Setup (the fork's): a screen over the options, worked with
//! the pad alone, that lists every riding action and race key with the
//! pad inputs that do it, and moves any of them to any button, stick
//! direction or trigger, or leaves it on none.
//!
//! Up and down pick a row; A waits for the input for it, Y for a second
//! one, X takes the row's pad inputs away, B goes back. An input taken
//! for a row comes off whatever did it before, so each does one thing.
//! The keyboard's keys stay as the Controls page has them.

use super::{Options, Sub};
use crate::binds::{Bind, Extra};
use crate::profile::ACTIONS;
use crate::screens::keys;
use crate::ui::{Gfx, Ui};

/// The screen's state, kept in [`Options`]'s `sub`.
pub(super) struct PadSetup {
    /// The row picked: an action, a race key, or last the factory row.
    pub at: usize,
    /// The first row shown, when they don't all fit.
    top: usize,
    /// Pad presses bind only from the frame after the one that started
    /// the wait, so the A that asked isn't taken as the answer.
    pub armed: bool,
    /// What just happened, under the rows.
    pub note: String,
}

/// Rows: the game's actions, the race keys, and "back to the factory's".
const ROWS: usize = ACTIONS + Extra::ALL.len() + 1;
const FACTORY_ROW: usize = ROWS - 1;
/// Rows that fit on the screen at once.
const SHOWN: usize = 20;

/// DirectInput's numbers for the pad's face buttons and the D-pad.
const A: i32 = 0;
const B: i32 = 1;
const X: i32 = 2;
const Y: i32 = 3;
const DPAD_UP: i32 = 10;
const DPAD_DOWN: i32 = 11;

/// The scan codes the keyboard works the screen with.
const UP: u32 = 0xc8;
const DOWN: u32 = 0xd0;
const ENTER: u32 = 0x1c;
const DELETE: u32 = 0xd3;
const BACKSPACE: u32 = 0x0e;

impl PadSetup {
    pub fn new() -> PadSetup {
        PadSetup { at: 0, top: 0, armed: false, note: START_NOTE.to_string() }
    }

    fn step(&mut self, by: i32) {
        self.at = (self.at as i32 + by).rem_euclid(ROWS as i32) as usize;
        if self.at < self.top {
            self.top = self.at;
        } else if self.at >= self.top + SHOWN {
            self.top = self.at + 1 - SHOWN;
        }
    }
}

const START_NOTE: &str = "Up/Down: pick   A: set   Y: set a 2nd   X: clear   B: done";

/// The row of the Controls page's scheme (see `row_slot`) that row `at`
/// binds, first or second.
fn controls_row(at: usize, second: bool) -> Option<usize> {
    match at {
        a if a < ACTIONS => Some(if second { ACTIONS + a } else { a }),
        a if a < ACTIONS + Extra::ALL.len() && !second => Some(2 * ACTIONS + (a - ACTIONS)),
        _ => None,
    }
}

impl Options {
    fn setup(&mut self) -> Option<&mut PadSetup> {
        match &mut self.sub {
            Some(Sub::Pad(s)) => Some(s),
            _ => None,
        }
    }

    pub(super) fn open_pad_setup(&mut self) {
        self.listening = None;
        self.sub = Some(Sub::Pad(PadSetup::new()));
    }

    /// Closes the screen: its bindings count in races from now, with the
    /// More control bindings extra or without it.
    pub(super) fn close_pad_setup(&mut self, ui: &Ui) {
        self.listening = None;
        self.sub = None;
        self.p.binds.pad_setup = true;
        self.refill_keys(ui);
    }

    /// The joystick map the screen binds on: the one the Controls page
    /// shows if a joystick's, else the pad plugged in's.
    fn pad_map_device(&self) -> usize {
        let shown = self.p.controls.device as usize;
        if shown < crate::input::KEYBOARD {
            shown
        } else {
            keys::pad().map_or(3, |p| p.device)
        }
    }

    /// A pad button or stick press while the screen is up.
    pub(super) fn setup_pad(&mut self, ui: &Ui, input: (i32, i32)) {
        let listening = self.listening.is_some();
        let Some(s) = self.setup() else { return };
        if listening {
            if !s.armed || input.0 != 2 {
                return;
            }
            let row = self.listening;
            if row.is_some_and(|l| l < ACTIONS) {
                self.take_input(ui, input);
                if self.listening.is_none() {
                    self.setup_done(ui, row);
                }
            }
            return;
        }
        let at = s.at;
        match input {
            (2, DPAD_UP) => s.step(-1),
            (2, DPAD_DOWN) => s.step(1),
            (2, A) => self.setup_listen(ui, at, false),
            (2, Y) => self.setup_listen(ui, at, true),
            (2, X) => self.setup_clear(ui, at),
            (2, B) => self.close_pad_setup(ui),
            _ => {}
        }
    }

    /// A pad input as the fork's bindings have it (a stick's side, a
    /// trigger) while the screen is up.
    #[cfg_attr(not(feature = "pads"), allow(dead_code))]
    pub(super) fn setup_bind(&mut self, ui: &Ui, bind: Bind) {
        let listening = self.listening;
        let Some(s) = self.setup() else { return };
        let Some(line) = listening else {
            // The left stick steps through the rows too.
            match bind {
                Bind::Axis(-5, side) => s.step(side as i32),
                _ => {}
            }
            return;
        };
        if !s.armed || matches!(bind, Bind::Key(_)) {
            return;
        }
        // The game's rows: its map took buttons and steering or lean
        // sticks already (`take_input`).
        let game_row = super::row_slot(line).is_none();
        if !game_row || matches!(bind, Bind::Axis(..) | Bind::Trigger(_)) {
            self.take_bind(ui, bind);
            if self.listening.is_none() {
                self.setup_done(ui, Some(line));
            }
        }
    }

    /// A key while the screen is up: the arrows pick, Enter sets, Delete
    /// clears.
    pub(super) fn setup_key(&mut self, ui: &Ui, code: u32) {
        let listening = self.listening.is_some();
        let Some(s) = self.setup() else { return };
        if listening {
            return;
        }
        let at = s.at;
        match code {
            UP => s.step(-1),
            DOWN => s.step(1),
            ENTER => self.setup_listen(ui, at, false),
            DELETE | BACKSPACE => self.setup_clear(ui, at),
            _ => {}
        }
    }

    /// Escape: stops waiting, else closes the screen.
    pub(super) fn setup_escape(&mut self, ui: &Ui) {
        if self.listening.take().is_some() {
            if let Some(s) = self.setup() {
                s.note = "Left as it was.".into();
            }
            self.refill_keys(ui);
        } else {
            self.close_pad_setup(ui);
        }
    }

    /// Each frame: a wait started last frame takes presses from now.
    pub(super) fn setup_tick(&mut self) {
        let listening = self.listening.is_some();
        if let Some(s) = self.setup() {
            s.armed = listening;
        }
    }

    fn setup_listen(&mut self, ui: &Ui, at: usize, second: bool) {
        if at == FACTORY_ROW {
            if !second {
                self.setup_factory(ui);
            }
            return;
        }
        let Some(row) = controls_row(at, second) else {
            if let Some(s) = self.setup() {
                s.note = "Race keys take one pad button each.".into();
            }
            return;
        };
        let name = self.setup_label(ui, at);
        self.listening = Some(row);
        if let Some(s) = self.setup() {
            s.armed = false;
            let which = if second { "a 2nd input" } else { "the input" };
            s.note = format!("Press {which} for {name} now (Esc to keep it as it is).");
        }
    }

    fn setup_done(&mut self, ui: &Ui, row: Option<usize>) {
        let at = self.setup().map_or(0, |s| s.at);
        let name = self.setup_label(ui, at);
        let first = row.is_some_and(|r| r < ACTIONS || r >= 2 * ACTIONS);
        let text = if first { self.setup_first(ui, at) } else { self.setup_second(ui, at) };
        if let Some(s) = self.setup() {
            s.note = format!("{name}: {text}.");
        }
    }

    /// Takes the pad's inputs off row `at`, leaving its keys.
    fn setup_clear(&mut self, ui: &Ui, at: usize) {
        let device = self.pad_map_device();
        if at < ACTIONS {
            // Left unbound here, so no pad extra fills it either.
            self.p.keys.set(device, at, (-1, 0));
            for slot in [&mut self.p.binds.main[at], &mut self.p.binds.second[at]] {
                if slot.is_some_and(|b| !matches!(b, Bind::Key(_))) {
                    *slot = None;
                }
            }
        } else if let Some(&e) = Extra::ALL.get(at - ACTIONS) {
            let keys: Vec<Bind> = self.p.binds.extra(e).into_iter().filter(|b| matches!(b, Bind::Key(_))).collect();
            self.p.binds.set_extra(e, keys);
        } else {
            return;
        }
        let name = self.setup_label(ui, at);
        if let Some(s) = self.setup() {
            s.note = format!("{name}: no pad input now.");
        }
        self.refill_keys(ui);
    }

    /// The pad's inputs back to the factory's, the keys left alone.
    fn setup_factory(&mut self, ui: &Ui) {
        let device = self.pad_map_device();
        let factory = crate::input::factory_pad();
        for (a, &input) in factory.iter().enumerate() {
            self.p.keys.set(device, a, input);
        }
        for slot in self.p.binds.main.iter_mut().chain(self.p.binds.second.iter_mut()) {
            if slot.is_some_and(|b| !matches!(b, Bind::Key(_))) {
                *slot = None;
            }
        }
        for e in Extra::ALL {
            let mut list: Vec<Bind> = self.p.binds.extra(e).into_iter().filter(|b| matches!(b, Bind::Key(_))).collect();
            list.extend(e.factory().into_iter().filter(|b| !matches!(b, Bind::Key(_))));
            self.p.binds.set_extra(e, list);
        }
        if let Some(s) = self.setup() {
            s.note = "The pad is back to the factory's buttons.".into();
        }
        self.refill_keys(ui);
    }

    fn setup_label(&self, ui: &Ui, at: usize) -> String {
        match at {
            a if a < ACTIONS => ui.lang(402 + a as u32),
            a if a < ACTIONS + Extra::ALL.len() => Extra::ALL[a - ACTIONS].label().to_string(),
            _ => "Back to the factory's buttons".to_string(),
        }
    }

    /// Row `at`'s first pad input as the race reads it, the pad's extras
    /// (where an action is left on a key) too.
    fn setup_first(&self, ui: &Ui, at: usize) -> String {
        let lang = |id| ui.lang(id);
        if at < ACTIONS {
            if let Some(b) = self.p.binds.main[at].filter(|b| !matches!(b, Bind::Key(_))) {
                return b.name(lang);
            }
            let device = self.pad_map_device();
            let mut map: [(i32, i32); ACTIONS] = std::array::from_fn(|a| self.p.keys.get(device, a));
            if keys::pad().is_some_and(|i| i.family.is_some()) {
                map = crate::input::with_pad_extras(map, &self.p.binds.buttons(), crate::tweaks::more().kahuna_click);
            }
            return match map[at] {
                (2, code) => keys::input_name(2, code, lang),
                _ => "-".to_string(),
            };
        }
        match Extra::ALL.get(at - ACTIONS) {
            Some(&e) => {
                let pads: Vec<String> = self.p.binds.extra(e).into_iter().filter(|b| !matches!(b, Bind::Key(_))).map(|b| b.name(lang)).collect();
                if pads.is_empty() {
                    "-".to_string()
                } else {
                    pads.join(" / ")
                }
            }
            None => String::new(),
        }
    }

    fn setup_second(&self, ui: &Ui, at: usize) -> String {
        match self.p.binds.second.get(at).copied().flatten() {
            Some(b) if !matches!(b, Bind::Key(_)) => b.name(|id| ui.lang(id)),
            _ if at < ACTIONS => "-".to_string(),
            _ => String::new(),
        }
    }

    /// Draws the screen over the options.
    pub(super) fn draw_pad_setup(&mut self, ui: &mut Ui, gfx: &mut Gfx) {
        let Some(Sub::Pad(s)) = &self.sub else { return };
        let (at, top, note) = (s.at, s.top, s.note.clone());
        let listening = self.listening;
        ui.fill(gfx, [0.0, 0.0, 640.0, 480.0], [0.02, 0.03, 0.04, 0.9]);
        let text = |ui: &mut Ui, gfx: &mut Gfx, t: &str, x: f32, y: f32, pt: f32, bold: bool, color: [f32; 4]| {
            if t.is_empty() {
                return;
            }
            if let Some(tex) = ui.text(gfx, t, pt, bold) {
                let (w, h) = gfx.sprites.size(tex);
                gfx.sprites.quad(tex, [0.0, 0.0, 1.0, 1.0], [x, y, w as f32, h as f32], color);
            }
        };
        let white = [1.0, 1.0, 1.0, 1.0];
        let dim = [0.7, 0.72, 0.75, 1.0];
        let lime = [0.64, 0.76, 0.29, 1.0];
        text(ui, gfx, "CONTROLLER SETUP", 24.0, 14.0, 16.0, true, white);
        let pad = keys::pad().map(|p| p.name).filter(|n| !n.is_empty()).unwrap_or_else(|| "No pad found: press a button on it".into());
        text(ui, gfx, &pad, 260.0, 20.0, 9.0, false, dim);
        let (x_name, x_first, x_second) = (32.0, 250.0, 430.0);
        let row_h = 17.0;
        let y0 = 52.0;
        text(ui, gfx, "ACTION", x_name, y0 - 2.0, 8.0, true, dim);
        text(ui, gfx, "PAD", x_first, y0 - 2.0, 8.0, true, dim);
        text(ui, gfx, "2ND", x_second, y0 - 2.0, 8.0, true, dim);
        for (i, row) in (top..ROWS).take(SHOWN).enumerate() {
            let y = y0 + 14.0 + i as f32 * row_h;
            if row == at {
                ui.fill(gfx, [24.0, y - 2.0, 592.0, row_h], [0.64, 0.76, 0.29, 0.28]);
            }
            let waiting = |second: bool| row == at && listening.is_some() && listening == controls_row(row, second);
            let name = self.setup_label(ui, row);
            let color = if row == FACTORY_ROW { lime } else { white };
            text(ui, gfx, &name, x_name, y, 10.0, row == at, color);
            if row == FACTORY_ROW {
                continue;
            }
            let first = if waiting(false) { "press an input...".to_string() } else { self.setup_first(ui, row) };
            let second = if waiting(true) { "press an input...".to_string() } else { self.setup_second(ui, row) };
            text(ui, gfx, &first, x_first, y, 10.0, false, if waiting(false) { lime } else { white });
            text(ui, gfx, &second, x_second, y, 10.0, false, if waiting(true) { lime } else { white });
        }
        if top > 0 {
            text(ui, gfx, "more above", 540.0, y0 - 2.0, 8.0, false, dim);
        }
        if top + SHOWN < ROWS {
            text(ui, gfx, "more below", 540.0, y0 + 14.0 + SHOWN as f32 * row_h, 8.0, false, dim);
        }
        ui.fill(gfx, [0.0, 440.0, 640.0, 40.0], [0.0, 0.0, 0.0, 0.6]);
        text(ui, gfx, &note, 24.0, 446.0, 10.0, false, white);
        text(ui, gfx, START_NOTE, 24.0, 462.0, 8.0, false, dim);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_bind_the_controls_pages_slots() {
        assert_eq!(controls_row(0, false), Some(0));
        assert_eq!(controls_row(8, true), Some(ACTIONS + 8));
        assert_eq!(controls_row(ACTIONS, false), Some(2 * ACTIONS));
        assert_eq!(controls_row(ACTIONS, true), None, "race keys have no 2nd");
        assert_eq!(controls_row(FACTORY_ROW, false), None);
    }

    #[test]
    fn the_pick_goes_round_and_scrolls() {
        let mut s = PadSetup::new();
        s.step(-1);
        assert_eq!(s.at, FACTORY_ROW);
        assert!(s.at < s.top + SHOWN && s.at >= s.top);
        s.step(1);
        assert_eq!((s.at, s.top), (0, 0));
    }
}
