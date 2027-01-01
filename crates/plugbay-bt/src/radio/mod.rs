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
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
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
    wait_with(seconds, &unlimited, work)
}

type Remaining<'a> = dyn Fn() -> Result<Duration> + 'a;
fn unlimited() -> Result<Duration> {
    Ok(Duration::MAX)
}

async fn interruptible<T>(
    remaining: &Remaining<'_>,
    work: impl Future<Output = Result<T>>,
) -> Result<T> {
    remaining()?;
    tokio::pin!(work);
    loop {
        tokio::select! {
            result = &mut work => {
                remaining()?;
                return result;
            },
            _ = tokio::time::sleep(Duration::from_millis(25)) => { remaining()?; }
        }
    }
}

fn wait_with<T>(
    seconds: u64,
    remaining: &Remaining<'_>,
    work: impl Future<Output = Result<T>>,
) -> Result<T> {
    let limit = Duration::from_secs(seconds).min(remaining()?);
    let runtime = tokio::runtime::Handle::try_current().map_err(io::Error::other)?;
    if runtime.runtime_flavor() != tokio::runtime::RuntimeFlavor::MultiThread {
        // A single-thread executor cannot drive timers while blocked here.
        return Err(ErrorKind::Unsupported.into());
    }
    tokio::task::block_in_place(|| {
        runtime.block_on(async {
            tokio::time::timeout(limit, interruptible(remaining, work))
                .await
                .map_err(|error| io::Error::new(ErrorKind::TimedOut, error))?
        })
    })
}
// The cleanup has a separate deadline: dropping the future for a timed out
// start_scan does not stop discovery in the OS.
async fn scan_window(
    start: impl Future<Output = Result<()>>,
    stop: impl Future<Output = Result<()>>,
    limit: Duration,
    remaining: &Remaining<'_>,
) -> Result<()> {
    remaining()?;
    let result = tokio::time::timeout(
        limit,
        interruptible(remaining, async {
            start.await?;
            tokio::time::sleep(Duration::from_secs(4)).await;
            Ok(())
        }),
    )
    .await;
    // A failed start may already have changed OS state. Always try to stop it,
    // while preserving the start/cancellation error over a cleanup error.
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
    cancel: Option<Arc<AtomicBool>>,
    // CoreBluetooth peripherals hold only a weak reference to their manager.
    adapter: Option<Adapter>,
    peripherals: HashMap<DeviceId, (Model, Peripheral)>,
    classic_models: HashMap<DeviceId, Option<Model>>,
    connected: Vec<DeviceId>,
}

