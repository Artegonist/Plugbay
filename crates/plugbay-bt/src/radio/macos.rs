use super::*;
use objc2::{
    AnyThread, DefinedClass, Message as _, define_class, msg_send,
    rc::{Retained, autoreleasepool},
};
use objc2_foundation::{NSArray, NSDate, NSObject, NSObjectProtocol, NSRunLoop, NSString};
use objc2_io_bluetooth::{
    BluetoothHCIPowerState, IOBluetoothDevice as Device, IOBluetoothHostController,
    IOBluetoothRFCOMMChannel as Channel, IOBluetoothSDPDataElement, IOBluetoothSDPServiceRecord,
    IOBluetoothSDPUUID,
};
use std::{
    collections::VecDeque,
    ffi::c_void,
    sync::{Mutex, OnceLock},
    time::Instant,
};
pub const PLATFORM: &str = "macOS · IOBluetooth";

fn trace(stage: &str, status: Option<i32>) {
    if std::env::var_os("PLUGBAY_BT_TRACE").is_some_and(|v| v == "1") {
        eprintln!("IOBluetooth {stage}: {status:?}");
    }
}

fn powered_adapter() -> Result<()> {
    // SAFETY: both getters operate synchronously on the retained controller.
    unsafe {
        let controller =
            IOBluetoothHostController::defaultController().ok_or(ErrorKind::AddrNotAvailable)?;
        if controller.powerState() == BluetoothHCIPowerState::OFF {
            return Err(ErrorKind::NetworkDown.into());
        }
    }
    Ok(())
}

fn check_status(operation: &str, status: i32) -> Result<()> {
    // IOReturn.h, IOBluetoothTypes.h and Bluetooth.h. These are not POSIX errno.
    let kind = match status as u32 {
        0 => return Ok(()),
        0xe000_02c1 | 0xe000_02e2 => ErrorKind::PermissionDenied,
        0xe000_02e3 => ErrorKind::NetworkDown,
        0xe002_0003 => ErrorKind::AddrNotAvailable,
        0xe000_02c0 | 0xe000_02f0 => ErrorKind::NotFound,
        0xe000_02cd | 0xe000_02d7 | 0xe000_02e7 | 0xe000_02e9 | 0x02 => ErrorKind::NotConnected,
        0xe000_02d6 | 0xe000_02ed | 0x04 | 0x08 | 0x10 | 0x22 => ErrorKind::TimedOut,
        0x05 | 0x0d..=0x0f => ErrorKind::ConnectionRefused,
        _ => ErrorKind::Other,
    };
    Err(io::Error::new(
        kind,
        format!("IOBluetooth {operation}: {status:#010x}"),
    ))
}

fn pump_run_loop() {
    autoreleasepool(|_| {
        NSRunLoop::currentRunLoop().runUntilDate(&NSDate::dateWithTimeIntervalSinceNow(0.01))
    });
}

fn advertised_services(device: &Device) -> Vec<u128> {
    fn uuid_value(uuid: &IOBluetoothSDPUUID) -> Option<u128> {
        // SAFETY: the framework normalizes its retained UUID into 16 readable bytes.
        let normalized = unsafe { uuid.getUUIDWithLength(16) }?;
        Some(u128::from_be_bytes(normalized.to_vec().try_into().ok()?))
    }
    let mut services = Vec::new();
    // SAFETY: inspect only retained SDP objects and downcast every untyped element.
    unsafe {
        let Some(records) = device.services() else {
            return services;
        };
        for item in records.iter() {
            let Some(record) = item.downcast_ref::<IOBluetoothSDPServiceRecord>() else {
                continue;
            };
            let Some(element) = record.getAttributeDataElement(1) else {
                continue;
            };
            if let Some(uuid) = element.getUUIDValue() {
                services.extend(uuid_value(&uuid));
                continue;
            }
            // IOBluetooth can expose a sequence via getValue even when getArrayValue fails.
            let Some(value) = element.getValue() else {
                continue;
            };
            let Some(elements) = value.downcast_ref::<NSArray>() else {
                continue;
            };
            for item in elements.iter() {
                if let Some(element) = item.downcast_ref::<IOBluetoothSDPDataElement>()
                    && let Some(uuid) = element.getUUIDValue()
                {
                    services.extend(uuid_value(&uuid));
                }
            }
        }
    }
    services
}

