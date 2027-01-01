//! The fixed cameras (the fork's, not the game's): views that stay the
//! same distance from the bike whatever its speed. The game's own follow
//! camera trails the bike through a filter, so at speed it falls back,
//! from 6 ft behind at a standstill to 30 ft at 90 mph. Here the eye is
//! carried by the bike: only the way it faces is eased, so the bike holds
//! its place in the picture, with the track ahead above it.
//!
//! Three are ready made; the fourth, My Camera, is the player's own, set
//! up in a paused race (`Setup` in lib.rs). Each player's view and My
//! Camera are kept in `cameras.ini` in the profile's folder.

use crate::ride::{ground, Followed};
use glam::Vec3;
use mm2_formats::trn::Terrain;
use mm2_physics::camera::View;
use std::fmt::Write as _;

/// The fixed cameras, in the camera button's order (after the Helmet Cam).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fixed {
    Close,
    Medium,
    Far,
    Mine,
}

impl Fixed {
    pub const ALL: [Fixed; 4] = [Fixed::Close, Fixed::Medium, Fixed::Far, Fixed::Mine];

    pub fn name(self) -> &'static str {
        match self {
            Fixed::Close => "Fixed Close",
            Fixed::Medium => "Fixed Medium",
            Fixed::Far => "Fixed Far",
            Fixed::Mine => "My Camera",
        }
    }

    /// The next one, or none after the last.
    pub fn next(self) -> Option<Fixed> {
        Fixed::ALL.get(self as usize + 1).copied()
    }

    /// Where a ready-made one is.
    pub fn place(self) -> Option<Place> {
        let (distance, height) = match self {
            Fixed::Close => (17.0, 20.0),
            Fixed::Medium => (26.0, 22.0),
            Fixed::Far => (42.0, 28.0),
            Fixed::Mine => return None,
        };
        Some(Place { distance, height, ..Place::default() })
    }
}

/// Where a fixed camera is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    /// From the bike, ft.
    pub distance: f32,
    /// How high it looks down from, degrees above the track's slope.
    pub height: f32,
    /// Round the bike from straight behind, degrees.
    pub side: f32,
    /// How far ahead of the bike it looks, ft.
    pub ahead: f32,
    /// Field of view, degrees.
    pub fov: f32,
}

impl Default for Place {
    fn default() -> Self {
        Place { distance: 26.0, height: 22.0, side: 0.0, ahead: 30.0, fov: 85.0 }
    }
}

impl Place {
    /// Kept to what shows the rider.
    pub fn kept(self) -> Place {
        let or = |v: f32, d: f32| if v.is_finite() { v } else { d };
        let d = Place::default();
        Place {
            distance: or(self.distance, d.distance).clamp(8.0, 90.0),
            height: or(self.height, d.height).clamp(4.0, 80.0),
            side: (or(self.side, d.side) + 180.0).rem_euclid(360.0) - 180.0,
            ahead: or(self.ahead, d.ahead).clamp(0.0, 80.0),
            fov: or(self.fov, d.fov).clamp(40.0, 109.0),
        }
    }
}

/// A fixed camera following a bike.
#[derive(Debug, Clone, Copy)]
pub struct FixedCam {
    /// The one on, if any.
    pub on: Option<Fixed>,
    /// My Camera's place.
    pub mine: Place,
    /// Once it has seen the bike: where it faces, rad, eased.
    state: Option<State>,
}

#[derive(Debug, Clone, Copy)]
struct State {
    heading: f32,
    /// The slope of the track under the view, rad.
    slope: f32,
    /// The bike's height, a little smoothed.
    y: f32,
    /// How much higher it stands to see over the ground, rad.
    over: f32,
    /// In a crash the look leans toward the thrown rider, ft.
    thrown: Vec3,
}

/// The share of the way an ease of `rate` s goes in `dt`.
fn share(dt: f32, rate: f32) -> f32 {
    1.0 - (-dt.max(0.0) / rate).exp()
}