/// A shared SDP service is only a candidate. A renamed OPPO/realme peer must return
/// the exact Air8 Pro product ID before it can receive any model-specific command.
fn classic_model(
    id: &DeviceId,
    name: &str,
    connected_vendor: bool,
    known: &mut HashMap<DeviceId, Option<Model>>,
    remaining: &Remaining<'_>,
) -> Result<Option<Model>> {
    if let Some(model) = model(name) {
        known.insert(id.clone(), Some(model));
        return Ok(Some(model));
    }
    if let Some(model) = known.get(id) {
        return Ok(*model);
    }
    if !connected_vendor {
        return Ok(None);
    }
    let started = std::time::Instant::now();
    let bounded = || {
        let left = Duration::from_secs(4)
            .checked_sub(started.elapsed())
            .ok_or(ErrorKind::TimedOut)?;
        Ok(left.min(remaining()?))
    };
    let result = classic::open(id, Model::RealmeBudsAir8Pro, &bounded).and_then(|mut link| {
        let mut exchange = crate::Exchange::new(link.as_mut(), None, 4);
        plugbay_protocols::realme::Buds::identify(&mut exchange)
    });
    match result {
        Ok(model) => {
            known.insert(id.clone(), model);
            Ok(model)
        }
        Err(e) if e.kind() == ErrorKind::ConnectionAborted => Err(e),
        // An optional identification failure must not hide the other paired devices.
        Err(_) => Ok(None),
    }
}
impl Radio {
    async fn powered_adapter(&self) -> Result<&Adapter> {
        let adapter = self.adapter.as_ref().ok_or(ErrorKind::AddrNotAvailable)?;
        let state = adapter.adapter_state().await.map_err(|e| {
            let error = ble_error(e);
            if error.kind() == ErrorKind::NotFound {
                ErrorKind::AddrNotAvailable.into()
            } else {
                error
            }
        })?;
        match state {
            CentralState::PoweredOn => Ok(adapter),
            CentralState::PoweredOff => Err(ErrorKind::NetworkDown.into()),
            CentralState::Unknown => Err(ErrorKind::AddrNotAvailable.into()),
        }
    }
}
fn operation(signal: Option<Arc<AtomicBool>>) -> impl Fn() -> Result<Duration> {
    let start = crate::SuspendTime::sample();
    move || {
        if signal.as_ref().is_some_and(|v| v.load(Ordering::Acquire))
            || start.resumed(crate::SuspendTime::sample())
        {
            return Err(ErrorKind::ConnectionAborted.into());
        }
        unlimited()
    }
}
impl RadioAdapter for Radio {
    fn set_cancellation(&mut self, cancel: Option<Arc<AtomicBool>>) {
        self.cancel = cancel;
    }
    fn reset(&mut self) {
        self.peripherals.clear();
        self.adapter = None;
    }
    fn usb(&mut self) -> Result<Vec<(DeviceId, String)>> {
        crate::hid::scan(&operation(self.cancel.clone()))
    }
    fn scan(&mut self) -> Scan {
        let remaining = operation(self.cancel.clone());
        self.connected.clear();
        let classic = classic::scan(&remaining, &mut self.classic_models, &mut self.connected);
        let ble = wait_with(4, &remaining, async {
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
                    &remaining,
                ),
            )?;
            wait_with(4, &remaining, async {
                let mut found = HashMap::new();
                for peer in adapter.peripherals().await.map_err(ble_error)? {
                    let properties = match peer.properties().await.map_err(ble_error) {
                        Err(e) if e.kind() == ErrorKind::NotFound => continue,
                        result => result?,
                    };
                    if let Some(props) = properties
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
        if matches!(&ble, Err(e) if matches!(e.kind(), ErrorKind::NetworkDown | ErrorKind::AddrNotAvailable))
        {
            self.reset();
        }
        Scan { classic, ble }
    }
    fn connected_devices(&self) -> &[DeviceId] {
        &self.connected
    }
    fn open(&mut self, id: &DeviceId, model: Model) -> Result<Box<dyn Transport>> {
        if model == Model::UsbHeadset {
            return Ok(Box::new(crate::hid::Input(id.clone())));
        }
        let remaining = operation(self.cancel.clone());
        if model.is_ble() {
            let (_, peer) = self
                .peripherals
                .get(id)
                .filter(|(kind, _)| *kind == model)
                .ok_or(io::ErrorKind::NotFound)?;
            wait_with(3, &remaining, self.powered_adapter())?;
            return Ok(Box::new(Ble::open(peer.clone(), model, &remaining)?));
        }
        classic::open(id, model, &remaining)
    }
}

// CoreBluetooth's broadcast stream is short and hides lag errors. Keep polling
// it during writes and between user requests. Never splice past a known gap.
struct Notifications {
    queue: tokio::sync::mpsc::Receiver<ValueNotification>,
    lost: Arc<AtomicBool>,
    task: tokio::task::JoinHandle<()>,
}
impl Notifications {
    fn start(
        mut events: Pin<Box<dyn Stream<Item = ValueNotification> + Send>>,
        rx: Uuid,
        watch: bool,
    ) -> Self {
        let (tx, queue) = tokio::sync::mpsc::channel(2048);
        let lost = Arc::new(AtomicBool::new(false));
        let overflow = lost.clone();
        let task = tokio::spawn(async move {
            while let Some(event) = events.next().await {
                if event.uuid != rx && !(watch && event.uuid == Uuid::from_u128(w::SHELL_RX)) {
                    continue;
                }
                // An ATT characteristic value is at most 512 bytes.
                if event.value.len() > 512 || tx.try_send(event).is_err() {
                    overflow.store(true, Ordering::Release);
                    return;
                }
            }
            // Includes a closed native stream and btleplug's lag termination.
            // Do not accept queued frames after learning that the link is lost.
            overflow.store(true, Ordering::Release);
        });
        Self { queue, lost, task }
    }
    fn check(&self) -> Result<()> {
        if self.lost.load(Ordering::Acquire) {
            return Err(ErrorKind::ConnectionReset.into());
        }
        Ok(())
    }
    async fn next(&mut self) -> Result<ValueNotification> {
        let event = self.queue.recv().await;
        self.check()?;
        event.ok_or(ErrorKind::UnexpectedEof.into())
    }
}
impl Drop for Notifications {
    fn drop(&mut self) {
        self.task.abort();
    }
}

struct Ble {
    peer: Peripheral,
    shell: Option<Characteristic>,
    rx: Uuid,
    command: Characteristic,
    events: Notifications,
    frames: Option<Frames>,
    reading_shell: bool,
    pairing: bool,
}
impl Ble {
    fn open(peer: Peripheral, model: Model, remaining: &Remaining<'_>) -> Result<Self> {
        let watch = model == Model::CmfWatch2Pro;
        let (service, tx, rx) = if watch {
            (w::SERVICE, w::TX, w::RX)
        } else {
            let svc = plugbay_protocols::gatt::service(model)?;
            (svc.uuid, svc.tx, svc.rx)
        };
        let result = wait_with(15, remaining, async {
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
            let events = Notifications::start(
                peer.notifications().await.map_err(ble_error)?,
                Uuid::from_u128(rx),
                watch,
            );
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
        self.write_with(frame, &unlimited)
    }
    fn write_with(&mut self, frame: &[u8], remaining: &Remaining<'_>) -> Result<()> {
        self.events.check()?;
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
        wait_with(5, remaining, async {
            self.peer.write(c, frame, kind).await.map_err(ble_error)
        })
    }
    fn read(&mut self) -> Result<Vec<u8>> {
        self.read_with(&unlimited)
    }
    fn read_with(&mut self, remaining: &Remaining<'_>) -> Result<Vec<u8>> {
        wait_with(if self.pairing { 60 } else { 5 }, remaining, async {
            let mut shell = Vec::new();
            loop {
                self.events.check()?;
                if !self.reading_shell
                    && let Some(frames) = &mut self.frames
                    && let Some(frame) = frames.take()?
                {
                    return Ok(frame);
                }
                remaining()?;
                let v = self.events.next().await?;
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
    #[test]
    fn known_classic_identity_survives_a_rename_without_opening_another_channel() {
        let id = DeviceId("fixture".into());
        let mut known = HashMap::new();
        let no_io = || -> Result<Duration> { panic!("name/cache lookup must not touch the radio") };
        assert_eq!(
            classic_model(&id, "真我Buds Air8 Pro", false, &mut known, &no_io).unwrap(),
            Some(Model::RealmeBudsAir8Pro)
        );
        assert_eq!(
            classic_model(&id, "My earbuds", true, &mut known, &no_io).unwrap(),
            Some(Model::RealmeBudsAir8Pro)
        );
        assert_eq!(
            classic_model(
                &DeviceId("another".into()),
                "My earbuds",
                false,
                &mut known,
                &no_io
            )
            .unwrap(),
            None
        );
    }
    use crate::TransportError;

    #[tokio::test]
    async fn sync_wait_rejects_single_thread_executor_without_panicking() {
        assert_eq!(
            wait(1, async { Ok(()) }).unwrap_err().kind(),
            ErrorKind::Unsupported
        );
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 1)]
    async fn sync_wait_can_be_called_from_a_multithread_runtime() {
        wait(1, async {
            tokio::time::sleep(Duration::from_millis(2)).await;
            Ok(())
        })
        .unwrap();
    }

    #[tokio::test]
    async fn ble_drains_while_idle_preserves_order_and_flags_actual_overflow() {
        let rx = Uuid::from_u128(w::RX);
        let burst = |n: u32| {
            Box::pin(
                futures::stream::iter((0..n).map(move |i| ValueNotification {
                    uuid: rx,
                    value: i.to_be_bytes().to_vec(),
                }))
                .chain(futures::stream::pending()),
            )
        };
        let mut events = Notifications::start(burst(1024), rx, true);
        tokio::time::timeout(Duration::from_secs(1), async {
            while events.queue.len() != 1024 {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        for i in 0u32..1024 {
            assert_eq!(events.next().await.unwrap().value, i.to_be_bytes());
        }
        let mut full = Notifications::start(burst(4096), rx, false);
        (&mut full.task).await.unwrap();
        assert_eq!(
            full.next().await.unwrap_err().kind(),
            ErrorKind::ConnectionReset
        );
    }

    #[tokio::test]
    async fn ended_native_notifications_invalidate_already_buffered_frames() {
        let rx = Uuid::from_u128(w::RX);
        let mut events = Notifications::start(
            Box::pin(futures::stream::iter([ValueNotification {
                uuid: rx,
                value: vec![1, 2, 3],
            }])),
            rx,
            false,
        );
        (&mut events.task).await.unwrap();
        assert_eq!(
            events.next().await.unwrap_err().kind(),
            ErrorKind::ConnectionReset
        );
    }

    #[tokio::test]
    async fn pending_or_simultaneously_ready_native_work_cannot_escape_cancellation() {
        struct Pending(Arc<AtomicBool>);
        impl Drop for Pending {
            fn drop(&mut self) {
                self.0.store(true, Ordering::Release);
            }
        }
        let cancelled = Arc::new(AtomicBool::new(false));
        let dropped = Arc::new(AtomicBool::new(false));
        let remaining = operation(Some(cancelled.clone()));
        let guard = Pending(dropped.clone());
        let result = interruptible(&remaining, async {
            let _guard = guard;
            cancelled.store(true, Ordering::Release);
            std::future::pending::<Result<()>>().await
        })
        .await;
        assert_eq!(result.unwrap_err().kind(), ErrorKind::ConnectionAborted);
        assert!(dropped.load(Ordering::Acquire));
        cancelled.store(false, Ordering::Release);
        let result = interruptible(&remaining, async {
            cancelled.store(true, Ordering::Release);
            Ok(())
        })
        .await;
        assert_eq!(result.unwrap_err().kind(), ErrorKind::ConnectionAborted);
    }

    #[tokio::test]
    async fn failed_scan_start_still_cleans_up_and_preserves_the_original_error() {
        let mut stops = 0;
        let result = scan_window(
            async { Err(ErrorKind::PermissionDenied.into()) },
            async {
                stops += 1;
                Err(ErrorKind::NetworkDown.into())
            },
            Duration::from_secs(1),
            &unlimited,
        )
        .await;
        assert_eq!(result.unwrap_err().kind(), ErrorKind::PermissionDenied);
        assert_eq!(stops, 1);
    }

    #[tokio::test]
    async fn cancelling_a_pending_scan_still_runs_cleanup_once() {
        let signal = Arc::new(AtomicBool::new(false));
        let remaining = operation(Some(signal.clone()));
        let mut stops = 0;
        let result = scan_window(
            async {
                signal.store(true, Ordering::Release);
                std::future::pending().await
            },
            async {
                stops += 1;
                Ok(())
            },
            Duration::from_secs(1),
            &remaining,
        )
        .await;
        assert_eq!(result.unwrap_err().kind(), ErrorKind::ConnectionAborted);
        assert_eq!(stops, 1);
    }

    #[test]
    fn last_native_read_uses_only_the_remaining_exchange_budget() {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_time()
            .build()
            .unwrap();
        let _guard = runtime.enter();
        let work = async {
            tokio::time::sleep(Duration::from_millis(500)).await;
            Ok(())
        };
        let error = wait_with(5, &|| Ok(Duration::from_millis(5)), work).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::TimedOut);
    }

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
            &unlimited,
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