fn sdp_port(device: &Device, model: Model, remaining: &Remaining<'_>) -> Result<u8> {
    // SAFETY: performSDPQuery explicitly permits a nil callback target. Wait for the
    // services timestamp to advance, so no callback can outlive a timed-out query.
    unsafe {
        let previous = device.getLastServicesUpdate();
        trace("SDP start", None);
        check_status("performSDPQuery", device.performSDPQuery(None))?;
        let start = Instant::now();
        while device.getLastServicesUpdate() == previous {
            remaining()?;
            if start.elapsed() >= Duration::from_secs(10) {
                return Err(io::ErrorKind::TimedOut.into());
            }
            pump_run_loop();
        }
        trace("SDP complete", None);
        let advertised = if model.protocol() == plugbay_core::Protocol::Soundcore {
            advertised_services(device)
        } else {
            Vec::new()
        };
        let bytes = crate::adapter::select_serial_service(model, advertised)?.to_be_bytes();
        let uuid = IOBluetoothSDPUUID::uuidWithBytes_length(bytes.as_ptr().cast(), 16)
            .ok_or_else(|| io::Error::new(ErrorKind::InvalidData, "SDP: неверный UUID"))?;
        let record = device.getServiceRecordForUUID(Some(&uuid)).ok_or_else(|| {
            io::Error::new(ErrorKind::InvalidData, "SDP: сервис управления не найден")
        })?;
        let mut port = 0;
        check_status("getRFCOMMChannelID", record.getRFCOMMChannelID(&mut port))?;
        if !(1..=30).contains(&port) {
            return Err(io::Error::new(
                ErrorKind::InvalidData,
                "SDP: неверный канал RFCOMM",
            ));
        }
        Ok(port)
    }
}

pub(super) fn scan(
    remaining: &Remaining<'_>,
    known: &mut HashMap<DeviceId, Option<Model>>,
    connected: &mut Vec<DeviceId>,
) -> Result<Found> {
    remaining()?;
    autoreleasepool(|_| {
        powered_adapter()?;
        let mut found = vec![];
        // SAFETY: pairedDevices returns an NSArray; check the class before using each entry.
        unsafe {
            for peers in [Device::pairedDevices(), Device::recentDevices(64)]
                .into_iter()
                .flatten()
            {
                for item in peers.iter() {
                    remaining()?;
                    let Some(device) = item.downcast_ref::<Device>() else {
                        continue;
                    };
                    if !device.isPaired() && !device.isConnected() {
                        continue;
                    }
                    let (Some(name), Some(address)) =
                        (device.nameOrAddress(), device.addressString())
                    else {
                        continue;
                    };
                    let id = DeviceId(address.to_string());
                    if found.iter().any(|(previous, _)| *previous == id) {
                        continue;
                    }
                    let candidate = device.isConnected()
                        && advertised_services(device)
                            .contains(&plugbay_protocols::realme::SERVICE);
                    if let Some(m) =
                        classic_model(&id, &name.to_string(), candidate, known, remaining)?
                        && !m.is_ble()
                    {
                        if device.isConnected() {
                            connected.push(id.clone());
                            found.insert(0, (id, m));
                        } else {
                            found.push((id, m));
                        }
                    }
                }
            }
        }
        Ok(found)
    })
}

