//! The lid pivots on its hinge; the buds clear the case before separating.
//! Replays first return to the seated pose instead of snapping to frame zero.
use super::*;
use glam::{Mat4, Vec3};
use iced::{Point, time::Instant};
use model::{Art, Pose};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Finish {
    #[default]
    Graphite,
    Ash,
    Orange,
    Glacier,
    Obsidian,
    Cloud,
}
impl Finish {
    fn color(self) -> [f32; 4] {
        match self {
            Self::Graphite => [0.22, 0.23, 0.25, 0.],
            Self::Ash => [0.77, 0.765, 0.735, 1.],
            Self::Orange => [0.99, 0.32, 0.13, 0.82],
            Self::Glacier => [0.68, 0.78, 0.84, 0.],
            Self::Obsidian => [0.17, 0.18, 0.21, 0.],
            Self::Cloud => [0.94, 0.93, 0.92, 0.],
        }
    }
}
#[derive(Clone, Copy, Debug)]
enum Motion {
    Open,
    Close,
    Replay,
    Color(Finish),
    Reset(f32),
}
struct Transition {
    id: DeviceId,
    start: Instant,
    duration: Duration,
    progress: f32,
    motion: Motion,
}

pub(super) struct Visuals {
    finishes: HashMap<DeviceId, Finish>,
    animation: Option<Transition>,
    pub enabled: bool,
    pub software: bool,
    pub drag: Option<Point>,
    pub angle: f32,
    #[cfg(feature = "capture")]
    pub capture_pose: Option<(f32, f32)>,
}
impl Default for Visuals {
    fn default() -> Self {
        Self {
            finishes: HashMap::new(),
            animation: None,
            enabled: true,
            software: false,
            drag: None,
            angle: 0.,
            #[cfg(feature = "capture")]
            capture_pose: None,
        }
    }
}
fn smooth(v: f32) -> f32 {
    let t = v.clamp(0., 1.);
    t * t * (3. - 2. * t)
}
fn shift(x: f32, y: f32, z: f32) -> Mat4 {
    Mat4::from_translation(Vec3::new(x, y, z))
}
fn rx(deg: f32) -> Mat4 {
    Mat4::from_rotation_x(deg.to_radians())
}
fn ry(deg: f32) -> Mat4 {
    Mat4::from_rotation_y(deg.to_radians())
}
fn rz(deg: f32) -> Mat4 {
    Mat4::from_rotation_z(deg.to_radians())
}
fn scale(mm: f32) -> Mat4 {
    Mat4::from_scale(Vec3::splat(2. / mm))
}

