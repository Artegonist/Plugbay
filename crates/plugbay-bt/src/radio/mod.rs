use crate::{DeviceId, Model, Transport};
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

pub(super) type Found = Vec<(DeviceId, Model)>;

pub(super) struct Scan {
    pub classic: Result<Found>,
    pub ble: Result<Found>,
}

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
fn model(name: &str) -> Option<Model> {
    let name = name.to_ascii_lowercase();
    if name.contains("freebuds 5i") {
        Some(Model::HuaweiFreeBuds5i)
    } else if name.contains("cmf buds pro 2") {
        Some(Model::CmfBuds2Pro)
    } else if name.contains("cmf watch pro 2") {
        Some(Model::CmfWatch2Pro)
    } else {
        None
    }
}

#[derive(Default)]
pub(super) struct Radio {
    // CoreBluetooth peripherals hold only a weak reference to their manager.
    adapter: Option<Adapter>,
    watches: HashMap<DeviceId, Peripheral>,
}
impl Radio {
    async fn powered_adapter(&self) -> Result<&Adapter> {
        let adapter = self.adapter.as_ref().ok_or(ErrorKind::AddrNotAvailable)?;
        if adapter.adapter_state().await.map_err(ble_error)? == CentralState::PoweredOff {
            return Err(ErrorKind::NetworkDown.into());
        }
        Ok(adapter)
    }

    pub(super) fn scan(&mut self) -> Scan {
        let classic = classic::scan();
        let ble = wait(12, async {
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
            let adapter = self.powered_adapter().await?;
            adapter
                .start_scan(ScanFilter::default())
                .await
                .map_err(ble_error)?;
            tokio::time::sleep(Duration::from_secs(4)).await;
            adapter.stop_scan().await.map_err(ble_error)?;
            let mut found = HashMap::new();
            for peer in adapter.peripherals().await.map_err(ble_error)? {
                if let Some(props) = peer.properties().await.map_err(ble_error)?
                    && props.local_name.as_deref().and_then(model) == Some(Model::CmfWatch2Pro)
                {
                    found.insert(DeviceId(peer.id().to_string()), peer);
                }
            }
            self.watches = found;
            Ok(self
                .watches
                .keys()
                .cloned()
                .map(|id| (id, Model::CmfWatch2Pro))
                .collect())
        });
        Scan { classic, ble }
    }
    pub(super) fn open(&self, id: &DeviceId, model: Model) -> Result<Box<dyn Transport>> {
        if model == Model::CmfWatch2Pro {
            let peer = self.watches.get(id).ok_or(io::ErrorKind::NotFound)?.clone();
            wait(3, self.powered_adapter())?;
            return Ok(Box::new(Ble::open(peer)?));
        }
        classic::open(id, model)
    }
}

/// RFCOMM reads and GATT notifications can split or combine messages.
struct Frames {
    model: Model,
    bytes: Vec<u8>,
}
impl Frames {
    fn new(model: Model) -> Self {
        Self {
            model,
            bytes: Vec::new(),
        }
    }
    fn take(&mut self) -> Result<Option<Vec<u8>>> {
        let b = &mut self.bytes;
        check(b.len() <= 16384)?;
        let (sync, head) = match self.model {
            Model::CmfWatch2Pro => (0xf5, 11),
            Model::HuaweiFreeBuds5i => (0x5a, 6),
            _ => (0x55, 8),
        };
        if b.len() < head {
            return Ok(None);
        }
        check(b[0] == sync)?;
        let len = u16::from_be_bytes([b[1], b[2]]) as usize;
        let size = match self.model {
            Model::HuaweiFreeBuds5i => len + 5,
            Model::CmfWatch2Pro => {
                let proof = b[3..5] == [255, 255] && b[9..11] == [0, 0x48];
                len + 11 - if proof { 4 } else { 0 }
            }
            _ => usize::from(u16::from_le_bytes([b[5], b[6]])) + 10,
        };
        check((head..=4123).contains(&size))?;
        Ok((b.len() >= size).then(|| b.drain(..size).collect()))
    }
}
struct Ble {
    peer: Peripheral,
    shell: Characteristic,
    command: Characteristic,
    events: Pin<Box<dyn Stream<Item = ValueNotification> + Send>>,
    frames: Frames,
    reading_shell: bool,
    pairing: bool,
}
impl Ble {
    fn open(peer: Peripheral) -> Result<Self> {
        let result = wait(15, async {
            peer.connect().await.map_err(ble_error)?;
            peer.discover_services().await.map_err(ble_error)?;
            let get = |id| {
                peer.characteristics()
                    .into_iter()
                    .find(|c| {
                        c.uuid == Uuid::from_u128(id)
                            && (matches!(id, w::SHELL_RX | w::SHELL_TX)
                                || c.service_uuid == Uuid::from_u128(w::SERVICE))
                    })
                    .ok_or_else(|| ble_error(btleplug::Error::NoSuchCharacteristic))
            };
            let events = peer.notifications().await.map_err(ble_error)?;
            for id in [w::SHELL_RX, w::RX] {
                peer.subscribe(&get(id)?).await.map_err(ble_error)?;
            }
            Ok(Self {
                peer: peer.clone(),
                shell: get(w::SHELL_TX)?,
                command: get(w::TX)?,
                events,
                frames: Frames::new(Model::CmfWatch2Pro),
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
        self.reading_shell = frame == w::SHELL;
        self.pairing = frame.get(9..11) == Some(&[0x80, 0x49]);
        let c = if self.reading_shell {
            &self.shell
        } else {
            &self.command
        };
        let kind = if c.properties.contains(CharPropFlags::WRITE) {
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
                    && let Some(frame) = self.frames.take()?
                {
                    return Ok(frame);
                }
                let v = self
                    .events
                    .next()
                    .await
                    .ok_or(io::ErrorKind::UnexpectedEof)?;
                if self.reading_shell && v.uuid == Uuid::from_u128(w::SHELL_RX) {
                    shell.extend(v.value);
                    check(shell.len() <= 256)?;
                    if shell.trim_ascii_end().ends_with(b"ERROR") {
                        return Err(io::Error::new(
                            ErrorKind::ConnectionRefused,
                            "CMF Watch: команда отклонена (ERROR)",
                        ));
                    }
                    if shell.trim_ascii_end().ends_with(b"OK") {
                        return Ok(shell);
                    }
                } else if v.uuid == Uuid::from_u128(w::RX) {
                    check(self.frames.bytes.len() + v.value.len() <= 16384)?;
                    self.frames.bytes.extend(v.value);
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

    #[test]
    fn fragmented_and_coalesced() {
        for (m, wire) in [
            (
                Model::HuaweiFreeBuds5i,
                plugbay_protocols::huawei_freebuds::frame(0x0108, &[(1, &[])]).unwrap(),
            ),
            (
                Model::CmfBuds2Pro,
                plugbay_protocols::nothing_cmf_buds::Profile::Modbus
                    .frame(0x4007, 5, &[1, 2, 55])
                    .unwrap(),
            ),
            (
                Model::CmfWatch2Pro,
                w::frame(w::BATTERY, &[50, 1], Some(&rand::random())).unwrap(),
            ),
        ] {
            let mut f = Frames::new(m);
            for &b in &wire[..wire.len() - 1] {
                f.bytes.push(b);
                assert!(f.take().unwrap().is_none())
            }
            f.bytes.push(*wire.last().unwrap());
            f.bytes.extend(&wire);
            for _ in 0..2 {
                assert_eq!(f.take().unwrap().as_ref(), Some(&wire))
            }
            assert!(f.bytes.is_empty());
        }
    }
}