// Bound actual bytes, not the number of run-loop callbacks. A fragment may
// contain many frames, or just a single byte of a frame.
const MAX_QUEUED: usize = 256 * 1024;
#[derive(Default)]
struct Callback {
    opened: OnceLock<i32>,
    closed: AtomicBool,
    native_closed: AtomicBool,
    native_owner: Mutex<Option<Retained<NSObject>>>,
    lost: AtomicBool,
    bytes: Mutex<VecDeque<u8>>,
    write: Mutex<PendingWrite>,
}
#[derive(Default)]
struct PendingWrite {
    bytes: Vec<u8>,
    status: Option<i32>,
    pending: bool,
}
impl Callback {
    fn retain_until_closed(&self, owner: &NSObject) {
        let owner = owner.retain();
        let mut native = self.native_owner.lock().unwrap_or_else(|e| e.into_inner());
        if native.is_none() && !self.native_closed.load(Ordering::Acquire) {
            *native = Some(owner);
        }
    }
    fn finish_native(&self) -> Option<Retained<NSObject>> {
        let mut native = self.native_owner.lock().unwrap_or_else(|e| e.into_inner());
        self.native_closed.store(true, Ordering::Release);
        native.take()
    }
    fn close(&self) {
        self.closed.store(true, Ordering::Release);
        self.bytes.lock().unwrap_or_else(|e| e.into_inner()).clear();
        // Keep an outstanding write buffer until the native channel releases
        // its associated delegate. The framework may still be using its bytes.
    }
    fn push(&self, bytes: &[u8]) {
        let mut queue = self.bytes.lock().unwrap_or_else(|e| e.into_inner());
        if self.check().is_err() {
            return;
        }
        if bytes.len() > MAX_QUEUED - queue.len() {
            self.lost.store(true, Ordering::Release);
        } else {
            queue.extend(bytes);
        }
    }
    fn drain_into(&self, frames: &mut Frames) -> Result<bool> {
        let mut queue = self.bytes.lock().unwrap_or_else(|e| e.into_inner());
        self.check()?;
        let first = queue.as_slices().0;
        let n = first.len().min(4096);
        if n != 0 {
            frames.push(&first[..n])?;
            queue.drain(..n);
        }
        Ok(n != 0)
    }
    fn check(&self) -> Result<()> {
        if self.lost.load(Ordering::Acquire) {
            return Err(ErrorKind::ConnectionReset.into());
        }
        if self.closed.load(Ordering::Acquire) {
            return Err(ErrorKind::NotConnected.into());
        }
        if let Some(&status) = self.opened.get() {
            check_status("rfcommChannelOpenComplete", status)?;
        }
        Ok(())
    }
}

define_class!(
    // SAFETY: NSObject has no additional subclassing requirements. No references to the
    // callback buffer escape. A submitted open keeps the native pair alive until
    // a terminal callback, including after Rust cancels a still-pending open.
    #[unsafe(super=NSObject)]
    #[name="PlugbaySerialDelegate"]
    #[ivars=Callback]
    struct Delegate;
    unsafe impl NSObjectProtocol for Delegate {}
    impl Delegate {
        // SAFETY: the SDK passes a nullable channel and an IOReturn (signed 32 bits).
        #[unsafe(method(rfcommChannelOpenComplete:status:))]
        unsafe fn opened(&self, channel: Option<&Channel>, status: i32) {
            trace("open callback", Some(status));
            let _ = self.ivars().opened.set(status);
            if status != 0 {
                self.retire_native(channel);
            } else if let Some(channel) = channel {
                self.ivars().retain_until_closed(channel);
                // closeChannel while opening is not a completed cancellation.
                // A late success must close the channel again, otherwise the
                // retired attempt occupies the remote RFCOMM service forever.
                if self.ivars().closed.load(Ordering::Acquire) {
                    unsafe { channel.closeChannel(); }
                }
            }
        }
        #[unsafe(method(rfcommChannelClosed:))]
        unsafe fn closed(&self, channel: Option<&Channel>) {
            trace("close callback", None);
            self.ivars().close();
            self.retire_native(channel);
        }
        #[unsafe(method(rfcommChannelWriteComplete:refcon:status:))]
        unsafe fn written(&self, _channel: Option<&Channel>, context: *mut c_void, status: i32) {
            let mut write = self.ivars().write.lock().unwrap_or_else(|e| e.into_inner());
            if write.pending && write.bytes.as_ptr().cast::<c_void>() == context.cast_const() {
                write.status = Some(status);
                write.pending = false;
            }
        }
        // SAFETY: matches the IOBluetoothRFCOMMChannelDelegate selector ABI.
        #[unsafe(method(rfcommChannelData:data:length:))]
        unsafe fn receive(&self,_channel:Option<&Channel>,ptr:*mut c_void,len:usize){
            if !ptr.is_null() && (1..=16384).contains(&len){
                // SAFETY: IOBluetooth keeps this buffer valid for the duration of the callback.
                let bytes=unsafe{std::slice::from_raw_parts(ptr.cast::<u8>(),len)};
                self.ivars().push(bytes);
            } else if len != 0 {
                self.ivars().lost.store(true, Ordering::Release);
            }
        }
    }
);

