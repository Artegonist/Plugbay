//! Read-only HAL preflight. A bundle on disk does not mean coreaudiod loaded it.
use plugbay_bt::Action;
use plugbay_core::{AudioCodec, Command, Snapshot};
use std::{ffi::c_void, path::Path, ptr};

pub const INSTALL_COMMAND: &str = "sudo sh \"/Applications/Plugbay.app/Contents/Resources/install-audio-driver.sh\" \"/Applications/Plugbay.app\"";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DriverStatus {
    Ready,
    Missing,
    RestartRequired,
}
impl DriverStatus {
    pub fn help(self) -> Option<&'static str> {
        match self {
            Self::Ready => None,
            Self::Missing => Some(
                "Для LHDC V5 установите аудиодрайвер Plugbay и перезагрузите Mac. Текущее Bluetooth-соединение сохранено.",
            ),
            Self::RestartRequired => Some(
                "Драйвер Plugbay установлен, но не загружен CoreAudio. Перезагрузите Mac перед выбором LHDC V5. Текущее Bluetooth-соединение сохранено.",
            ),
        }
    }
}

#[repr(C)]
struct Property {
    selector: u32,
    scope: u32,
    element: u32,
}
#[link(name = "CoreAudio", kind = "framework")]
unsafe extern "C" {
    fn AudioObjectGetPropertyData(
        object: u32,
        property: *const Property,
        qualifier_size: u32,
        qualifier: *const c_void,
        size: *mut u32,
        data: *mut c_void,
    ) -> i32;
    fn AudioObjectHasProperty(object: u32, property: *const Property) -> u8;
}
#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFStringCreateWithCString(
        allocator: *const c_void,
        bytes: *const i8,
        encoding: u32,
    ) -> *const c_void;
    fn CFRelease(object: *const c_void);
}

pub fn driver_status() -> DriverStatus {
    let mut property = Property {
        selector: u32::from_be_bytes(*b"bidp"),
        scope: u32::from_be_bytes(*b"glob"),
        element: 0,
    };
    let mut plugin = 0u32;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: the CFString and fixed-size output stay live for this synchronous
    // CoreAudio call; the owned CFString is released exactly once afterwards.
    let ready = unsafe {
        let bundle = CFStringCreateWithCString(
            ptr::null(),
            c"local.plugbay.audio.driver".as_ptr(),
            0x08000100,
        );
        if bundle.is_null() {
            false
        } else {
            let status = AudioObjectGetPropertyData(
                1,
                &property,
                size_of_val(&bundle) as u32,
                ptr::from_ref(&bundle).cast(),
                &mut size,
                ptr::from_mut(&mut plugin).cast(),
            );
            CFRelease(bundle);
            property.selector = u32::from_be_bytes(*b"aptc"); // VirtualDeviceProtocol.h presence protocol.
            status == 0 && plugin != 0 && AudioObjectHasProperty(plugin, &property) != 0
        }
    };
    if ready {
        DriverStatus::Ready
    } else if Path::new("/Library/Audio/Plug-Ins/HAL/PlugbayAudio.driver").exists() {
        DriverStatus::RestartRequired
    } else {
        DriverStatus::Missing
    }
}

pub fn validate_codec_action(
    action: &Action,
    state: &Snapshot,
    demo: bool,
    owns_audio: bool,
) -> Result<(), String> {
    validate_with_status(action, state, demo, owns_audio, driver_status)
}

fn validate_with_status(
    action: &Action,
    state: &Snapshot,
    demo: bool,
    owns_audio: bool,
    status: impl FnOnce() -> DriverStatus,
) -> Result<(), String> {
    let Action::Request(id, Command::Codec(codec)) = action else {
        return Ok(());
    };
    if demo
        || state
            .devices
            .iter()
            .find(|d| d.id == *id)
            .and_then(|d| d.codec.as_ref())
            .is_some_and(|info| info.current == *codec)
    {
        return Ok(());
    }
    if owns_audio {
        return Err(
            "Сначала верните звук macOS в меню HD-аудио Plugbay, затем меняйте кодек наушников."
                .into(),
        );
    }
    if *codec == AudioCodec::LhdcV5
        && let Some(message) = status().help()
    {
        return Err(message.into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use plugbay_core::DeviceId;
    #[test]
    fn codec_preflight_preserves_the_link_until_hal_is_loaded() {
        let manager = plugbay_bt::DeviceManager::new(true).unwrap();
        let id = DeviceId("mock-realme-buds-air-8-pro".into());
        let action = |codec| Action::Request(id.clone(), Command::Codec(codec));
        for status in [DriverStatus::Missing, DriverStatus::RestartRequired] {
            assert!(
                validate_with_status(
                    &action(AudioCodec::LhdcV5),
                    &manager.snapshot,
                    false,
                    false,
                    || status
                )
                .is_err()
            );
            assert!(
                validate_with_status(
                    &action(AudioCodec::Sbc),
                    &manager.snapshot,
                    false,
                    false,
                    || status
                )
                .is_ok()
            );
        }
        assert!(
            validate_with_status(
                &action(AudioCodec::LhdcV5),
                &manager.snapshot,
                false,
                false,
                || DriverStatus::Ready
            )
            .is_ok()
        );
        assert!(
            validate_with_status(
                &action(AudioCodec::LhdcV5),
                &manager.snapshot,
                true,
                false,
                || DriverStatus::Missing
            )
            .is_ok()
        );
        assert!(
            validate_with_status(
                &action(AudioCodec::Sbc),
                &manager.snapshot,
                false,
                true,
                || DriverStatus::Ready
            )
            .is_err()
        );
        // Reselecting the read-back codec is a protocol no-op, including without HAL.
        assert!(
            validate_with_status(
                &action(AudioCodec::Aac),
                &manager.snapshot,
                false,
                false,
                || panic!("no HAL lookup for a no-op")
            )
            .is_ok()
        );
    }
}
