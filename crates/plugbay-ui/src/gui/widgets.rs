use super::*;
use iced::widget::{pick_list, slider, svg, toggler};
use iced::{Border, Shadow, Vector};

pub(super) fn txt(s: impl Into<String>, size: u16, ink: Color) -> View {
    typeface(s, size, ink, Weight::Normal, INTER)
}
pub(super) fn bold(s: impl Into<String>, size: u16, ink: Color) -> View {
    typeface(s, size, ink, Weight::Semibold, INTER)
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
        .width(Fill)
        .padding(16)
        .style(move |_| container::Style {
            background: Some(p.surface.into()),
            border: border(p.border, 14.),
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
        border: Border::default().rounded(radius),
        ..Default::default()
    })
}
pub(super) fn rule(p: Palette) -> View {
    chip(space(), p.border, 0.).width(Fill).height(1).into()
}
pub(super) fn dot(ink: Color, size: f32) -> View {
    chip(space(), ink, size).width(size).height(size).into()
}
pub(super) fn press(
    p: Palette,
    child: impl Into<View>,
    bg: Color,
    message: impl Into<Option<Message>>,
) -> button::Button<'static, Message> {
    button(child)
        .padding([8, 14])
        .on_press_maybe(message.into())
        .style(move |_, s| {
            let elevated = bg == p.action || bg == p.selection;
            let color = match s {
                button::Status::Hovered if bg == Color::TRANSPARENT => fade(p.text, 0.06),
                button::Status::Pressed if bg == Color::TRANSPARENT => fade(p.text, 0.12),
                button::Status::Pressed => bg.scale_alpha(0.67),
                button::Status::Hovered if bg == p.primary => bg.scale_alpha(0.88),
                button::Status::Hovered if elevated => p.hover,
                _ => bg,
            };
            button::Style {
                background: Some(color.into()),
                text_color: p.text,
                border: Border::default().rounded(7.),
                shadow: if elevated {
                    Shadow {
                        color: fade(Color::BLACK, 0.16),
                        offset: Vector::new(0., 1.),
                        blur_radius: 3.,
                    }
                } else {
                    Shadow::default()
                },
                ..Default::default()
            }
        })
}
pub(super) fn flat(p: Palette, child: impl Into<View>, msg: Message) -> View {
    press(p, child, Color::TRANSPARENT, msg).padding(6).into()
}
pub(super) fn control(p: Palette, s: &str, primary: bool, msg: impl Into<Option<Message>>) -> View {
    let msg = msg.into();
    let ink = if msg.is_none() {
        p.muted
    } else if primary {
        p.on_primary
    } else {
        p.text
    };
    press(
        p,
        bold(s, 13, ink),
        if primary && msg.is_some() {
            p.primary
        } else {
            p.action
        },
        msg,
    )
    .into()
}
pub(super) fn segments(p: Palette, options: Vec<(&str, bool, Message)>, busy: bool) -> View {
    let mut bar = row![].spacing(3);
    for (name, selected, msg) in options {
        let ink = if selected {
            p.on_primary
        } else if busy {
            p.muted
        } else {
            p.secondary
        };
        let child = container(if selected {
            bold(name, 12, ink)
        } else {
            txt(name, 12, ink)
        })
        .center_x(Fill)
        .padding([8, 2]);
        bar = bar.push(
            press(
                p,
                child,
                if selected {
                    p.primary
                } else {
                    Color::TRANSPARENT
                },
                (!selected && !busy).then_some(msg),
            )
            .width(Fill)
            .padding(0),
        );
    }
    chip(bar, p.well, 10.).padding(3).width(Fill).into()
}
pub(super) fn menu<T: Copy + Eq + std::fmt::Display + 'static>(
    p: Palette,
    options: &'static [T],
    selected: T,
    message: impl Fn(T) -> Message + 'static,
) -> View {
    pick_list(options, Some(selected), message)
        .width(Fill)
        .text_size(12)
        .padding([8, 10])
        .style(move |_, status| pick_list::Style {
            text_color: p.text,
            placeholder_color: p.muted,
            handle_color: p.secondary,
            background: if matches!(status, pick_list::Status::Hovered) {
                p.hover
            } else {
                p.surface
            }
            .into(),
            border: border(
                if matches!(status, pick_list::Status::Opened { .. }) {
                    p.accent
                } else {
                    p.border
                },
                7.,
            ),
        })
        .menu_style(move |_| iced::widget::overlay::menu::Style {
            text_color: p.text,
            selected_text_color: p.on_primary,
            background: p.surface.into(),
            selected_background: p.primary.into(),
            border: border(p.border, 7.),
            shadow: Shadow::default(),
        })
        .into()
}
pub(super) fn badge(p: Palette, d: &DeviceState) -> View {
    let (ink, label) = match d.connection {
        Connection::Connecting => (p.nearby, "Подключение…"),
        Connection::Connected => (p.highlight, "Подключены"),
        Connection::Nearby => (p.nearby, "Рядом"),
        Connection::Disconnected => (p.muted, "Отключены"),
    };
    row![dot(ink, 7.), txt(label, 13, p.secondary)]
        .spacing(7)
        .align_y(Center)
        .into()
}
pub(super) fn charge(p: Palette, level: Option<u8>) -> View {
    let n = level.unwrap_or(0);
    let c = if n <= 20 { p.low } else { p.highlight };
    let bar = chip(space(), c, 2.)
        .height(8)
        .width(22. * f32::from(n) / 100.);
    let body = container(bar)
        .padding(2)
        .width(26)
        .height(12)
        .style(move |_| container::Style::default().border(border(fade(p.secondary, 0.7), 4.)));
    row![
        row![
            body,
            chip(space(), fade(p.secondary, 0.7), 1.).height(5).width(2)
        ]
        .spacing(1)
        .align_y(Center),
        txt(percent(level), 13, p.text)
    ]
    .spacing(7)
    .align_y(Center)
    .into()
}
pub(super) fn gauge(p: Palette, d: &DeviceState, index: usize, value: Option<u8>) -> View {
    let id = d.id.clone();
    slider(0..=100, value.unwrap_or_default(), move |v| {
        Message::Preview(id.clone(), index, v)
    })
    .on_release(Message::CommitLevel)
    .style(slider_style(p))
    .into()
}
pub(super) fn anc_level(p: Palette, id: DeviceId, level: u8) -> View {
    slider(1..=20, level, move |v| Message::PreviewAnc(id.clone(), v))
        .on_release(Message::CommitAnc)
        .style(slider_style(p))
        .into()
}
fn slider_style(p: Palette) -> impl Fn(&IcedTheme, slider::Status) -> slider::Style {
    move |theme, status| {
        let mut s = slider::default(theme, status).with_circular_handle(8.);
        s.rail.backgrounds = (p.primary.into(), p.track.into());
        s.rail.width = 4.;
        s.rail.border = Border::default().rounded(2.);
        s.handle.background = Color::WHITE.into();
        s.handle.border_width = 0.8;
        s.handle.border_color = fade(Color::BLACK, 0.23);
        s
    }
}
pub(super) fn toggle(p: Palette, on: bool, msg: Message) -> View {
    toggler(on)
        .on_toggle(move |_| msg.clone())
        .size(20)
        .style(move |theme, status| toggler::Style {
            background: if on { p.primary } else { p.track }.into(),
            foreground: Color::WHITE.into(),
            ..toggler::default(theme, status)
        })
        .into()
}
