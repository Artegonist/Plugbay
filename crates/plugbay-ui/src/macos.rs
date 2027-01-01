//! macOS process boundary: no Swift, CoreAudio or A2DP dependency enters other targets.
pub mod audio;
use plugbay_bt::Action;
use plugbay_core::{
    AudioCodec, Command, Connection, DeviceId, Form, NoiseControlMode, Snapshot, TapBinding,
};
use serde::Deserialize;
use std::{
    collections::VecDeque,
    io::{self, BufRead, BufReader, Read, Write},
    process::{Command as Process, Stdio},
    sync::{Arc, Condvar, Mutex},
};

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub request: u64,
    pub generation: u64,
    pub action: String,
    pub device: Option<String>,
    pub mode: Option<String>,
    pub enabled: Option<bool>,
    pub codec: Option<AudioCodec>,
    pub binding: Option<TapBinding>,
}
impl Request {
    pub fn action(&self, state: &Snapshot) -> Result<Action, String> {
        if self.action == "refresh" {
            return Ok(Action::Refresh);
        }
        if self.action == "scan" {
            return Ok(Action::Scan);
        }
        let device = state
            .devices
            .iter()
            .find(|d| Some(d.id.0.as_str()) == self.device.as_deref())
            .ok_or("Устройство уже недоступно")?;
        let id = DeviceId(device.id.0.clone());
        if self.action == "release" {
            return Ok(Action::Disconnect(id));
        }
        if self.action == "connect" {
            return Ok(Action::Connect(id));
        }
        if device.connection != Connection::Connected {
            return Err("Сначала подключите управление наушниками".into());
        }
        let command = match self.action.as_str() {
            "anc" => Command::Anc(match self.mode.as_deref() {
                Some("on") => NoiseControlMode::On,
                Some("off") => NoiseControlMode::Off,
                Some("transparency") => NoiseControlMode::Transparency,
                _ => return Err("Неизвестный режим ANC".into()),
            }),
            "game" => Command::Latency(self.enabled.ok_or("Не указан игровой режим")?),
            "codec" => {
                let codec = self.codec.ok_or("Не указан кодек")?;
                if !device
                    .codec
                    .as_ref()
                    .is_some_and(|info| info.available.contains(&codec))
                {
                    return Err("Наушники не подтвердили этот кодек".into());
                }
                Command::Codec(codec)
            }
            "tap" => {
                let binding = self.binding.ok_or("Не указан жест")?;
                if !device
                    .model
                    .tap_actions(binding.gesture)
                    .contains(&binding.action)
                {
                    return Err("Это действие недоступно для выбранного жеста".into());
                }
                Command::TapBinding(binding)
            }
            _ => return Err("Неизвестное действие Menu Bar".into()),
        };
        if !device.capabilities.supports(command) {
            return Err("Этот режим не поддерживается наушниками".into());
        }
        Ok(Action::Request(id, command))
    }
}

#[derive(Default)]
struct Outbox {
    snapshot: Option<String>,
    replies: VecDeque<String>,
    closed: bool,
}
pub struct MenuBar {
    output: Arc<(Mutex<Outbox>, Condvar)>,
}
impl MenuBar {
    pub fn start() -> io::Result<(Self, tokio::sync::mpsc::Receiver<Request>)> {
        let executable = std::env::current_exe()?;
        let bundled = executable
            .parent()
            .ok_or(io::ErrorKind::NotFound)?
            .join("../Helpers/PlugbayMenuBar.app/Contents/MacOS/PlugbayMenuBar");
        let binary = if bundled.is_file() {
            bundled
        } else {
            env!("PLUGBAY_MENUBAR_BIN").into()
        };
        let mut child = Process::new(binary)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()?;
        let mut stdin = child.stdin.take().ok_or(io::ErrorKind::BrokenPipe)?;
        let stdout = child.stdout.take().ok_or(io::ErrorKind::BrokenPipe)?;
        let output = Arc::new((Mutex::new(Outbox::default()), Condvar::new()));
        let writer = output.clone();
        std::thread::Builder::new()
            .name("plugbay-menu-writer".into())
            .spawn(move || {
                loop {
                    let (lock, changed) = &*writer;
                    let Ok(mut box_) = lock.lock() else { break };
                    while box_.snapshot.is_none() && box_.replies.is_empty() && !box_.closed {
                        let Ok(next) = changed.wait(box_) else { return };
                        box_ = next;
                    }
                    let closing = box_.closed;
                    let next = if closing {
                        "{\"type\":\"shutdown\"}".into()
                    } else {
                        box_.replies
                            .pop_front()
                            .or_else(|| box_.snapshot.take())
                            .unwrap_or_default()
                    };
                    drop(box_);
                    if writeln!(stdin, "{next}").is_err() || closing {
                        break;
                    }
                }
                drop(stdin); // EOF also requests a graceful audio handback if the parent exits.
                let _ = child.wait();
            })?;
        let (tx, rx) = tokio::sync::mpsc::channel(16);
        std::thread::Builder::new()
            .name("plugbay-menu-reader".into())
            .spawn(move || {
                let mut input = BufReader::new(stdout);
                loop {
                    let mut line = Vec::new();
                    match Read::by_ref(&mut input)
                        .take(4097)
                        .read_until(b'\n', &mut line)
                    {
                        Ok(0) | Err(_) => break,
                        Ok(_) if line.len() > 4096 || !line.ends_with(b"\n") => break,
                        Ok(_) => {
                            if let Ok(request) = serde_json::from_slice(&line)
                                && tx.blocking_send(request).is_err()
                            {
                                break;
                            }
                        }
                    }
                }
            })?;
        Ok((Self { output }, rx))
    }

