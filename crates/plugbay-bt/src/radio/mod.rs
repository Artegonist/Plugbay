use crate::{
    DeviceId, Model, Transport,
    adapter::{Found, Frames, RadioAdapter, Scan, identify as model},
};
use btleplug::{
    api::{
        Central, CentralState, CharPropFlags, Characteristic, Manager as _, Peripheral as _,
        ScanFilter, ValueNotification, WriteType,
    },
    platform::{Adapter, Manager, Peripheral},
};
use futures::{Stream, StreamExt};
use plugbay_protocols::{check, cmf_watch as w};
use std::{
    collections::HashMap,
    io::{self, ErrorKind, Result},
    pin::Pin,
    time::Duration,
};
use uuid::Uuid;

#[cfg(target_os = "macos")]
#[path = "macos.rs"]
mod classic;
#[cfg(target_os = "linux")]
#[path = "linux.rs"]
mod classic;
pub use classic::PLATFORM;

fn ble_error(error: btleplug::Error) -> io::Error {
    use btleplug::Error as BleError;
    let kind = match &error {
        BleError::PermissionDenied => ErrorKind::PermissionDenied,
        BleError::DeviceNotFound | BleError::InvalidBDAddr(_) => ErrorKind::NotFound,
        BleError::NotConnected => ErrorKind::NotConnected,
        BleError::TimedOut(_) => ErrorKind::TimedOut,
        BleError::UnexpectedCallback
        | BleError::UnexpectedCharacteristic
        | BleError::NoSuchCharacteristic
        | BleError::Uuid(_) => ErrorKind::InvalidData,
        BleError::NotSupported(_) => ErrorKind::Unsupported,
        BleError::RuntimeError(message) if message == "Device disconnected" => {
            ErrorKind::NotConnected
        }
        BleError::Other(source) => {
            if let Some(io) = source.downcast_ref::<io::Error>() {
                io.kind()
            } else {
                #[cfg(target_os = "linux")]
                {
                    classic::ble_error_kind(source.as_ref())
                }
                #[cfg(not(target_os = "linux"))]
                {
                    ErrorKind::Other
                }
            }
        }
        _ => ErrorKind::Other,
    };
    io::Error::new(kind, error)
}

fn wait<T>(seconds: u64, work: impl Future<Output = Result<T>>) -> Result<T> {
    tokio::runtime::Handle::try_current()
        .map_err(io::Error::other)?
        .block_on(async {
            tokio::time::timeout(Duration::from_secs(seconds), work)
                .await
                .map_err(|error| io::Error::new(ErrorKind::TimedOut, error))?
        })
}
// The cleanup has a separate deadline: dropping the future for a timed out
// start_scan does not stop discovery in the OS.
async fn scan_window(
    start: impl Future<Output = Result<()>>,
    stop: impl Future<Output = Result<()>>,
    limit: Duration,
) -> Result<()> {
    let result = tokio::time::timeout(limit, async {
        start.await?;
        tokio::time::sleep(Duration::from_secs(4)).await;
        Ok(())
    })
    .await;
    if let Ok(Err(error)) = result {
        return Err(error);
    }
    let stopped = tokio::time::timeout(Duration::from_secs(3), stop).await;
    result.map_err(|e| io::Error::new(ErrorKind::TimedOut, e))??;
    stopped.map_err(|e| io::Error::new(ErrorKind::TimedOut, e))?
}

fn append_shell(shell: &mut Vec<u8>, fragment: &[u8]) -> Result<()> {
    check(fragment.len() <= 256usize.saturating_sub(shell.len()))?;
    shell.extend_from_slice(fragment);
    Ok(())
}

// Linux RFCOMM is a byte stream. Exercise the same reader with synthetic input on macOS.
#[cfg(any(target_os = "linux", test))]
async fn read_serial(
    stream: &mut (impl tokio::io::AsyncRead + Unpin),
    frames: &mut Frames,
) -> Result<Vec<u8>> {
    use tokio::io::AsyncReadExt;
    let mut chunk = [0; 4096];
    loop {
        if let Some(data) = frames.take()? {
            return Ok(data);
        }
        let n = stream.read(&mut chunk).await?;
        if n == 0 {
            return Err(ErrorKind::UnexpectedEof.into());
        }
        frames.push(&chunk[..n])?;
    }
}