impl Delegate {
    fn retire_native(&self, channel: Option<&Channel>) {
        let target = self.retain();
        let owner = self.ivars().finish_native();
        if let Some(channel) = channel {
            // SAFETY: the callback's channel and receiver remain retained.
            unsafe {
                channel.setDelegate(None);
            }
        }
        // IOBluetooth still uses its receiver after invoking our selector.
        // Release in the caller's pool after its native callback unwinds.
        if let Some(owner) = owner {
            let _ = Retained::autorelease_ptr(owner);
        }
        let _ = Retained::autorelease_ptr(target);
    }
}

// Closing Rust's owner permanently invalidates callbacks, independently of the
// OS channel's lifetime. Late callbacks can only touch this attempt's state.
struct DelegateGuard(Retained<Delegate>);
impl DelegateGuard {
    fn new() -> Self {
        let target = Delegate::alloc().set_ivars(Callback::default());
        // SAFETY: NSObject initialization runs exactly once after setting ivars.
        Self(unsafe { msg_send![super(target), init] })
    }
}
impl std::ops::Deref for DelegateGuard {
    type Target = Delegate;
    fn deref(&self) -> &Delegate {
        &self.0
    }
}
impl Drop for DelegateGuard {
    fn drop(&mut self) {
        self.ivars().close();
        // IOBluetooth can already have queued a callback when close/detach
        // returns (FB13705522). Keep the receiver through a worker run-loop
        // turn for failed or cancelled opens, which have no native close lease.
        pump_run_loop();
    }
}
struct Serial {
    // Field order matters: retire the delegate while our channel is still alive.
    delegate: DelegateGuard,
    channel: Retained<Channel>,
    frames: Frames,
}

fn retain_delegate(owner: &NSObject, delegate: &Delegate) {
    // SAFETY: a process-unique key; Obj-C retains the target until the owner is
    // deallocated. A successful open adds a reverse native close lease, which
    // rfcommChannelClosed removes while keeping both objects alive locally.
    static KEY: u8 = 0;
    unsafe {
        objc2::ffi::objc_setAssociatedObject(
            std::ptr::from_ref(owner).cast_mut().cast(),
            (&raw const KEY).cast(),
            std::ptr::from_ref(delegate).cast_mut().cast(),
            objc2::ffi::OBJC_ASSOCIATION_RETAIN,
        );
    }
}

// A successful start can mean either a pending open or an existing channel.
// Keep ownership here so even a failed open drops the channel before a retry.
fn finish_open<T>(
    status: i32,
    channel: Option<T>,
    mut poll: impl FnMut(&T) -> Result<(Option<i32>, bool)>,
    mut pump: impl FnMut(),
    timeout: Duration,
) -> Result<T> {
    check_status("openRFCOMMChannelAsync", status)?;
    let channel = channel
        .ok_or_else(|| io::Error::new(ErrorKind::NotConnected, "IOBluetooth: RFCOMM не открыт"))?;
    let started = Instant::now();
    loop {
        let (completion, is_open) = poll(&channel)?;
        if let Some(status) = completion {
            check_status("rfcommChannelOpenComplete", status)?;
            return Ok(channel);
        }
        if is_open {
            return Ok(channel);
        }
        if started.elapsed() >= timeout {
            return Err(ErrorKind::TimedOut.into());
        }
        pump();
    }
}

