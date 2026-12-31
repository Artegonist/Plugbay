use super::*;
use objc2::{
    AnyThread, DefinedClass, define_class, msg_send,
    rc::{Retained, autoreleasepool},
};
use objc2_foundation::{NSArray, NSDate, NSObject, NSObjectProtocol, NSRunLoop, NSString};
use objc2_io_bluetooth::{
    BluetoothHCIPowerState, IOBluetoothDevice as Device, IOBluetoothHostController,
    IOBluetoothRFCOMMChannel as Channel, IOBluetoothSDPDataElement, IOBluetoothSDPServiceRecord,
    IOBluetoothSDPUUID,
};
use std::{
    ffi::c_void,
    sync::{
        OnceLock,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, SyncSender, sync_channel},
    },
    time::Instant,
};
pub const PLATFORM: &str = "macOS · IOBluetooth";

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
        0xe000_02cd | 0xe000_02d7 | 0x02 => ErrorKind::NotConnected,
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

fn sdp_port(device: &Device, model: Model) -> Result<u8> {
    // SAFETY: performSDPQuery explicitly permits a nil callback target. Wait for the
    // services timestamp to advance, so no callback can outlive a timed-out query.
    unsafe {
        let previous = device.getLastServicesUpdate();
        check_status("performSDPQuery", device.performSDPQuery(None))?;
        let start = Instant::now();
        while device.getLastServicesUpdate() == previous {
            if start.elapsed() >= Duration::from_secs(10) {
                return Err(io::ErrorKind::TimedOut.into());
            }
            pump_run_loop();
        }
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

pub(super) fn scan() -> Result<Found> {
    autoreleasepool(|_| {
        powered_adapter()?;
        let mut found = vec![];
        // SAFETY: pairedDevices returns an NSArray; check the class before using each entry.
        unsafe {
            if let Some(peers) = Device::pairedDevices() {
                for item in peers.iter() {
                    let Some(device) = item.downcast_ref::<Device>() else {
                        continue;
                    };
                    if let (Some(name), Some(address)) =
                        (device.nameOrAddress(), device.addressString())
                        && let Some(m) = model(&name.to_string())
                        && !m.is_ble()
                    {
                        found.push((DeviceId(address.to_string()), m));
                    }
                }
            }
        }
        Ok(found)
    })
}

struct Callback {
    opened: OnceLock<i32>,
    tx: SyncSender<Vec<u8>>,
    lost: AtomicBool,
}
impl Callback {
    fn new() -> (Self, Receiver<Vec<u8>>) {
        // One run-loop turn can deliver a whole burst, ACK and reply before
        // the next read. Size for one callback per frame, still fail on loss.
        let (tx, rx) = sync_channel(plugbay_protocols::drivers::REPLY_WINDOW);
        let callback = Self {
            opened: OnceLock::new(),
            tx,
            lost: AtomicBool::new(false),
        };
        (callback, rx)
    }

    fn push(&self, bytes: &[u8]) {
        if !self.lost.load(Ordering::Acquire) && self.tx.try_send(bytes.to_vec()).is_err() {
            self.lost.store(true, Ordering::Release);
        }
    }
    fn check(&self) -> Result<()> {
        // A missing fragment invalidates the entire stream, even if later bytes look valid.
        if self.lost.load(Ordering::Acquire) {
            return Err(ErrorKind::ConnectionReset.into());
        }
        Ok(())
    }
}

define_class!(
    // SAFETY: NSObject has no additional subclassing requirements. No references to the
    // callback buffer escape; the channel and delegate are retained together by Serial.
    #[unsafe(super=NSObject)]
    #[name="PlugbaySerialDelegate"]
    #[ivars=Callback]
    struct Delegate;
    unsafe impl NSObjectProtocol for Delegate {}
    impl Delegate {
        // SAFETY: the SDK passes a nullable channel and an IOReturn (signed 32 bits).
        #[unsafe(method(rfcommChannelOpenComplete:status:))]
        unsafe fn opened(&self, _channel: Option<&Channel>, status: i32) {
            let _ = self.ivars().opened.set(status);
        }
        // SAFETY: matches the IOBluetoothRFCOMMChannelDelegate selector ABI.
        #[unsafe(method(rfcommChannelData:data:length:))]
        unsafe fn receive(&self,_channel:&Channel,ptr:*mut c_void,len:usize){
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
struct Serial {
    channel: Retained<Channel>,
    delegate: Retained<Delegate>,
    rx: Receiver<Vec<u8>>,
    frames: Frames,
}

// A successful start can mean either a pending open or an existing channel.
// Keep ownership here so even a failed open drops the channel before a retry.
fn finish_open<T>(
    status: i32,
    channel: Option<T>,
    mut poll: impl FnMut(&T) -> (Option<i32>, bool),
    mut pump: impl FnMut(),
    timeout: Duration,
) -> Result<T> {
    check_status("openRFCOMMChannelAsync", status)?;
    let channel = channel
        .ok_or_else(|| io::Error::new(ErrorKind::NotConnected, "IOBluetooth: RFCOMM не открыт"))?;
    let started = Instant::now();
    loop {
        let (completion, is_open) = poll(&channel);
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

pub(super) fn open(id: &DeviceId, m: Model) -> Result<Box<dyn Transport>> {
    autoreleasepool(|_| {
        powered_adapter()?;
        let (callback, rx) = Callback::new();
        let delegate = Delegate::alloc().set_ivars(callback);
        // SAFETY: init runs once. The out parameter is valid for the duration of the
        // method call; Serial retains the channel and delegate until closeChannel.
        unsafe {
            let delegate: Retained<Delegate> = msg_send![super(delegate), init];
            let device = Device::deviceWithAddressString(Some(&NSString::from_str(&id.0)))
                .ok_or(ErrorKind::NotFound)?;
            let port = if let Some(channel) = m.rfcomm_channel() {
                channel
            } else {
                sdp_port(&device, m)?
            };
            let mut channel = None;
            let status = device.openRFCOMMChannelAsync_withChannelID_delegate(
                Some(&mut channel),
                port,
                Some(&delegate),
            );
            let pending = channel.map(|channel| Serial {
                channel,
                delegate,
                rx,
                frames: Frames::new(m),
            });
            // On a worker thread the synchronous API can return kIOReturnError
            // before macOS delivers the completion. Pump the worker's run loop
            // for this attempt only; never issue a second open while it is pending.
            let serial = finish_open(
                status,
                pending,
                |s| (s.delegate.ivars().opened.get().copied(), s.channel.isOpen()),
                || {
                    pump_run_loop();
                    std::thread::sleep(Duration::from_millis(2));
                },
                Duration::from_secs(10),
            )?;
            Ok(Box::new(serial) as Box<dyn Transport>)
        }
    })
}
impl Transport for Serial {
    fn write(&mut self, frame: &[u8]) -> Result<()> {
        self.delegate.ivars().check()?;
        let mut data = frame.to_vec();
        let len =
            u16::try_from(data.len()).map_err(|e| io::Error::new(ErrorKind::InvalidData, e))?;
        // SAFETY: writeSync finishes using the owned bytes before returning.
        let status = unsafe { self.channel.writeSync_length(data.as_mut_ptr().cast(), len) };
        check_status("writeSync", status)
    }
    fn read(&mut self) -> Result<Vec<u8>> {
        let start = Instant::now();
        loop {
            self.delegate.ivars().check()?;
            if let Some(msg) = self.frames.take()? {
                return Ok(msg);
            }
            if start.elapsed() >= Duration::from_secs(5) {
                return Err(io::ErrorKind::TimedOut.into());
            }
            if let Ok(chunk) = self.rx.try_recv() {
                self.frames.push(&chunk)?;
                continue;
            }
            // SAFETY: the retained channel is confined to this worker.
            if !unsafe { self.channel.isOpen() } {
                return Err(io::Error::new(
                    ErrorKind::NotConnected,
                    "IOBluetooth: RFCOMM закрыт",
                ));
            }
            pump_run_loop();
        }
    }
}
impl Drop for Serial {
    fn drop(&mut self) {
        // SAFETY: unregister before releasing the retained delegate.
        unsafe {
            self.channel.setDelegate(None);
            self.channel.closeChannel();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::TransportError;

    #[test]
    fn pending_open_pumps_until_completion_and_retry_uses_a_fresh_delegate() {
        use std::rc::Rc;

        let stale = Rc::new(OnceLock::<i32>::new());
        let poll = |attempt: &Rc<OnceLock<i32>>| (attempt.get().copied(), false);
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
                |_| (completion, true),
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
        let (callback, rx) = Callback::new();
        for seq in 0..64 {
            callback.push(&[seq]);
        }
        callback.push(b"ack");
        callback.push(b"reply");
        callback.check().unwrap();
        for seq in 0..64 {
            assert_eq!(rx.try_recv().unwrap(), [seq]);
        }
        assert_eq!(rx.try_recv().unwrap(), b"ack");
        assert_eq!(rx.try_recv().unwrap(), b"reply");

        for _ in 0..=plugbay_protocols::drivers::REPLY_WINDOW {
            callback.push(&[1]);
        }
        rx.try_iter().for_each(drop);
        callback.push(&[2]);
        assert!(rx.try_recv().is_err());
        assert!(matches!(
            TransportError::from(callback.check().unwrap_err()),
            TransportError::Disconnected(_)
        ));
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
