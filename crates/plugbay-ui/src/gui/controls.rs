use super::pages::line;
use super::*;
use iced::widget::column;
use plugbay_core::{AudioCodec, EarbudSide, TapAction, TapBinding, TapGesture};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct TapChoice(TapAction);
impl std::fmt::Display for TapChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self.0 {
            TapAction::Disabled => "Выключено",
            TapAction::PlayPause => "Пауза / воспроизведение",
            TapAction::VoiceAssistant => "Голосовой помощник",
            TapAction::PreviousTrack => "Предыдущий трек",
            TapAction::NextTrack => "Следующий трек",
            TapAction::GameMode => "Игровой режим",
        })
    }
}

impl App {
    pub(super) fn audio_controls(&self, p: Palette, d: &DeviceState) -> View {
        let mut content = column![].spacing(14).width(Fill);
        if d.capabilities.low_latency {
            let busy = self
                .pending
                .blocks(&Action::Request(d.id.clone(), Command::ReadLatency));
            content = content.push(line(
                p,
                "Игровой режим",
                "Сниженная задержка",
                control(
                    p,
                    if d.latency == Some(true) {
                        "Включён"
                    } else {
                        "Выключен"
                    },
                    d.latency == Some(true),
                    (!busy && d.latency.is_some())
                        .then(|| cmd(d, Command::Latency(d.latency != Some(true)))),
                ),
            ));
        }
        if d.capabilities.codec {
            let mut section = column![bold("Кодек наушников", 13, p.text)].spacing(8);
            if let Some(info) = &d.codec {
                let busy = self
                    .pending
                    .blocks(&Action::Request(d.id.clone(), Command::ReadCodec));
                section = section.push(segments(
                    p,
                    [
                        ("LHDC V5", AudioCodec::LhdcV5),
                        ("AAC", AudioCodec::Aac),
                        ("SBC", AudioCodec::Sbc),
                    ]
                    .into_iter()
                    .filter(|(_, codec)| info.available.contains(codec))
                    .map(|(title, codec)| {
                        (title, codec == info.current, cmd(d, Command::Codec(codec)))
                    })
                    .collect(),
                    busy,
                ));
                section = section.push(txt("Смена кодека может переподключить наушники. Для потока LHDC V5 нужна поддержка аудиосистемы.", 11, p.muted));
                #[cfg(target_os = "macos")]
                if !self.demo {
                    use crate::macos::audio::{DriverStatus, driver_status};
                    let status = driver_status();
                    if let Some(help) = status.help() {
                        section = section.push(txt(help, 11, p.muted));
                        if status == DriverStatus::Missing {
                            section = section.push(
                                button(txt("Скопировать команду установки драйвера", 11, p.text))
                                    .on_press(Message::CopyAudioDriverCommand),
                            );
                        }
                    }
                }
            } else {
                section = section.push(txt(
                    "Кодек ещё не прочитан. Обновите данные устройства.",
                    12,
                    p.muted,
                ));
            }
            content = content.push(section);
        }
        if let Some(bindings) = &d.tap_bindings {
            let busy = self
                .pending
                .blocks(&Action::Request(d.id.clone(), Command::ReadTapBindings));
            let mut taps = column![bold("Жесты наушников", 13, p.text)].spacing(8);
            for &binding in bindings {
                let title = format!(
                    "{} · {} тап",
                    if binding.side == EarbudSide::Left {
                        "L"
                    } else {
                        "R"
                    },
                    if binding.gesture == TapGesture::Double {
                        "Двойной"
                    } else {
                        "Тройной"
                    }
                );
                let choice: View = if busy {
                    txt("Применяем…", 12, p.muted)
                } else {
                    let id = d.id.clone();
                    iced::widget::pick_list(
                        d.model
                            .tap_actions(binding.gesture)
                            .iter()
                            .copied()
                            .map(TapChoice)
                            .collect::<Vec<_>>(),
                        Some(TapChoice(binding.action)),
                        move |choice| {
                            Message::Do(Action::Request(
                                id.clone(),
                                Command::TapBinding(TapBinding {
                                    action: choice.0,
                                    ..binding
                                }),
                            ))
                        },
                    )
                    .text_size(12)
                    .width(Fill)
                    .into()
                };
                taps = taps.push(column![txt(title, 12, p.secondary), choice].spacing(4));
            }
            content = content.push(taps);
        }
        content.into()
    }
}