fn transforms(model: Art, phase: f32, angle: f32) -> [[f32; 16]; 4] {
    let orbit = ry(angle);
    let pose = match model {
        Art::Redmi => {
            let lid = smooth(phase / 0.4);
            let lift = smooth((phase - 0.32) / 0.58);
            let turn = smooth((phase - 0.64) / 0.36);
            let body = scale(77. + lift * 14.)
                * orbit
                * rx(-69. + turn * 1.5)
                * rz(-13.)
                * shift(0., 0., 3. - 14. * lift);
            let bud = |side: f32| {
                let yaw = if side > 0. { 135. } else { -38. };
                body * shift(
                    side * (14.6 + 1.8 * turn),
                    -11. * turn,
                    2. + 42. * lift + side * 6. * turn,
                ) * ry(-side * 13. * turn)
                    * rz(side * 76. * (1. - turn) + yaw * turn)
            };
            [
                body,
                body * shift(0., 11.6, 0.) * rx(-105. * lid) * shift(0., -11.6, 0.),
                bud(-1.),
                bud(1.),
            ]
        }
        Art::Freebuds => {
            let lid = smooth(phase / 0.45);
            let lift = smooth((phase - 0.34) / 0.66);
            let turn = smooth((phase - 0.62) / 0.38);
            let view = scale(81. + lift * 31.) * orbit * rx(-70.) * shift(0., 0., -1. - lift * 23.);
            let body = view * rz(-17.);
            let bud = |side: f32| {
                let mut from = Vec3::new(side * 4.21, -5.74, 8.82);
                from = rz(-17.).transform_point3(from);
                let center = from.lerp(Vec3::new(side * 13., -13.67, 8.82), turn);
                view * shift(center.x, center.y, center.z + 57. * lift)
                    * rz((-17. - side * 56.5) * (1. - turn) - side * 24.85 * turn)
                    * ry(side * 9.75 * turn)
                    * rx(-1. - 25.52 * turn)
            };
            [
                body,
                body * shift(0., 12.84, 4.65) * rx(-103. * lid),
                bud(-1.),
                bud(1.),
            ]
        }
        Art::Cmf => {
            let open = smooth(phase / 0.32) * (1. - smooth((phase - 0.67) / 0.33));
            let lift = smooth((phase - 0.31) / 0.29);
            let spread = smooth((phase - 0.53) / 0.47);
            let view = scale(77. + 15. * spread + 37. * open) * orbit;
            let case = view
                * shift(0., spread * 4. - open * 17., -15. * spread)
                * rx(-33. - 8. * open)
                * rz(-13. + 9. * open);
            let bud = |side: f32| {
                let (x, y) = if side < 0. { (-10., -5.) } else { (5., 10.) };
                let seated = Vec3::new(x, y, 3.5 + lift * 22.);
                let front = Vec3::new(side * 12.5, -29. + side * 3., 26.);
                let pos = seated.lerp(front, spread);
                case * shift(pos.x, pos.y, pos.z)
                    * rz(45. * (1. - spread) + (13. - side * 17.) * spread)
                    * rx(-90. + 36. * spread)
                    * rz(-side * 37. * spread)
            };
            [
                case,
                case * shift(0., 25.7, 0.) * rx(-102. * open),
                bud(-1.),
                bud(1.),
            ]
        }
        Art::Ear2 | Art::EarA | Art::Ear => {
            let t = smooth(phase);
            let bud = |side: f32| {
                scale(64.)
                    * orbit
                    * rx(-80.)
                    * shift(side * (11. + 6. * t), 0., 5. + side * 3. * t)
                    * ry(side * (6. + 14. * t))
                    * rz(side * (55. - 21. * t))
            };
            [Mat4::IDENTITY, Mat4::IDENTITY, bud(-1.), bud(1.)]
        }
        Art::Watch => {
            let view = scale(96.)
                * orbit
                * rz(-10.)
                * rx(-16.)
                * ry(-28. - (1. - smooth(phase)) * 35.)
                * shift(0., 0., 20.);
            [view; 4]
        }
        Art::Buds | Art::CmfPair | Art::Blade | Art::Clip | Art::Galaxy => {
            let t = smooth(phase);
            let (span, gap, z, turn) = match model {
                Art::Clip => (58., 14., -3., -22.),
                Art::Galaxy => (53., 13.5, 0., -23.),
                Art::Blade => (68., 16., 7., -24.),
                _ => (70., 15., 8., 29.),
            };
            let bud = |side: f32| {
                scale(span)
                    * orbit
                    * rx(-70.)
                    * shift(side * (gap - 3. + 3. * t), 0., z + side * 2. * t)
                    * ry(side * 10. * t)
                    * rz(side * (turn + 40. * (1. - t)))
            };
            [Mat4::IDENTITY, Mat4::IDENTITY, bud(-1.), bud(1.)]
        }
        Art::Neckband => {
            [scale(237.) * orbit * rx(-75.) * rz(-16. - 45. * (1. - smooth(phase))); 4]
        }
        Art::Sony | Art::Headset => {
            [scale(246.)
                * orbit
                * rx(-74.)
                * rz(-34. - (1. - smooth(phase)) * 48.)
                * shift(0., 0., 5.); 4]
        }
    };
    pose.map(|m| m.to_cols_array())
}