#[derive(Default)]
pub(super) struct Radio {
    // CoreBluetooth peripherals hold only a weak reference to their manager.
    adapter: Option<Adapter>,
    peripherals: HashMap<DeviceId, (Model, Peripheral)>,
}
impl Radio {
    async fn powered_adapter(&self) -> Result<&Adapter> {
        let adapter = self.adapter.as_ref().ok_or(ErrorKind::AddrNotAvailable)?;
        if adapter.adapter_state().await.map_err(ble_error)? == CentralState::PoweredOff {
            return Err(ErrorKind::NetworkDown.into());
        }
        Ok(adapter)
    }
}
impl RadioAdapter for Radio {
    fn usb(&mut self) -> Result<Vec<(DeviceId, String)>> {
        crate::hid::scan()
    }
    fn scan(&mut self) -> Scan {
        let classic = classic::scan();
        let ble = wait(4, async {
            if self.adapter.is_none() {
                self.adapter = Manager::new()
                    .await
                    .map_err(ble_error)?
                    .adapters()
                    .await
                    .map_err(ble_error)?
                    .into_iter()
                    .next();
            }
            self.powered_adapter().await.cloned()
        })
        .and_then(|adapter| {
            wait(
                11,
                scan_window(
                    async {
                        adapter
                            .start_scan(ScanFilter::default())
                            .await
                            .map_err(ble_error)
                    },
                    async { adapter.stop_scan().await.map_err(ble_error) },
                    Duration::from_secs(7),
                ),
            )?;
            wait(4, async {
                let mut found = HashMap::new();
                for peer in adapter.peripherals().await.map_err(ble_error)? {
                    if let Some(props) = peer.properties().await.map_err(ble_error)?
                        && let Some(kind) = props.local_name.as_deref().and_then(model)
                        && kind.is_ble()
                    {
                        found.insert(DeviceId(peer.id().to_string()), (kind, peer));
                    }
                }
                self.peripherals = found;
                Ok(self
                    .peripherals
                    .iter()
                    .map(|(id, (kind, _))| (id.clone(), *kind))
                    .collect())
            })
        });
        Scan { classic, ble }
    }
    fn open(&mut self, id: &DeviceId, model: Model) -> Result<Box<dyn Transport>> {
        if model == Model::UsbHeadset {
            return Ok(Box::new(crate::hid::Input(id.clone())));
        }
        if model.is_ble() {
            let (_, peer) = self
                .peripherals
                .get(id)
                .filter(|(kind, _)| *kind == model)
                .ok_or(io::ErrorKind::NotFound)?;
            wait(3, self.powered_adapter())?;
            return Ok(Box::new(Ble::open(peer.clone(), model)?));
        }
        classic::open(id, model)
    }
}

