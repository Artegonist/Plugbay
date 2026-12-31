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
    tx: SyncSender<Vec<u8>>,
    lost: AtomicBool,
}
impl Callback {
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
pub(super) fn open(id: &DeviceId, m: Model) -> Result<Box<dyn Transport>> {
    autoreleasepool(|_| {
        powered_adapter()?;
        let (tx, rx) = sync_channel(64);
        let delegate = Delegate::alloc().set_ivars(Callback {
            tx,
            lost: AtomicBool::new(false),
        });
        // SAFETY: init is called once, temporary pointers reference live values for each synchronous
        // call. The framework retains the channel and we own its delegate until closeChannel.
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
            let status = device.openRFCOMMChannelSync_withChannelID_delegate(
                Some(&mut channel),
                port,
                Some(&delegate),
            );
            check_status("openRFCOMMChannelSync", status)?;
            Ok(Box::new(Serial {
                channel: channel.ok_or_else(|| {
                    io::Error::new(ErrorKind::NotConnected, "IOBluetooth: RFCOMM не открыт")
                })?,
                delegate,
                rx,
                frames: Frames::new(m),
            }) as Box<dyn Transport>)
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
    fn lost_callback_fragment_permanently_invalidates_stream() {
        let (tx, rx) = sync_channel(1);
        let callback = Callback {
            tx,
            lost: AtomicBool::new(false),
        };
        callback.push(&[1]);
        callback.check().unwrap();
        callback.push(&[2]);
        assert_eq!(rx.recv().unwrap(), [1]);
        callback.push(&[3]);
        assert!(rx.try_recv().is_err());
        assert!(matches!(
            TransportError::from(callback.check().unwrap_err()),
            TransportError::Disconnected(_)
        ));
    }

    #[test]
    fn io_bluetooth_keeps_operation_and_status_and_distinguishes_refusal() {
        let failure = |status| {
            TransportError::from(check_status("openRFCOMMChannelSync", status as i32).unwrap_err())
        };
        let denied = failure(0xe000_02e2_u32);
        assert!(matches!(denied, TransportError::PermissionDenied(_)));
        assert!(
            denied
                .to_string()
                .contains("openRFCOMMChannelSync: 0xe00002e2")
        );
        assert!(matches!(failure(0x0e), TransportError::DeviceRejected(_)));
        assert!(matches!(failure(0xe000_02d6), TransportError::Timeout(_)));
        assert!(matches!(
            failure(0xe000_02e3),
            TransportError::AdapterOff(_)
        ));
    }
}