impl FixedCam {
    /// How fast it comes round behind the bike, s.
    const TURN: f32 = 0.22;
    /// How fast it takes up the track's slope, s.
    const SLOPE: f32 = 0.5;
    /// Bumps are smoothed this long, s, and by no more than this, ft.
    const BUMPS: f32 = 0.12;
    const BUMPS_MOST: f32 = 1.5;
    /// The ground is kept this far under the eye and the line to the bike.
    const CLEAR: f32 = 3.0;
    /// The rider is at most this far under the middle of the picture, rad.
    const RIDER_LOWEST: f32 = 0.23;

    pub fn new() -> Self {
        FixedCam { on: None, mine: Place::default(), state: None }
    }

    pub fn place(&self) -> Place {
        self.on.and_then(Fixed::place).unwrap_or(self.mine)
    }

    /// The same camera, to be placed afresh behind a bike.
    pub fn restart(&self) -> Self {
        FixedCam { state: None, ..*self }
    }

    /// The eye and the point looked at, with the bike heading `heading`.
    pub fn follow(&mut self, bike: &Followed, heading: Vec3, head: Vec3, terrain: &Terrain, dt: f32) -> (Vec3, Vec3) {
        let place = self.place();
        let at = bike.position;
        let want = if heading.x == 0.0 && heading.z == 0.0 { bike.forward } else { heading };
        let want = want.x.atan2(want.z);
        // The slope from where the eye is to well up the track, which in
        // the air is the landing's.
        let slope_along = |h: f32| {
            let way = Vec3::new(h.sin(), 0.0, h.cos());
            let (back, on) = (at - way * 25.0, at + way * 50.0);
            let rise = ground(terrain, on.x, on.z) - ground(terrain, back.x, back.z);
            (rise / 75.0).atan().clamp(-0.5, 0.5) * 0.7
        };
        let fresh = self.state.is_none();
        let mut s = self.state.unwrap_or(State {
            heading: want,
            slope: slope_along(want),
            y: at.y,
            over: 0.0,
            thrown: Vec3::ZERO,
        });
        // A bike that is down tumbles every way: the view stays facing the
        // way it was.
        if !bike.crashed {
            let pi = std::f32::consts::PI;
            let turn = (want - s.heading + pi).rem_euclid(2.0 * pi) - pi;
            s.heading += turn * share(dt, Self::TURN);
        }
        s.slope += (slope_along(s.heading) - s.slope) * share(dt, Self::SLOPE);
        s.y += (at.y - s.y) * share(dt, Self::BUMPS);
        s.y = s.y.clamp(at.y - Self::BUMPS_MOST, at.y + Self::BUMPS_MOST);
        let thrown = if bike.crashed { (head - at) * 0.4 } else { Vec3::ZERO };
        s.thrown += (thrown - s.thrown) * share(dt, 0.25);

        let middle = Vec3::new(at.x, s.y, at.z);
        let (height, side) = (place.height.to_radians(), place.side.to_radians());
        // The slope is the track's ahead: seen from the front it is the
        // other way up, from the side level.
        let slope = s.slope * side.cos();
        let round = s.heading + side;
        let back = Vec3::new(-round.sin(), 0.0, -round.cos());
        let eye_at = |over: f32| {
            let up = (height - slope + over).clamp(0.03, 1.45);
            middle + (back * up.cos() + Vec3::Y * up.sin()) * place.distance
        };
        // Up over a bank or a lip between it and the bike, keeping its
        // distance.
        let clear = |eye: Vec3| {
            [(1.0, 1.0), (0.75, 0.7), (0.5, 0.35)].into_iter().all(|(t, k)| {
                let p = middle + (eye - middle) * t;
                p.y >= ground(terrain, p.x, p.z) + Self::CLEAR * k
            })
        };
        let mut over = 0.0f32;
        while over < 1.3 && !clear(eye_at(over)) {
            over += 0.04;
        }
        s.over = if fresh { over } else { s.over + (over - s.over) * share(dt, if over > s.over { 0.12 } else { 0.6 }) };
        let mut eye = eye_at(s.over);
        eye.y = eye.y.max(ground(terrain, eye.x, eye.z) + 1.5);

        // Ahead up the track from behind the bike, at the bike from its
        // side or front.
        let ahead = place.ahead * side.cos().max(0.0);
        let way = Vec3::new(s.heading.sin(), s.slope.tan(), s.heading.cos());
        let mut target = middle + way * ahead + Vec3::Y * 3.0 + s.thrown;
        // Raised over a bank it sees the bike from high up: the look comes
        // down with it, so the rider never leaves the bottom of the picture.
        let level = |p: Vec3| Vec3::new(p.x - eye.x, 0.0, p.z - eye.z).length().max(0.5);
        let down = |p: Vec3| ((eye.y - p.y) / level(p)).atan();
        let lowest = down(middle + Vec3::Y * 3.0) - Self::RIDER_LOWEST;
        if down(target) < lowest {
            target.y = eye.y - lowest.tan() * level(target);
        }
        self.state = Some(s);
        (eye, target)
    }
}

