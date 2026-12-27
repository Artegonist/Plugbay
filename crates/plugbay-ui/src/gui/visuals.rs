//! One short transition at a time. No repaint timer while the UI is at rest.
use super::*;
use iced::{
    Rectangle,
    time::Instant,
    widget::{image, stack},
};
use std::collections::HashMap;

const TILE: u32 = 448;
const SIDE: u32 = 6;
const LAST: u32 = SIDE * SIDE - 1;
const CASE_MS: u64 = 1200;
const FADE_MS: u64 = 300;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Finish {
    #[default]
    Graphite,
    Ash,
    Orange,
}

struct Transition {
    id: DeviceId,
    start: Instant,
    duration: Duration,
    progress: f32,
    previous: Option<Finish>,
}

pub(super) struct Visuals {
    case: image::Handle,
    watches: [image::Handle; 3],
    pub textures: Vec<iced_runtime::image::Allocation>,
    finishes: HashMap<DeviceId, Finish>,
    transition: Option<Transition>,
    pub enabled: bool,
}

impl Default for Visuals {
    fn default() -> Self {
        Self {
            case: image::Handle::from_bytes(
                include_bytes!("../../assets/devices/freebuds-nebula.webp").as_slice(),
            ),
            watches: [
                include_bytes!("../../assets/devices/watch-graphite.webp").as_slice(),
                include_bytes!("../../assets/devices/watch-ash.webp").as_slice(),
                include_bytes!("../../assets/devices/watch-orange.webp").as_slice(),
            ]
            .map(image::Handle::from_bytes),
            textures: Vec::new(),
            finishes: HashMap::new(),
            transition: None,
            enabled: true,
        }
    }
}

impl Visuals {
    pub fn preload(&self) -> Task<Message> {
        Task::batch(
            std::iter::once(&self.case)
                .chain(&self.watches)
                .map(|handle| iced_runtime::image::allocate(handle.clone()).map(Message::Loaded)),
        )
    }

    pub fn stop(&mut self) {
        self.transition = None;
    }

    pub fn playing(&self) -> bool {
        self.transition.is_some()
    }

    pub fn tick(&mut self, at: Instant) {
        if let Some(t) = &mut self.transition {
            let elapsed = at.saturating_duration_since(t.start);
            if elapsed >= t.duration {
                self.stop();
            } else {
                t.progress = elapsed.as_secs_f32() / t.duration.as_secs_f32();
            }
        }
    }

    fn start(&mut self, id: DeviceId, ms: u64, previous: Option<Finish>) {
        self.transition = self.enabled.then(|| Transition {
            id,
            start: Instant::now(),
            duration: Duration::from_millis(ms),
            progress: 0.,
            previous,
        });
    }

    pub fn case_motion(&mut self, id: DeviceId) {
        self.start(id, CASE_MS, None);
    }

    pub fn choose(&mut self, id: DeviceId, next: Finish) {
        let previous = self.finishes.insert(id.clone(), next).unwrap_or_default();
        if previous != next {
            self.start(id, FADE_MS, Some(previous));
        }
    }

    fn finish(&self, d: &DeviceState) -> Finish {
        self.finishes.get(&d.id).copied().unwrap_or_default()
    }

    pub fn choices(&self, p: Palette, d: &DeviceState) -> View {
        let options = [
            ("Графит", Finish::Graphite),
            ("Пепельный", Finish::Ash),
            ("Оранжевый", Finish::Orange),
        ];
        segments(
            p,
            options
                .into_iter()
                .map(|(name, finish)| {
                    (
                        name,
                        finish == self.finish(d),
                        Message::Finish(d.id.clone(), finish),
                    )
                })
                .collect(),
        )
    }

    pub fn art(&self, d: &DeviceState, h: f32) -> View {
        let playing = self.transition.as_ref().filter(|t| t.id == d.id);
        let picture: View = match d.model {
            Model::HuaweiFreeBuds5i => {
                let progress = playing.map_or(1., |t| t.progress);
                let phase = if connected(d) {
                    progress
                } else {
                    1. - progress
                };
                let frame = (phase * LAST as f32).round() as u32;
                // Square bounds clip the adjacent tiles even in a wide container.
                image(self.case.clone())
                    .crop(Rectangle {
                        x: frame % SIDE * TILE,
                        y: frame / SIDE * TILE,
                        width: TILE,
                        height: TILE,
                    })
                    .width(h)
                    .height(h)
                    .into()
            }
            Model::CmfWatch2Pro => {
                let render = |finish: Finish| {
                    image(self.watches[finish as usize].clone())
                        .width(h)
                        .height(h)
                };
                let current = render(self.finish(d));
                if let Some(t) = playing
                    && let Some(old) = t.previous
                {
                    let a = t.progress * t.progress * (3. - 2. * t.progress);
                    stack![render(old).opacity(1. - a), current.opacity(a)].into()
                } else {
                    current.into()
                }
            }
            _ => iced::widget::svg(iced::widget::svg::Handle::from_memory(icon!("cmf")))
                .width(h * 1.35)
                .height(h)
                .into(),
        };
        container(picture).center_x(Fill).height(h).into()
    }
}