pub(super) fn open(
    id: &DeviceId,
    m: Model,
    remaining: &Remaining<'_>,
) -> Result<Box<dyn Transport>> {
    autoreleasepool(|_| {
        powered_adapter()?;
        remaining()?;
        let delegate = DelegateGuard::new();
        // SAFETY: the SDK binding retains its autoreleasing out parameter;
        // Serial owns that reference and keeps its delegate alive.
        unsafe {
            let device = Device::deviceWithAddressString(Some(&NSString::from_str(&id.0)))
                .ok_or(ErrorKind::NotFound)?;
            let port = if let Some(channel) = m.rfcomm_channel() {
                channel
            } else {
                sdp_port(&device, m, remaining)?
            };
            remaining()?;
            // Do not adopt the raw output as +1: despite the legacy header's
            // wording, modern IOBluetooth returns it through an autoreleasing
            // out parameter. from_raw causes a reproducible over-release on
            // the next open (NSZombie: IOBluetoothRFCOMMChannel release).
            let mut output = None;
            let status = device.openRFCOMMChannelAsync_withChannelID_delegate(
                Some(&mut output),
                port,
                Some(&delegate),
            );
            trace("open submitted", Some(status));
            check_status("openRFCOMMChannelAsync", status)?;
            let channel = output.ok_or(ErrorKind::NotConnected)?;
            // setDelegate: is non-retaining. Tie the target (and any outstanding
            // write buffer) to the OS channel even after a timeout or failed detach.
            // The reverse lease includes pending opens. Releasing the channel
            // on cancellation before OpenComplete causes EXC_BAD_ACCESS in
            // IOBluetooth's coordinatorQueue on macOS 27.3.
            retain_delegate(&channel, &delegate);
            delegate.ivars().retain_until_closed(&channel);
            let pending = Some(Serial {
                channel,
                delegate,
                frames: Frames::new(m),
            });
            // On a worker thread the synchronous API can return kIOReturnError
            // before macOS delivers the completion. Pump the worker's run loop
            // for this attempt only; never issue a second open while it is pending.
            let serial = finish_open(
                status,
                pending,
                |s| {
                    remaining()?;
                    s.delegate.ivars().check()?;
                    Ok((s.delegate.ivars().opened.get().copied(), s.channel.isOpen()))
                },
                pump_run_loop,
                Duration::from_secs(10),
            )?;
            Ok(Box::new(serial) as Box<dyn Transport>)
        }
    })
}
impl Transport for Serial {
    fn write(&mut self, frame: &[u8]) -> Result<()> {
        self.write_with(frame, &unlimited)
    }
    fn write_with(&mut self, frame: &[u8], remaining: &Remaining<'_>) -> Result<()> {
        autoreleasepool(|_| {
            let timeout = remaining()?.min(Duration::from_secs(5));
            let start = Instant::now();
            let callback = self.delegate.ivars();
            callback.check()?;
            let len = u16::try_from(frame.len()).map_err(|_| ErrorKind::InvalidData)?;
            // SAFETY: all channel access is confined to this worker.
            if !unsafe { self.channel.isOpen() } {
                return Err(ErrorKind::NotConnected.into());
            }
            if len == 0 || len > unsafe { self.channel.getMTU() } {
                return Err(ErrorKind::InvalidInput.into());
            }
            let ptr = {
                let mut write = callback.write.lock().unwrap_or_else(|e| e.into_inner());
                if write.pending {
                    return Err(ErrorKind::ConnectionReset.into());
                }
                write.bytes.clear();
                write.bytes.extend_from_slice(frame);
                write.status = None;
                write.pending = true;
                write.bytes.as_mut_ptr().cast()
            };
            // SAFETY: the associated delegate owns the stable bytes through completion.
            // No lock spans a potentially reentrant Obj-C call; refcon is opaque.
            let status = unsafe { self.channel.writeAsync_length_refcon(ptr, len, ptr) };
            if status != 0 {
                callback
                    .write
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .pending = false;
                return check_status("writeAsync", status);
            }
            loop {
                remaining()?;
                callback.check()?;
                if let Some(status) = callback
                    .write
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .status
                {
                    return check_status("rfcommChannelWriteComplete", status);
                }
                if start.elapsed() >= timeout {
                    return Err(ErrorKind::TimedOut.into());
                }
                pump_run_loop();
            }
        })
    }
    fn read(&mut self) -> Result<Vec<u8>> {
        self.read_with(&unlimited)
    }
    fn read_with(&mut self, remaining: &Remaining<'_>) -> Result<Vec<u8>> {
        autoreleasepool(|_| {
            let timeout = remaining()?.min(Duration::from_secs(5));
            let start = Instant::now();
            let callback = self.delegate.ivars();
            loop {
                remaining()?;
                callback.check()?;
                if let Some(msg) = self.frames.take()? {
                    return Ok(msg);
                }
                if start.elapsed() >= timeout {
                    return Err(ErrorKind::TimedOut.into());
                }
                if callback.drain_into(&mut self.frames)? {
                    continue;
                }
                // SAFETY: the retained channel is confined to this worker.
                if !unsafe { self.channel.isOpen() } {
                    return Err(ErrorKind::NotConnected.into());
                }
                pump_run_loop();
            }
        })
    }
}
impl Drop for Serial {
    fn drop(&mut self) {
        self.delegate.ivars().close();
        autoreleasepool(|_| {
            // SAFETY: both objects remain retained. Leave the delegate installed
            // until native close releases its lease, including a late close.
            unsafe {
                self.channel.closeChannel();
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::TransportError;
    use objc2_foundation::NSObjectNSDelayedPerforming;

    #[test]
    fn queued_native_callback_runs_before_the_retired_delegate_is_released() {
        autoreleasepool(|_| {
            let target = DelegateGuard::new();
            let callback = target.0.clone();
            let weak = objc2::rc::Weak::from_retained(&callback);
            // SAFETY: the selector takes one nullable object. Foundation queues
            // it on this worker's run loop, rather than invoking it inline.
            unsafe {
                callback.performSelector_withObject_afterDelay(
                    objc2::sel!(rfcommChannelClosed:),
                    None,
                    0.0,
                );
            }
            assert!(!callback.ivars().native_closed.load(Ordering::Acquire));
            drop(target);
            assert!(callback.ivars().native_closed.load(Ordering::Acquire));
            drop(callback);
            assert!(weak.load().is_none());
        });
    }

    #[test]
    fn native_close_releases_the_open_pair_and_cannot_be_rearmed() {
        autoreleasepool(|_| {
            let target = DelegateGuard::new();
            let owner = NSObject::new();
            retain_delegate(&owner, &target);
            target.ivars().retain_until_closed(&owner);
            let weak_target = objc2::rc::Weak::from_retained(&target.0);
            let weak_owner = objc2::rc::Weak::from_retained(&owner);
            drop(owner);
            drop(target);
            let callback = weak_target.load().unwrap();
            assert!(weak_owner.load().is_some());
            // SAFETY: exercise the real native close selector, with no hardware.
            autoreleasepool(|_| unsafe {
                let _: () = msg_send![&*callback, rfcommChannelClosed: None::<&Channel>];
            });
            assert!(weak_owner.load().is_none());
            callback.ivars().retain_until_closed(&NSObject::new());
            assert!(callback.ivars().native_owner.lock().unwrap().is_none());
            drop(callback);
            assert!(weak_target.load().is_none());
        });
    }

    #[test]
    fn pending_channel_outlives_cancel_and_failure_releases_it_after_callback() {
        autoreleasepool(|_| {
            let target = DelegateGuard::new();
            let owner = NSObject::new();
            retain_delegate(&owner, &target);
            target.ivars().retain_until_closed(&owner);
            let weak_target = objc2::rc::Weak::from_retained(&target.0);
            let weak_owner = objc2::rc::Weak::from_retained(&owner);
            drop(owner);
            drop(target); // cancellation before OpenComplete
            assert!(weak_owner.load().is_some());
            autoreleasepool(|_| {
                let callback = weak_target.load().unwrap();
                unsafe {
                    let _: () = msg_send![&*callback, rfcommChannelOpenComplete: None::<&Channel>, status: 0x0ei32];
                }
                assert!(
                    weak_owner.load().is_some(),
                    "native caller still uses its channel"
                );
            });
            assert!(weak_owner.load().is_none());
            assert!(weak_target.load().is_none());
        });
    }

    #[test]
    fn pending_open_pumps_until_completion_and_retry_uses_a_fresh_delegate() {
        use std::rc::Rc;

        let stale = Rc::new(OnceLock::<i32>::new());
        let poll = |attempt: &Rc<OnceLock<i32>>| Ok((attempt.get().copied(), false));
        let timeout = finish_open(
            0,
            Some(stale.clone()),
            poll,
            || unreachable!(),
            Duration::ZERO,
        );
        assert_eq!(timeout.unwrap_err().kind(), ErrorKind::TimedOut);
        assert_eq!(Rc::strong_count(&stale), 1);

        let retry = Rc::new(OnceLock::new());
        let mut pumps = 0;
        let channel = finish_open(
            0,
            Some(retry.clone()),
            poll,
            || {
                pumps += 1;
                match pumps {
                    1 => stale.set(0x0e).unwrap(), // late failure from the timed out open
                    2 => retry.set(0).unwrap(),
                    _ => panic!("completion was ignored"),
                }
            },
            Duration::from_secs(10),
        )
        .unwrap();
        assert!(Rc::ptr_eq(&channel, &retry));
        assert_eq!(pumps, 2);
    }

    #[test]
    fn existing_channel_needs_no_callback_but_a_reported_failure_wins() {
        let existing = |completion| {
            finish_open(
                0,
                Some(()),
                |_| Ok((completion, true)),
                || unreachable!(),
                Duration::ZERO,
            )
        };
        existing(None).unwrap();
        let error = existing(Some(0x0e)).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::ConnectionRefused);
        assert!(error.to_string().contains("rfcommChannelOpenComplete"));
    }

    #[test]
    fn missing_channel_does_not_mask_an_immediate_open_error() {
        let start = |status| {
            finish_open::<()>(
                status,
                None,
                |_| unreachable!(),
                || unreachable!(),
                Duration::ZERO,
            )
            .unwrap_err()
        };
        assert_eq!(start(0).kind(), ErrorKind::NotConnected);
        assert_eq!(
            start(0xe000_02e2_u32 as i32).kind(),
            ErrorKind::PermissionDenied
        );
    }

    #[test]
    fn callback_keeps_a_burst_and_reply_but_permanently_rejects_a_lost_fragment() {
        use plugbay_protocols::huawei_freebuds as h;
        let callback = Callback::default();
        let mut frames = Frames::new(Model::HuaweiFreeBuds5i);
        let frame = h::frame(h::PUSH, &[(1, &[1; 7])]).unwrap();
        for _ in 0..1024 {
            for byte in frame.chunks(1) {
                callback.push(byte);
            }
        }
        let reply = h::frame(h::BATTERY, &[(1, &[55])]).unwrap();
        callback.push(&reply);
        for expected in std::iter::repeat_n(&frame, 1024).chain([&reply]) {
            loop {
                if let Some(data) = frames.take().unwrap() {
                    assert_eq!(&data, expected);
                    break;
                }
                assert!(callback.drain_into(&mut frames).unwrap());
            }
        }
        callback.push(&vec![0; MAX_QUEUED]);
        callback.push(&[1]);
        assert!(matches!(
            TransportError::from(callback.check().unwrap_err()),
            TransportError::Disconnected(_)
        ));
        assert!(callback.drain_into(&mut frames).is_err());
    }

    #[test]
    fn late_callbacks_after_timeout_or_cancellation_keep_the_native_target_alive() {
        autoreleasepool(|_| {
            for cancel in [false, true] {
                let target = DelegateGuard::new();
                let owner = NSObject::new();
                retain_delegate(&owner, &target);
                let weak = objc2::rc::Weak::from_retained(&target.0);
                let cancelled = Arc::new(AtomicBool::new(false));
                let remaining = operation(Some(cancelled.clone()));
                let result = finish_open(
                    0,
                    Some(target),
                    |d| {
                        remaining()?;
                        d.ivars().check()?;
                        Ok((d.ivars().opened.get().copied(), false))
                    },
                    || cancelled.store(true, Ordering::Release),
                    if cancel {
                        Duration::from_secs(10)
                    } else {
                        Duration::ZERO
                    },
                );
                assert_eq!(
                    result.err().unwrap().kind(),
                    if cancel {
                        ErrorKind::ConnectionAborted
                    } else {
                        ErrorKind::TimedOut
                    }
                );
                let delegate = weak.load().expect("the native owner is still alive");
                // SAFETY: invoke the real selectors with a permitted nil channel.
                unsafe {
                    let _: () = msg_send![&*delegate, rfcommChannelOpenComplete: None::<&Channel>, status: 0i32];
                }
                assert_eq!(
                    delegate.ivars().check().unwrap_err().kind(),
                    ErrorKind::NotConnected
                );
                delegate.ivars().push(&[5]);
                assert!(delegate.ivars().bytes.lock().unwrap().is_empty());
                drop(delegate);
                drop(owner);
                assert!(weak.load().is_none());
            }
        });
    }

    #[test]
    fn channel_close_before_open_completion_cannot_be_reversed_by_success() {
        autoreleasepool(|_| {
            let target = DelegateGuard::new();
            let callback = target.0.clone();
            let result = finish_open(
                0,
                Some(target),
                |d| {
                    d.ivars().check()?;
                    Ok((d.ivars().opened.get().copied(), false))
                },
                || unsafe {
                    let _: () = msg_send![&*callback, rfcommChannelClosed: None::<&Channel>];
                    let _: () = msg_send![&*callback, rfcommChannelOpenComplete: None::<&Channel>, status: 0i32];
                },
                Duration::from_secs(10),
            );
            assert_eq!(result.err().unwrap().kind(), ErrorKind::NotConnected);
            assert!(callback.ivars().closed.load(Ordering::Acquire));
        });
    }

    #[test]
    fn retry_after_failure_or_cancel_ignores_the_previous_delegate() {
        autoreleasepool(|_| {
            for cancelled in [false, true] {
                let target = DelegateGuard::new();
                let old = target.0.clone();
                let result = finish_open(
                    0,
                    Some(target),
                    |d| {
                        d.ivars().check()?;
                        if cancelled {
                            return Err(ErrorKind::ConnectionAborted.into());
                        }
                        Ok((d.ivars().opened.get().copied(), false))
                    },
                    || unsafe {
                        let _: () = msg_send![&*old, rfcommChannelOpenComplete: None::<&Channel>, status: 0x0ei32];
                    },
                    Duration::from_secs(10),
                );
                assert_eq!(
                    result.err().unwrap().kind(),
                    if cancelled {
                        ErrorKind::ConnectionAborted
                    } else {
                        ErrorKind::ConnectionRefused
                    }
                );
                let retry = DelegateGuard::new();
                let fresh = retry.0.clone();
                let retry = finish_open(0, Some(retry), |d| {
                    d.ivars().check()?;
                    Ok((d.ivars().opened.get().copied(), false))
                }, || unsafe {
                    let _: () = msg_send![&*old, rfcommChannelOpenComplete: None::<&Channel>, status: 0i32];
                    let _: () = msg_send![&*fresh, rfcommChannelOpenComplete: None::<&Channel>, status: 0i32];
                }, Duration::from_secs(10)).unwrap();
                assert_eq!(retry.ivars().opened.get(), Some(&0));
                assert_eq!(
                    old.ivars().check().unwrap_err().kind(),
                    ErrorKind::NotConnected
                );
            }
        });
    }

    #[test]
    fn pending_write_buffer_outlives_cancellation_and_only_its_refcon_completes_it() {
        autoreleasepool(|_| {
            let target = DelegateGuard::new();
            let owner = NSObject::new();
            retain_delegate(&owner, &target);
            let weak = objc2::rc::Weak::from_retained(&target.0);
            let ptr = {
                let mut write = target.ivars().write.lock().unwrap();
                write.bytes = vec![1, 2, 3];
                write.pending = true;
                write.bytes.as_mut_ptr().cast::<c_void>()
            };
            drop(target);
            let target = weak.load().unwrap();
            unsafe {
                let _: () = msg_send![&*target, rfcommChannelWriteComplete: None::<&Channel>, refcon: std::ptr::null_mut::<c_void>(), status: 0i32];
            }
            assert!(target.ivars().write.lock().unwrap().pending);
            unsafe {
                let _: () = msg_send![&*target, rfcommChannelWriteComplete: None::<&Channel>, refcon: ptr, status: 0i32];
            }
            let write = target.ivars().write.lock().unwrap();
            assert_eq!(write.bytes, [1, 2, 3]);
            assert!(!write.pending);
            assert_eq!(write.status, Some(0));
            drop(write);
            assert_eq!(
                target.ivars().check().unwrap_err().kind(),
                ErrorKind::NotConnected
            );
            drop(target);
            drop(owner);
            assert!(weak.load().is_none());
        });
    }

    #[test]
    fn io_bluetooth_keeps_operation_and_status_and_distinguishes_refusal() {
        let failure = |status| {
            TransportError::from(check_status("openRFCOMMChannelAsync", status as i32).unwrap_err())
        };
        let denied = failure(0xe000_02e2_u32);
        assert!(matches!(denied, TransportError::PermissionDenied(_)));
        assert!(
            denied
                .to_string()
                .contains("openRFCOMMChannelAsync: 0xe00002e2")
        );
        assert!(matches!(failure(0x0e), TransportError::DeviceRejected(_)));
        assert!(matches!(failure(0xe000_02d6), TransportError::Timeout(_)));
        assert!(matches!(
            failure(0xe000_02e3),
            TransportError::AdapterOff(_)
        ));
    }
}