/// One player's cameras, kept between races.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Kept {
    pub view: Pick,
    pub mine: Place,
}

impl Default for Kept {
    fn default() -> Self {
        Kept { view: Pick::Game(View::Chase), mine: Place::default() }
    }
}

/// A view of the camera button's round.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pick {
    Game(View),
    Helmet,
    Fixed(Fixed),
}

impl Pick {
    fn all() -> impl Iterator<Item = Pick> {
        let game = View::ALL.into_iter().map(Pick::Game);
        game.chain([Pick::Helmet]).chain(Fixed::ALL.into_iter().map(Pick::Fixed))
    }

    pub fn name(self) -> &'static str {
        match self {
            Pick::Game(v) => v.name(),
            Pick::Helmet => crate::ride::HELMET_CAM,
            Pick::Fixed(f) => f.name(),
        }
    }
}

/// `cameras.ini`: every player's cameras, the first being the profile's.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Cameras(pub [Kept; crate::split::MOST]);

impl Cameras {
    pub const FILE: &'static str = "cameras.ini";

    pub fn parse(text: &str) -> Cameras {
        let mut all = Cameras::default();
        let mut player = None;
        for line in text.lines().map(str::trim) {
            if let Some(s) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                let n = s.strip_prefix("Player").and_then(|n| n.parse::<usize>().ok());
                player = n.and_then(|n| n.checked_sub(1)).filter(|&n| n < all.0.len());
                continue;
            }
            let (Some(p), Some((k, v))) = (player, line.split_once('=')) else { continue };
            let (k, v) = (k.trim(), v.trim());
            let kept = &mut all.0[p];
            if k == "View" {
                if let Some(pick) = Pick::all().find(|p| p.name() == v) {
                    kept.view = pick;
                }
                continue;
            }
            let Ok(v) = v.parse::<f32>() else { continue };
            match k {
                "Distance" => kept.mine.distance = v,
                "Height" => kept.mine.height = v,
                "Side" => kept.mine.side = v,
                "Ahead" => kept.mine.ahead = v,
                "FieldOfView" => kept.mine.fov = v,
                _ => {}
            }
        }
        for k in &mut all.0 {
            k.mine = k.mine.kept();
        }
        all
    }

    pub fn text(&self) -> String {
        let mut out = String::new();
        for (i, k) in self.0.iter().enumerate() {
            let m = k.mine;
            let _ = write!(
                out,
                "[Player{}]\r\nView={}\r\nDistance={:.2}\r\nHeight={:.2}\r\nSide={:.2}\r\nAhead={:.2}\r\nFieldOfView={:.2}\r\n\r\n",
                i + 1,
                k.view.name(),
                m.distance,
                m.height,
                m.side,
                m.ahead,
                m.fov
            );
        }
        out
    }
}

