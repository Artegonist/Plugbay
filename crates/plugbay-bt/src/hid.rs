//! Read-only HeadsetControl bridge. USB discovery is independent of the Bluetooth adapters.
use crate::{DeviceDriver, DeviceId, Transport};
use plugbay_core::{BatteryInfo, Command, DeviceCapabilities, Report};
use serde_json::Value;
use std::{
    env,
    io::{ErrorKind, Read, Result},
    path::PathBuf,
    process::{Command as Process, Stdio},
    sync::mpsc,
    thread,
    time::Duration,
};

fn executable() -> Option<PathBuf> {
    let path = env::var_os("PATH").unwrap_or_default();
    env::split_paths(&path)
        .chain([
            PathBuf::from("/opt/homebrew/bin"),
            PathBuf::from("/usr/local/bin"),
            PathBuf::from("/usr/bin"),
        ])
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join("headsetcontrol"))
        .find(|p| p.is_file())
}

struct Headset {
    id: DeviceId,
    name: String,
    level: Option<u8>,
}
fn parse(raw: &[u8]) -> Result<Vec<Headset>> {
    let result: Value = serde_json::from_slice(raw).map_err(|_| ErrorKind::InvalidData)?;
    let list = result["devices"].as_array().ok_or(ErrorKind::InvalidData)?;
    let hex = |field: &Value| {
        let text = field.as_str()?.strip_prefix("0x")?;
        u16::from_str_radix(text, 16).ok().filter(|&n| n != 0)
    };
    Ok(list
        .iter()
        .filter_map(|d| {
            let (vendor, product) = (hex(&d["id_vendor"])?, hex(&d["id_product"])?);
            if !d["capabilities"]
                .as_array()?
                .iter()
                .any(|c| c == "CAP_BATTERY_STATUS")
            {
                return None;
            }
            let battery = &d["battery"];
            let level = match battery["status"].as_str() {
                Some("BATTERY_AVAILABLE" | "BATTERY_CHARGING") => battery["level"]
                    .as_u64()
                    .filter(|&n| n <= 100)
                    .map(|n| n as u8),
                _ => None,
            };
            let name = d["device"].as_str()?.trim();
            if name.is_empty() {
                return None;
            }
            Some(Headset {
                id: DeviceId(format!("usb:{vendor:04x}:{product:04x}")),
                name: name.to_owned(),
                level,
            })
        })
        .collect())
}

fn query(mut cmd: Process, id: Option<&DeviceId>) -> Result<Vec<Headset>> {
    cmd.args(["-b", "-o", "json"]);
    if let Some(id) = id {
        let selector = id.0.strip_prefix("usb:").ok_or(ErrorKind::InvalidInput)?;
        cmd.args(["-d", selector]);
    }
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let stdout = child.stdout.take().expect("piped stdout");
    let (tx, rx) = mpsc::sync_channel(1);
    // Drain stdout concurrently: waiting for exit with a full pipe can deadlock.
    thread::spawn(move || {
        let mut raw = Vec::new();
        let result = stdout.take(1024 * 1024).read_to_end(&mut raw).map(|_| raw);
        let _ = tx.send(result);
    });
    let start = std::time::Instant::now();
    let timeout = Duration::from_secs(5);
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if start.elapsed() >= timeout {
            let _ = child.kill();
            let _ = child.wait();
            return Err(ErrorKind::TimedOut.into());
        }
        thread::sleep(Duration::from_millis(15));
    };
    let raw = rx
        .recv_timeout(timeout.saturating_sub(start.elapsed()))
        .map_err(|_| ErrorKind::TimedOut)??;
    let devices = parse(&raw)?;
    if !status.success() && !devices.is_empty() && devices.iter().all(|d| d.level.is_none()) {
        return Err(ErrorKind::NotConnected.into());
    }
    Ok(devices)
}

pub fn scan() -> Result<Vec<(DeviceId, String)>> {
    let Some(path) = executable() else {
        return Ok(vec![]);
    };
    Ok(query(Process::new(path), None)?
        .into_iter()
        .map(|d| (d.id, d.name))
        .collect())
}
pub struct Input(pub DeviceId);
impl Transport for Input {
    fn write(&mut self, _: &[u8]) -> Result<()> {
        Err(ErrorKind::Unsupported.into())
    }
    fn read(&mut self) -> Result<Vec<u8>> {
        let path = executable().ok_or(ErrorKind::NotFound)?;
        let devices = query(Process::new(path), Some(&self.0))?;
        let device = devices
            .into_iter()
            .find(|d| d.id == self.0)
            .ok_or(ErrorKind::NotFound)?;
        Ok(device.level.into_iter().collect())
    }
}
pub struct Battery;
impl DeviceDriver for Battery {
    fn capabilities(&self) -> DeviceCapabilities {
        DeviceCapabilities {
            battery: true,
            ..Default::default()
        }
    }
    fn execute(&mut self, link: &mut dyn Transport, op: Command) -> Result<Report> {
        if op != Command::Battery {
            return Err(ErrorKind::Unsupported.into());
        }
        let device = link.read()?.first().copied();
        Ok(Report::Battery(BatteryInfo {
            device,
            ..Default::default()
        }))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn missing_battery_is_not_an_empty_battery() {
        let json=br#"{ "devices":[
          {"device":"One", "id_vendor":"0x1038", "id_product":"0x12ad", "capabilities":["CAP_BATTERY_STATUS"], "battery":{"level":0,"status":"BATTERY_AVAILABLE"}},
          {"device":"Two", "id_vendor":"0x1038", "id_product":"0x12ae", "capabilities":["CAP_BATTERY_STATUS"], "battery":{"level":0,"status":"BATTERY_UNAVAILABLE"}},
          {"device":"Three", "id_vendor":"0x1038", "id_product":"0x12af", "capabilities":[]}
        ]}"#;
        let devices = parse(json).unwrap();
        assert_eq!(devices.len(), 2);
        assert_eq!(devices[0].id.0, "usb:1038:12ad");
        assert_eq!(devices[0].level, Some(0));
        assert_eq!(devices[1].level, None);
        assert!(parse(b"{}").is_err());
    }
    #[test]
    #[ignore = "requires HeadsetControl 4.x on PATH"]
    fn headsetcontrol_test_device() {
        let mut cmd = Process::new(executable().unwrap());
        cmd.arg("--test-device");
        let id = DeviceId("usb:f00b:a00c".into());
        let devices = query(cmd, Some(&id)).unwrap();
        assert_eq!(devices[0].id, id);
        assert_eq!(devices[0].level, Some(42));
    }
}