    pub fn publish(&self, state: &Snapshot, demo: bool, generation: u64) {
        let devices: Vec<_> = state.devices.iter().filter(|d| !matches!(d.model.form(), Form::Watch)).map(|d| {
            let model = plugbay_core::DeviceModel::CATALOG.iter().find(|(_, model)| *model == d.model).map_or("unknown", |(key, _)| *key);
            serde_json::json!({"id":d.id,"model":model,"name":d.name,"connection":d.connection,"battery":d.battery,"anc":d.anc,"latency":d.latency,"codec":d.codec,"tap_bindings":d.tap_bindings,"capabilities":d.capabilities})
        }).collect();
        let next = serde_json::json!({"type":"snapshot","generation":generation,"demo":demo,"devices":devices,"error":state.error}).to_string();
        let (lock, changed) = &*self.output;
        if let Ok(mut box_) = lock.lock() {
            box_.snapshot = Some(next);
            changed.notify_one();
        }
    }
    pub fn reply(&self, request: u64, error: Option<String>) {
        let (lock, changed) = &*self.output;
        if let Ok(mut box_) = lock.lock()
            && box_.replies.len() < 16
        {
            box_.replies.push_back(
                serde_json::json!({"type":"result","request":request,"error":error}).to_string(),
            );
            changed.notify_one();
        }
    }
}
impl Drop for MenuBar {
    fn drop(&mut self) {
        let (lock, changed) = &*self.output;
        if let Ok(mut box_) = lock.lock() {
            box_.closed = true;
            changed.notify_one();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn menu_codec_and_taps_reach_the_same_typed_realme_session() {
        let manager = plugbay_bt::DeviceManager::new(true).unwrap();
        let parse = |extra: &str| {
            serde_json::from_str::<Request>(&format!("{{\"request\":1,\"generation\":0,\"device\":\"mock-realme-buds-air-8-pro\",{extra}}}")).unwrap()
        };
        assert!(matches!(
            parse(r#""action":"codec","codec":"lhdc_v5""#).action(&manager.snapshot),
            Ok(Action::Request(_, Command::Codec(AudioCodec::LhdcV5)))
        ));
        assert!(matches!(parse(r#""action":"tap","binding":{"side":"right","gesture":"triple","action":"game_mode"}"#).action(&manager.snapshot), Ok(Action::Request(_, Command::TapBinding(_)))));
        assert!(parse(r#""action":"tap","binding":{"side":"left","gesture":"double","action":"game_mode"}"#).action(&manager.snapshot).is_err());
    }
    #[test]
    fn menu_rejects_unknown_device_and_unsupported_modes() {
        let manager = plugbay_bt::DeviceManager::new(true).unwrap();
        let mut request = Request {
            request: 1,
            generation: 0,
            action: "anc".into(),
            device: Some("missing".into()),
            mode: Some("on".into()),
            enabled: None,
            codec: None,
            binding: None,
        };
        assert!(request.action(&manager.snapshot).is_err());
        request.device = Some("mock-freebuds".into());
        request.mode = Some("invalid".into());
        assert!(request.action(&manager.snapshot).is_err());
        request.mode = Some("transparency".into());
        assert!(matches!(
            request.action(&manager.snapshot),
            Ok(Action::Request(
                _,
                Command::Anc(NoiseControlMode::Transparency)
            ))
        ));
    }
}