/// What a player holds while setting up their camera, each −1 to 1.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Nudge {
    /// Nearer (−) or further.
    pub distance: f32,
    pub height: f32,
    pub side: f32,
    /// The look nearer (−) or further up the track.
    pub ahead: f32,
}

impl Nudge {
    /// `place` moved by what is held for `dt` s.
    pub fn apply(self, place: Place, dt: f32) -> Place {
        Place {
            distance: place.distance * (1.0 + self.distance * dt * 0.9),
            height: place.height + self.height * dt * 30.0,
            side: place.side + self.side * dt * 60.0,
            ahead: place.ahead + self.ahead * dt * 25.0,
            ..place
        }
        .kept()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ride::{CamKeys, Chase};

    fn land(height: impl Fn(usize, usize) -> f32) -> Terrain {
        let size = 33;
        Terrain {
            size,
            heights: (0..size * size).map(|i| height(i % size, i / size)).collect(),
            normals: vec![[0, 127, 0]; size * size],
            surfaces: vec![0; size * size],
            scale: 50.0,
            kind: 1,
            textures: Vec::new(),
            tiles: Vec::new(),
        }
    }

    fn bike(at: Vec3, v: Vec3) -> Followed {
        let way = v.normalize_or(Vec3::Z);
        Followed {
            position: at,
            forward: way,
            nose: way,
            up: Vec3::Y,
            velocity: v,
            speed: v.length(),
            turn_rate: Some(0.0),
            ..Default::default()
        }
    }

    fn on(f: Fixed) -> Chase {
        let mut c = Chase::new(Vec3::ZERO, Vec3::Z);
        c.set_pick(Pick::Fixed(f));
        c
    }

    const DT: f32 = 1.0 / 60.0;

    #[test]
    fn the_distance_is_the_same_at_any_speed() {
        let land = land(|_, _| 0.0);
        for f in Fixed::ALL {
            let mut c = on(f);
            let mut at = Vec3::new(800.0, 0.0, 100.0);
            let mut speed = 0.0f32;
            let want = c.fixed.place().distance;
            for _ in 0..600 {
                speed = (speed + 40.0 * DT).min(150.0);
                at.z += speed * DT;
                let b = bike(at, Vec3::Z * speed);
                let (eye, target) = c.follow(&b, CamKeys::default(), &land, DT);
                assert!((eye.distance(at) - want).abs() < 0.01, "{f:?} at {speed}: {}", eye.distance(at));
                assert!(target.z > at.z, "looks up the track");
            }
        }
        // The game's Chase Cam, for comparison, falls far back.
        let mut c = Chase::new(Vec3::new(800.0, 0.0, 100.0), Vec3::Z);
        let mut at = Vec3::new(800.0, 0.0, 100.0);
        let mut eye = Vec3::ZERO;
        for _ in 0..300 {
            at.z += 150.0 * DT;
            eye = c.follow(&bike(at, Vec3::Z * 150.0), CamKeys::default(), &land, DT).0;
        }
        assert!(eye.distance(at) > 30.0);
    }

    #[test]
    fn jumps_and_turns_keep_the_distance() {
        let land = land(|_, _| 0.0);
        let mut c = on(Fixed::Medium);
        let mut at = Vec3::new(800.0, 0.0, 800.0);
        for i in 0..600 {
            let t = i as f32 * DT;
            let v = Vec3::new((t * 1.2).sin() * 80.0, (t * 3.0).cos() * 45.0, (t * 1.2).cos() * 80.0);
            at += v * DT;
            at.y = at.y.max(0.0);
            let (eye, _) = c.follow(&bike(at, v), CamKeys::default(), &land, DT);
            assert!((eye.distance(at) - 26.0).abs() < 1.6, "{}", eye.distance(at));
        }
    }

    #[test]
    fn a_bank_behind_lifts_it_over() {
        // A wall 60 ft high right behind the bike.
        let land = land(|_, z| if z < 10 { 60.0 } else { 0.0 });
        let at = Vec3::new(800.0, 0.0, 510.0);
        let mut c = on(Fixed::Far);
        let mut eye = Vec3::ZERO;
        for _ in 0..120 {
            eye = c.follow(&bike(at, Vec3::Z * 20.0), CamKeys::default(), &land, DT).0;
        }
        assert!(eye.y > ground(&land, eye.x, eye.z) + 1.4, "{eye}");
        // And the rider stays in the picture from up there, however far
        // ahead it is set to look.
        c.set_pick(Pick::Fixed(Fixed::Mine));
        c.fixed.mine = Place { height: 75.0, ahead: 80.0, ..Place::default() };
        let (eye, target) = c.follow(&bike(at, Vec3::Z * 20.0), CamKeys::default(), &land, DT);
        let (look, rider) = (target - eye, at + Vec3::Y * 3.0 - eye);
        assert!(look.angle_between(rider).to_degrees() < 14.0, "{}", look.angle_between(rider).to_degrees());
    }

    #[test]
    fn it_stays_put_through_a_crash_and_the_held_views_come_back_to_it() {
        let land = land(|_, _| 0.0);
        let at = Vec3::new(800.0, 0.0, 800.0);
        let mut c = on(Fixed::Close);
        let mut b = bike(at, Vec3::Z * 50.0);
        let (before, _) = c.follow(&b, CamKeys::default(), &land, DT);
        b.crashed = true;
        b.velocity = Vec3::new(-30.0, 0.0, -20.0);
        for _ in 0..60 {
            let (eye, _) = c.follow(&b, CamKeys::default(), &land, DT);
            assert!(eye.distance(before) < 0.01);
        }
        let b = bike(at, Vec3::Z * 50.0);
        let back = CamKeys { reverse: true, ..Default::default() };
        let mut eye = Vec3::ZERO;
        for _ in 0..60 {
            eye = c.follow(&b, back, &land, DT).0;
        }
        assert!(eye.z > at.z, "the Reverse Cam looks back: {eye}");
        for _ in 0..120 {
            eye = c.follow(&b, CamKeys::default(), &land, DT).0;
        }
        assert!(eye.distance(before) < 0.1, "{eye} {before}");
    }

    #[test]
    fn the_camera_button_goes_round_all_of_them() {
        let mut c = Chase::new(Vec3::ZERO, Vec3::Z);
        let names: Vec<_> = (0..10).map(|_| c.next_view()).collect();
        assert_eq!(names[4..], ["Helmet Cam", "Fixed Close", "Fixed Medium", "Fixed Far", "My Camera", "Chase Cam"]);
        // F1 in and out comes back to the fixed one.
        c.set_pick(Pick::Fixed(Fixed::Far));
        assert_eq!(c.toggle_helmet(), "Helmet Cam");
        assert_eq!(c.toggle_helmet(), "Fixed Far");
        // A restart keeps it.
        let c = c.restart(Vec3::ONE, Vec3::X);
        assert_eq!(c.pick(), Pick::Fixed(Fixed::Far));
        assert!(!c.first_person());
    }

    #[test]
    fn the_file_goes_to_text_and_back() {
        let mut c = Cameras::default();
        c.0[0].view = Pick::Fixed(Fixed::Mine);
        c.0[0].mine = Place { distance: 33.5, height: 40.0, side: -20.0, ahead: 12.0, fov: 90.0 };
        c.0[3].view = Pick::Helmet;
        assert_eq!(Cameras::parse(&c.text()), c);
        // Nonsense is left out or kept to what shows the rider.
        let c = Cameras::parse("[Player1]\nView=Nothing\nDistance=NaN\nHeight=900\n[Player9]\nDistance=5\n");
        assert_eq!(c.0[0].view, Pick::Game(View::Chase));
        assert_eq!((c.0[0].mine.distance, c.0[0].mine.height), (26.0, 80.0));
        assert_eq!(c.0[1], Kept::default());
    }
}