impl Visuals {
    pub fn clear_finishes(&mut self) {
        self.finishes.clear();
    }
    pub fn grab(&mut self, pos: Point) {
        if !self.software
            && !matches!(
                self.animation.as_ref().map(|t| t.motion),
                Some(Motion::Reset(_))
            )
        {
            self.drag = Some(pos);
        }
    }
    pub fn turn(&mut self, pos: Point) {
        if let Some(last) = self.drag {
            self.drag = Some(pos);
            self.angle = (self.angle + (pos.x - last.x) * 0.62).clamp(-95., 95.);
        }
    }
    pub fn stop(&mut self) {
        self.animation = None;
        self.drag = None;
        self.angle = 0.;
    }
    pub fn playing(&self) -> bool {
        self.animation.is_some()
    }
    pub fn live(&self) -> bool {
        self.enabled && !self.software
    }
    pub fn tick(&mut self, at: Instant) {
        if let Some(t) = &mut self.animation {
            t.progress =
                at.saturating_duration_since(t.start).as_secs_f32() / t.duration.as_secs_f32();
            if let Motion::Reset(from) = t.motion {
                self.angle = from * (1. - smooth(t.progress));
            }
            if t.progress >= 1. {
                self.animation = None;
            }
        }
    }
    fn start(&mut self, id: DeviceId, motion: Motion, ms: u64) {
        if self.live() {
            self.animation = Some(Transition {
                id,
                start: Instant::now(),
                duration: Duration::from_millis(ms),
                progress: 0.,
                motion,
            });
        }
    }
    pub fn connection(&mut self, id: DeviceId, open: bool) {
        self.stop();
        self.start(
            id,
            if open { Motion::Open } else { Motion::Close },
            if open { 800 } else { 570 },
        );
    }
    pub fn replay(&mut self, id: DeviceId) {
        if !self.playing() && self.drag.is_none() {
            self.start(id, Motion::Replay, 1280);
        }
    }
    pub fn reset(&mut self, id: DeviceId) {
        if !self.playing() {
            if self.live() {
                self.start(id, Motion::Reset(self.angle), 240);
            } else {
                self.angle = 0.;
            }
        }
    }
    pub fn choose(&mut self, id: DeviceId, next: Finish) {
        if self.playing() {
            return;
        }
        let previous = self
            .finishes
            .insert(id.clone(), next)
            .unwrap_or(match next {
                Finish::Glacier | Finish::Obsidian | Finish::Cloud => Finish::Glacier,
                _ => Finish::Graphite,
            });
        if previous != next {
            self.start(id, Motion::Color(previous), 240);
        }
    }
    pub fn finish(&self, d: &DeviceState) -> Finish {
        self.finishes
            .get(&d.id)
            .copied()
            .unwrap_or(if d.model == Model::RedmiBuds8Pro {
                Finish::Glacier
            } else {
                Finish::Graphite
            })
    }
    pub fn choices(&self, p: Palette, d: &DeviceState) -> View {
        let choices = if d.model == Model::RedmiBuds8Pro {
            [
                ("Голубой", Finish::Glacier),
                ("Чёрный", Finish::Obsidian),
                ("Белый", Finish::Cloud),
            ]
        } else {
            [
                ("Графит", Finish::Graphite),
                ("Пепельный", Finish::Ash),
                ("Оранжевый", Finish::Orange),
            ]
        };
        segments(
            p,
            choices
                .into_iter()
                .map(|(s, c)| (s, c == self.finish(d), Message::Finish(d.id.clone(), c)))
                .collect(),
            self.playing(),
        )
    }
    pub fn art(&self, d: &DeviceState, size: f32, interactive: bool) -> View {
        let mut phase = if connected(d) { 1. } else { 0. };
        let finish = self.finish(d);
        let mut strap = finish.color();
        let mut angle = if interactive { self.angle } else { 0. };
        if let Some(t) = self
            .animation
            .as_ref()
            .filter(|t| t.id == d.id && size > 100.)
        {
            let x = t.progress;
            match t.motion {
                Motion::Open => phase = x,
                Motion::Close => phase = 1. - x,
                Motion::Replay => {
                    phase = if x < 0.39 {
                        1. - x / 0.39
                    } else {
                        (x - 0.39) / 0.61
                    }
                }
                Motion::Color(old) => {
                    strap = std::array::from_fn(|i| {
                        old.color()[i] + (strap[i] - old.color()[i]) * smooth(x)
                    });
                    angle += 5. * (std::f32::consts::PI * x).sin();
                }
                Motion::Reset(_) => {}
            }
        }
        let model = Art::from(d.model);
        #[cfg(feature = "capture")]
        if let Some((frozen_phase, frozen_angle)) = self.capture_pose {
            phase = frozen_phase;
            angle = frozen_angle;
        }
        let pose = Pose {
            model,
            size,
            matrices: transforms(model, phase, angle),
            strap,
            finish,
            interactive: interactive && !self.software,
            software: self.software,
        };
        container(Element::new(pose))
            .center_x(Fill)
            .height(size)
            .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn drag_reset_and_reduced_motion() {
        let id = DeviceId("test".into());
        let mut v = Visuals::default();
        v.grab(Point::ORIGIN);
        v.turn(Point::new(400., 30.));
        assert_eq!(v.angle, 95.);
        v.drag = None;
        v.reset(id.clone());
        let start = v.animation.as_ref().unwrap().start;
        v.tick(start + Duration::from_millis(120));
        assert!((v.angle - 47.5).abs() < 0.01);
        v.tick(start + Duration::from_millis(241));
        assert_eq!(v.angle, 0.);
        v.enabled = false;
        v.angle = 65.;
        v.reset(id);
        assert!(!v.playing() && v.angle == 0.);
    }
    #[test]
    fn repeated_click_does_not_restart_or_enqueue_motion() {
        let id = DeviceId("test".into());
        let mut v = Visuals::default();
        v.replay(id.clone());
        let start = v.animation.as_ref().unwrap().start;
        v.tick(start + Duration::from_millis(500));
        for _ in 0..50 {
            v.replay(id.clone());
        }
        assert!(v.animation.as_ref().unwrap().progress > 0.38);
        v.tick(start + Duration::from_millis(1281));
        assert!(!v.playing());
        v.enabled = false;
        v.connection(id, true);
        assert!(!v.playing());
    }
}
