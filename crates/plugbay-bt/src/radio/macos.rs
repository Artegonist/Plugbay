use super::*;
use objc2::{
    AnyThread, DefinedClass, define_class, msg_send,
    rc::{Retained, autoreleasepool},
};
use objc2_foundation::{NSDate, NSObject, NSObjectProtocol, NSRunLoop, NSString};
use objc2_io_bluetooth::{
    IOBluetoothDevice as Device, IOBluetoothRFCOMMChannel as Channel, IOBluetoothSDPUUID,
};
use plugbay_protocols::{huawei_freebuds, nothing_cmf_buds};
use std::{
    ffi::c_void,
    sync::mpsc::{Receiver, SyncSender, sync_channel},
    time::Instant,
};
pub const PLATFORM: &str = "macOS · IOBluetooth";

fn pump_run_loop() {
    autoreleasepool(|_| {
        NSRunLoop::currentRunLoop().runUntilDate(&NSDate::dateWithTimeIntervalSinceNow(0.01))
    });
}

fn cmf_port(device: &Device) -> Result<u8> {
    // SAFETY: performSDPQuery explicitly permits a nil callback target. Wait for the
    // services timestamp to advance, so no callback can outlive a timed-out query.
    unsafe {
        let previous = device.getLastServicesUpdate();
        if device.performSDPQuery(None) != 0 {
            return Err(failed(()));
        }
        let start = Instant::now();
        while device.getLastServicesUpdate() == previous {
            if start.elapsed() >= Duration::from_secs(10) {
                return Err(io::ErrorKind::TimedOut.into());
            }
            pump_run_loop();
        }
        let bytes = nothing_cmf_buds::SERVICE.to_be_bytes();
        let uuid = IOBluetoothSDPUUID::uuidWithBytes_length(bytes.as_ptr().cast(), 16)
            .ok_or_else(|| failed(()))?;
        let record = device
            .getServiceRecordForUUID(Some(&uuid))
            .ok_or(io::ErrorKind::NotFound)?;
        let mut port = 0;
        if record.getRFCOMMChannelID(&mut port) != 0 || !(1..=30).contains(&port) {
            return Err(failed(()));
        }
        Ok(port)
    }
}

pub(super) fn scan() -> Result<Found> {
    autoreleasepool(|_| {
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
                        && m != Model::CmfWatch2Pro
                    {
                        found.push((DeviceId(address.to_string()), m));
                    }
                }
            }
        }
        Ok(found)
    })
}

define_class!(
    // SAFETY: NSObject has no additional subclassing requirements. No references to the
    // callback buffer escape; the channel and delegate are retained together by Serial.
    #[unsafe(super=NSObject)]
    #[name="PlugbaySerialDelegate"]
    #[ivars=SyncSender<Vec<u8>>]
    struct Delegate;
    unsafe impl NSObjectProtocol for Delegate {}
    impl Delegate {
        // SAFETY: matches the IOBluetoothRFCOMMChannelDelegate selector ABI.
        #[unsafe(method(rfcommChannelData:data:length:))]
        unsafe fn receive(&self,_channel:&Channel,ptr:*mut c_void,len:usize){
            if !ptr.is_null() && (1..=16384).contains(&len){
                // SAFETY: IOBluetooth keeps this buffer valid for the duration of the callback.
                let bytes=unsafe{std::slice::from_raw_parts(ptr.cast::<u8>(),len)};
                let _=self.ivars().try_send(bytes.to_vec());
            }
        }
    }
);
struct Serial {
    channel: Retained<Channel>,
    _delegate: Retained<Delegate>,
    rx: Receiver<Vec<u8>>,
    frames: Frames,
}
pub(super) fn open(id: &DeviceId, m: Model) -> Result<Box<dyn Transport>> {
    autoreleasepool(|_| {
        let (tx, rx) = sync_channel(64);
        let delegate = Delegate::alloc().set_ivars(tx);
        // SAFETY: init is called once, temporary pointers reference live values for each synchronous
        // call. The framework retains the channel and we own its delegate until closeChannel.
        unsafe {
            let delegate: Retained<Delegate> = msg_send![super(delegate), init];
            let device = Device::deviceWithAddressString(Some(&NSString::from_str(&id.0)))
                .ok_or_else(|| failed(()))?;
            let port = if m == Model::CmfBuds2Pro {
                cmf_port(&device)?
            } else {
                huawei_freebuds::CHANNEL
            };
            let mut channel = None;
            if device.openRFCOMMChannelSync_withChannelID_delegate(
                Some(&mut channel),
                port,
                Some(&delegate),
            ) != 0
            {
                return Err(failed(()));
            }
            Ok(Box::new(Serial {
                channel: channel.ok_or_else(|| failed(()))?,
                _delegate: delegate,
                rx,
                frames: Frames::new(m),
            }) as Box<dyn Transport>)
        }
    })
}
impl Transport for Serial {
    fn write(&mut self, frame: &[u8]) -> Result<()> {
        let mut data = frame.to_vec();
        let len = u16::try_from(data.len()).map_err(failed)?;
        // SAFETY: writeSync finishes using the owned bytes before returning.
        if unsafe { self.channel.writeSync_length(data.as_mut_ptr().cast(), len) } != 0 {
            return Err(failed(()));
        }
        Ok(())
    }
    fn read(&mut self) -> Result<Vec<u8>> {
        let start = Instant::now();
        loop {
            if let Some(msg) = self.frames.take()? {
                return Ok(msg);
            }
            if start.elapsed() >= Duration::from_secs(5) {
                return Err(io::ErrorKind::TimedOut.into());
            }
            if let Ok(chunk) = self.rx.try_recv() {
                self.frames.bytes.extend(chunk);
                continue;
            }
            // SAFETY: the retained channel is confined to this worker.
            if !unsafe { self.channel.isOpen() } {
                return Err(failed(()));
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