struct Ble {
    peer: Peripheral,
    shell: Option<Characteristic>,
    rx: Uuid,
    command: Characteristic,
    events: Pin<Box<dyn Stream<Item = ValueNotification> + Send>>,
    frames: Option<Frames>,
    reading_shell: bool,
    pairing: bool,
}
impl Ble {
    fn open(peer: Peripheral, model: Model) -> Result<Self> {
        let watch = model == Model::CmfWatch2Pro;
        let (service, tx, rx) = if watch {
            (w::SERVICE, w::TX, w::RX)
        } else {
            let svc = plugbay_protocols::gatt::service(model)?;
            (svc.uuid, svc.tx, svc.rx)
        };
        let result = wait(15, async {
            peer.connect().await.map_err(ble_error)?;
            peer.discover_services().await.map_err(ble_error)?;
            let get = |id| {
                peer.characteristics()
                    .into_iter()
                    .find(|c| {
                        c.uuid == Uuid::from_u128(id)
                            && ((watch && matches!(id, w::SHELL_RX | w::SHELL_TX))
                                || c.service_uuid == Uuid::from_u128(service))
                    })
                    .ok_or_else(|| ble_error(btleplug::Error::NoSuchCharacteristic))
            };
            let events = peer.notifications().await.map_err(ble_error)?;
            for id in watch.then_some(w::SHELL_RX).into_iter().chain([rx]) {
                peer.subscribe(&get(id)?).await.map_err(ble_error)?;
            }
            Ok(Self {
                peer: peer.clone(),
                shell: watch.then(|| get(w::SHELL_TX)).transpose()?,
                rx: Uuid::from_u128(rx),
                command: get(tx)?,
                events,
                frames: watch.then(|| Frames::new(model)),
                reading_shell: false,
                pairing: false,
            })
        });
        if result.is_err() {
            let _ = wait(3, async { peer.disconnect().await.map_err(ble_error) });
        }
        result
    }
}
impl Transport for Ble {
    fn write(&mut self, frame: &[u8]) -> Result<()> {
        self.reading_shell = self.shell.is_some() && frame == w::SHELL;
        self.pairing = self.shell.is_some() && frame.get(9..11) == Some(&[0x80, 0x49]);
        let c = if self.reading_shell {
            self.shell.as_ref().ok_or(ErrorKind::InvalidInput)?
        } else {
            &self.command
        };
        let kind = if c.properties.contains(CharPropFlags::WRITE)
            && (self.shell.is_some()
                || !c.properties.contains(CharPropFlags::WRITE_WITHOUT_RESPONSE))
        {
            WriteType::WithResponse
        } else {
            WriteType::WithoutResponse
        };
        wait(5, async {
            self.peer.write(c, frame, kind).await.map_err(ble_error)
        })
    }
    fn read(&mut self) -> Result<Vec<u8>> {
        wait(if self.pairing { 60 } else { 5 }, async {
            let mut shell = Vec::new();
            loop {
                if !self.reading_shell
                    && let Some(frames) = &mut self.frames
                    && let Some(frame) = frames.take()?
                {
                    return Ok(frame);
                }
                let v = self
                    .events
                    .next()
                    .await
                    .ok_or(io::ErrorKind::UnexpectedEof)?;
                if self.reading_shell && v.uuid == Uuid::from_u128(w::SHELL_RX) {
                    append_shell(&mut shell, &v.value)?;
                    if shell.trim_ascii_end().ends_with(b"ERROR") {
                        return Err(io::Error::new(
                            ErrorKind::ConnectionRefused,
                            "CMF Watch: команда отклонена (ERROR)",
                        ));
                    }
                    if shell.trim_ascii_end().ends_with(b"OK") {
                        return Ok(shell);
                    }
                } else if v.uuid == self.rx {
                    if let Some(frames) = &mut self.frames {
                        frames.push(&v.value)?;
                    } else {
                        // Headphone notifications are complete datagrams, not a serial stream.
                        return Ok(v.value);
                    }
                }
            }
        })
    }
}
impl Drop for Ble {
    fn drop(&mut self) {
        let _ = wait(3, async { self.peer.disconnect().await.map_err(ble_error) });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::TransportError;

    #[tokio::test]
    async fn discovery_timeout_stops_scan_exactly_once() {
        let mut stops = 0;
        let result = scan_window(
            async { Ok(()) },
            async {
                stops += 1;
                Ok(())
            },
            Duration::from_millis(1),
        )
        .await;
        assert_eq!(result.unwrap_err().kind(), ErrorKind::TimedOut);
        assert_eq!(stops, 1);
    }

    #[test]
    fn oversized_shell_fragment_does_not_get_copied() {
        let mut output = vec![1; 255];
        append_shell(&mut output, &[2]).unwrap();
        assert!(append_shell(&mut output, &[3; 4096]).is_err());
        assert_eq!(output.len(), 256);
    }

    #[tokio::test]
    async fn serial_eof_inside_frame_is_a_disconnect_after_complete_frames() {
        use plugbay_protocols::huawei_freebuds as h;
        let frame = h::frame(h::BATTERY, &[(1, &[20])]).unwrap();
        let raw = [&frame[..], &frame[..7]].concat();
        let mut input = raw.as_slice();
        let mut frames = Frames::new(Model::HuaweiFreeBuds5i);
        assert_eq!(read_serial(&mut input, &mut frames).await.unwrap(), frame);
        let error = read_serial(&mut input, &mut frames).await.unwrap_err();
        assert!(matches!(
            TransportError::from(error),
            TransportError::Disconnected(_)
        ));
    }

    #[test]
    fn ble_preserves_native_error_and_distinguishes_missing_service_from_missing_device() {
        let error = TransportError::from(ble_error(btleplug::Error::NoSuchCharacteristic));
        assert!(matches!(
            std::error::Error::source(&error).and_then(|e| e.downcast_ref::<btleplug::Error>()),
            Some(btleplug::Error::NoSuchCharacteristic)
        ));
        assert!(matches!(error, TransportError::Protocol(_)));
        assert!(matches!(
            TransportError::from(ble_error(btleplug::Error::DeviceNotFound)),
            TransportError::DeviceNotFound(_)
        ));
    }

    #[test]
    fn unknown_backend_failure_is_not_a_disconnect() {
        let error = TransportError::from(ble_error(btleplug::Error::RuntimeError(
            "native detail".into(),
        )));
        assert!(matches!(error, TransportError::Other(_)));
        assert!(error.to_string().contains("native detail"));
        assert!(!error.message().contains("native detail"));
    }

    #[test]
    fn wait_preserves_elapsed_as_the_cause() {
        // `wait` enters via Handle::block_on; a worker must drive the timer.
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_time()
            .build()
            .unwrap();
        let _guard = runtime.enter();
        let error = wait::<()>(0, std::future::pending()).unwrap_err();
        assert!(error.get_ref().unwrap().is::<tokio::time::error::Elapsed>());
        assert!(matches!(
            TransportError::from(error),
            TransportError::Timeout(_)
        ));
    }
}
