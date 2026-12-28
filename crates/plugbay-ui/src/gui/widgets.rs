use super::*;
use iced::widget::column;
use iced::widget::{slider, svg, toggler};
use iced::{Border, Degrees, Shadow, Vector, gradient};

pub(super) fn txt(s: impl Into<String>, size: u16, ink: Color) -> View {
    typeface(s, size, ink, Weight::Normal, INTER)
}
pub(super) fn bold(s: impl Into<String>, size: u16, ink: Color) -> View {
    typeface(s, size, ink, Weight::Semibold, INTER)
}
pub(super) fn digits(s: impl Into<String>, size: u16, ink: Color) -> View {
    typeface(s, size, ink, Weight::Medium, MONO)
}
fn typeface(
    s: impl Into<String>,
    size: u16,
    ink: Color,
    weight: Weight,
    family: &'static str,
) -> View {
    text(s.into())
        .size(f32::from(size))
        .font(Font {
            weight,
            ..Font::with_name(family)
        })
        .color(ink)
        .into()
}
pub(super) fn fade(c: Color, a: f32) -> Color {
    Color { a, ..c }
}
pub(super) fn border(c: Color, r: f32) -> Border {
    Border {
        color: c,
        width: 1.,
        radius: r.into(),
    }
}
pub(super) fn glyph(bytes: &'static [u8], size: f32, color: Color) -> View {
    svg(svg::Handle::from_memory(bytes))
        .width(size)
        .height(size)
        .style(move |_, _| svg::Style { color: Some(color) })
        .into()
}
pub(super) fn panel(
    p: Palette,
    content: impl Into<View>,
) -> container::Container<'static, Message> {
    container(content)
        .padding(20)
        .width(Fill)
        .style(move |_| container::Style {
            background: Some(p.surface.into()),
            border: border(p.border, 16.),
            shadow: Shadow {
                color: fade(Color::BLACK, 0.045),
                offset: Vector::new(0., 3.),
                blur_radius: 10.,
            },
            ..Default::default()
        })
}
pub(super) fn hero(p: Palette, content: impl Into<View>) -> container::Container<'static, Message> {
    let gradient = gradient::Linear::new(Degrees(110.))
        .add_stop(0., p.hero)
        .add_stop(0.55, p.surface);
    container(content)
        .width(Fill)
        .padding(20)
        .style(move |_| container::Style {
            background: Some(gradient.into()),
            border: border(p.border, 20.),
            ..Default::default()
        })
}
pub(super) fn chip(
    content: impl Into<View>,
    bg: Color,
    radius: f32,
) -> container::Container<'static, Message> {
    container(content).style(move |_| container::Style {
        background: Some(bg.into()),
        border: border(Color::TRANSPARENT, radius),
        ..Default::default()
    })
}
pub(super) fn dot(color: Color, n: f32) -> View {
    chip(space(), color, n).width(n).height(n).into()
}
pub(super) fn tile(data: &'static [u8], color: Color) -> View {
    chip(glyph(data, 19., color), fade(color, 0.1), 10.)
        .center(36)
        .into()
}
pub(super) fn press(
    p: Palette,
    child: impl Into<View>,
    bg: Color,
    message: Message,
) -> button::Button<'static, Message> {
    button(child)
        .padding([7, 13])
        .on_press(message)
        .style(move |_, status| {
            let hover = matches!(status, button::Status::Hovered | button::Status::Pressed);
            let base = if bg == p.primary {
                if hover { bg.scale_alpha(0.85) } else { bg }
            } else if hover {
                p.track.scale_alpha(0.48)
            } else {
                bg
            };
            button::Style {
                background: Some(base.into()),
                text_color: p.text,
                border: border(
                    if hover {
                        fade(p.muted, 0.38)
                    } else if bg == p.action {
                        p.border
                    } else {
                        Color::TRANSPARENT
                    },
                    24.,
                ),
                ..Default::default()
            }
        })
}
pub(super) fn flat(p: Palette, child: impl Into<View>, message: Message) -> View {
    press(p, child, Color::TRANSPARENT, message)
        .padding(4)
        .into()
}
pub(super) fn pill(p: Palette, data: &'static [u8], title: &str, main: bool, msg: Message) -> View {
    let ink = if main { p.on_primary } else { p.text };
    press(
        p,
        row![glyph(data, 17., ink), bold(title, 13, ink)]
            .spacing(7)
            .align_y(Center),
        if main { p.primary } else { p.action },
        msg,
    )
    .padding([8, 14])
    .into()
}
pub(super) fn segments(p: Palette, options: Vec<(&str, bool, Message)>) -> View {
    let mut bar = row![].spacing(2);
    for (name, selected, msg) in options {
        let bg = if selected {
            p.selection
        } else {
            Color::TRANSPARENT
        };
        let child = container(bold(name, 12, if selected { p.text } else { p.secondary }))
            .center_x(Fill)
            .center_y(29);
        bar = bar.push(press(p, child, bg, msg).width(Fill).padding(0));
    }
    container(bar)
        .width(Fill)
        .padding(3)
        .style(move |_| container::Style {
            background: Some(p.well.into()),
            border: border(p.border, 20.),
            ..Default::default()
        })
        .into()
}
pub(super) fn anc(p: Palette, d: &DeviceState, short: bool) -> View {
    segments(
        p,
        [
            ("ANC", Noise::On),
            (
                if short {
                    "Прозр."
                } else {
                    "Прозрачность"
                },
                Noise::Transparency,
            ),
            ("Выкл", Noise::Off),
        ]
        .into_iter()
        .map(|(s, n)| (s, d.anc == Some(n), cmd(d, Command::Anc(n))))
        .collect(),
    )
}
pub(super) fn badge(p: Palette, d: &DeviceState) -> View {
    let (ink, label) = match d.connection {
        Connection::Connecting => (p.nearby, "Подключение…"),
        Connection::Connected => (p.online, "Подключены"),
        Connection::Nearby => (p.nearby, "Рядом"),
        Connection::Disconnected => (p.muted, "Отключены"),
    };
    chip(
        row![dot(ink, 6.), txt(label, 12, ink)]
            .align_y(Center)
            .spacing(5),
        fade(ink, 0.1),
        16.,
    )
    .padding([4, 9])
    .into()
}
pub(super) fn battery(p: Palette, label: &str, value: Option<u8>, n: usize, compact: bool) -> View {
    let mut bar = row![].spacing(if compact { 3 } else { 4 });
    let level = value.unwrap_or_default();
    let ink = if level <= 20 { p.low } else { p.highlight };
    for i in 0..n {
        let filled = i * 100 < n * usize::from(level);
        bar = bar.push(
            chip(space(), if filled { ink } else { p.track }, 5.)
                .height(if compact { 5 } else { 7 })
                .width(Fill),
        )
    }
    column![
        row![
            txt(label, if compact { 12 } else { 13 }, p.secondary),
            space().width(Fill),
            digits(percent(value), if compact { 13 } else { 20 }, p.text)
        ]
        .align_y(Center),
        bar
    ]
    .width(Fill)
    .spacing(8)
    .into()
}
pub(super) fn gauge(p: Palette, d: &DeviceState, index: usize) -> View {
    let b = &d.battery;
    let levels = [
        b.left.or(b.device).unwrap_or(0),
        b.right.unwrap_or(0),
        b.case.unwrap_or(0),
    ];
    let id = d.id.clone();
    slider(0..=100, levels[index], move |v| {
        Message::Do(Action::Level(id.clone(), index, v))
    })
    .style(move |theme, status| {
        let mut s = slider::default(theme, status).with_circular_handle(8.);
        s.rail.backgrounds = (p.highlight.into(), p.track.into());
        s.rail.width = 6.;
        s.rail.border = border(Color::TRANSPARENT, 4.);
        s.handle.background = p.text.into();
        s.handle.border_width = 0.;
        s
    })
    .into()
}
pub(super) fn toggle(p: Palette, on: bool, msg: Message) -> View {
    toggler(on)
        .on_toggle(move |_| msg.clone())
        .size(21)
        .style(move |theme, status| toggler::Style {
            background: if on { p.highlight } else { p.track }.into(),
            foreground: Color::WHITE.into(),
            ..toggler::default(theme, status)
        })
        .into()
}
