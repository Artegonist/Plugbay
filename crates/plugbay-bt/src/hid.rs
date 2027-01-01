//! Read-only HeadsetControl bridge. USB discovery is independent of the Bluetooth adapters.
use crate::{DeviceDriver, DeviceId, Transport};
use plugbay_core::{BatteryInfo, Command, DeviceCapabilities, Report};
use serde_json::Value;
use std::{
    env,
    io::{ErrorKind, Read, Result},
    os::{
        fd::OwnedFd,
        unix::{net::UnixStream, process::CommandExt},
    },
    path::PathBuf,
    process::{Command as Process, Stdio},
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

type Remaining<'a> = dyn Fn() -> Result<Duration> + 'a;
fn query(
    mut cmd: Process,
    id: Option<&DeviceId>,
    remaining: &Remaining<'_>,
) -> Result<Vec<Headset>> {
    cmd.args(["-b", "-o", "json"]);
    if let Some(id) = id {
        let selector = id.0.strip_prefix("usb:").ok_or(ErrorKind::InvalidInput)?;
        cmd.args(["-d", selector]);
    }
    let (status, raw) = output(cmd, Duration::from_secs(5), remaining)?;
    decode_output(status.success(), &raw)
}

fn decode_output(success: bool, raw: &[u8]) -> Result<Vec<Headset>> {
    let devices = parse(raw)?;
    if !success && devices.iter().all(|d| d.level.is_none()) {
        return Err(ErrorKind::NotConnected.into());
    }
    Ok(devices)
}

const MAX_OUTPUT: usize = 1024 * 1024;

fn output(
    cmd: Process,
    timeout: Duration,
    remaining: &Remaining<'_>,
) -> Result<(std::process::ExitStatus, Vec<u8>)> {
    output_limited(cmd, timeout, remaining, MAX_OUTPUT)
}

fn output_limited(
    mut cmd: Process,
    timeout: Duration,
    remaining: &Remaining<'_>,
    limit: usize,
) -> Result<(std::process::ExitStatus, Vec<u8>)> {
    // A descendant can inherit stdout after HeadsetControl exits. A nonblocking
    // socket keeps both the read deadline and the child on the radio worker.
    let timeout = timeout.min(remaining()?);
    let (mut reader, writer) = UnixStream::pair()?;
    reader.set_nonblocking(true)?;
    let mut child = cmd
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(OwnedFd::from(writer))
        .stderr(Stdio::null())
        .spawn()?;
    drop(cmd); // Close our copy of the writer before waiting for EOF.
    let start = std::time::Instant::now();
    let mut raw = Vec::new();
    let mut chunk = [0; 8192];
    let result = loop {
        if let Err(e) = remaining() {
            break Err(e);
        }
        if start.elapsed() >= timeout {
            break Err(ErrorKind::TimedOut.into());
        }
        match reader.read(&mut chunk) {
            Ok(0) => match child.try_wait() {
                Ok(Some(status)) => break Ok((status, raw)),
                Ok(None) => (),
                Err(error) => break Err(error),
            },
            Ok(n) => {
                if n > limit - raw.len() {
                    break Err(ErrorKind::InvalidData.into());
                }
                raw.extend_from_slice(&chunk[..n]);
                continue;
            }
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            Err(error) if error.kind() == ErrorKind::WouldBlock => (),
            Err(error) => break Err(error),
        }
        thread::sleep(Duration::from_millis(10).min(timeout.saturating_sub(start.elapsed())));
    };
    if result.is_err() {
        drop(reader);
        // The leader is still unreaped: its PID cannot have been reused for a
        // different group. Also stop helpers that inherited the writer.
        if let Ok(group) = i32::try_from(child.id())
            && group > 0
        {
            // SAFETY: this is the new process group created above, never our own.
            unsafe {
                libc::killpg(group, libc::SIGKILL);
            }
        }
        let _ = child.kill();
        if !matches!(child.try_wait(), Ok(Some(_))) {
            // Even SIGKILL need not wake a process stuck in kernel I/O immediately.
            thread::Builder::new()
                .name("plugbay-hid-reap".into())
                .spawn(move || child.wait())?;
        }
    }
    result
}

pub fn scan(remaining: &Remaining<'_>) -> Result<Vec<(DeviceId, String)>> {
    remaining()?;
    let Some(path) = executable() else {
        return Ok(vec![]);
    };
    Ok(query(Process::new(path), None, remaining)?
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
        self.read_with(&|| Ok(Duration::MAX))
    }
    fn read_with(&mut self, remaining: &Remaining<'_>) -> Result<Vec<u8>> {
        remaining()?;
        let path = executable().ok_or(ErrorKind::NotFound)?;
        let devices = query(Process::new(path), Some(&self.0), remaining)?;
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
    fn inherited_stdout_and_cancellation_cannot_hold_the_worker() {
        let mut parent = Process::new("/bin/sh");
        parent.args(["-c", "sleep 10 & exit 0"]);
        let error = output(parent, Duration::from_millis(100), &|| Ok(Duration::MAX)).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::TimedOut);
        let checks = std::cell::Cell::new(0);
        let mut child = Process::new("/bin/sleep");
        child.arg("10");
        let error = output(child, Duration::from_secs(5), &|| {
            checks.set(checks.get() + 1);
            if checks.get() > 2 {
                Err(ErrorKind::ConnectionAborted.into())
            } else {
                Ok(Duration::MAX)
            }
        })
        .unwrap_err();
        assert_eq!(error.kind(), ErrorKind::ConnectionAborted);
    }

    #[test]
    fn output_is_bounded_and_child_is_reaped_on_failure() {
        let mut sleeping = Process::new("/bin/sleep");
        sleeping.arg("10");
        assert_eq!(
            output(sleeping, Duration::from_millis(40), &|| Ok(Duration::MAX))
                .unwrap_err()
                .kind(),
            ErrorKind::TimedOut
        );
        // Exercise the exact byte boundary independently of BSD dd throughput
        // and socket-buffer scheduling on shared runners. Production stays 1 MiB.
        let payload = "x".repeat(64);
        let mut exact = Process::new("/usr/bin/printf");
        exact.arg(&payload);
        assert_eq!(
            output_limited(exact, Duration::from_secs(5), &|| Ok(Duration::MAX), 64)
                .unwrap()
                .1,
            payload.as_bytes()
        );
        let mut flood = Process::new("/usr/bin/printf");
        flood.arg(format!("{payload}x"));
        assert_eq!(
            output_limited(flood, Duration::from_secs(5), &|| Ok(Duration::MAX), 64)
                .unwrap_err()
                .kind(),
            ErrorKind::InvalidData
        );
        let mut valid = Process::new("/usr/bin/printf");
        valid.arg("done");
        assert_eq!(
            output(valid, Duration::from_secs(2), &|| Ok(Duration::MAX))
                .unwrap()
                .1,
            b"done"
        );
    }

    #[test]
    fn failed_empty_scan_is_not_success() {
        let raw = br#"{"devices":[]}"#;
        assert!(matches!(decode_output(false,raw), Err(e) if e.kind() == ErrorKind::NotConnected));
        assert!(decode_output(true, raw).unwrap().is_empty());
    }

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
        let devices = query(cmd, Some(&id), &|| Ok(Duration::MAX)).unwrap();
        assert_eq!(devices[0].id, id);
        assert_eq!(devices[0].level, Some(42));
    }
}
