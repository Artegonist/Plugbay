use super::*;
use bluer::{
    Session,
    rfcomm::{Profile, ProfileHandle, Role, SocketAddr, Stream},
};
use tokio::io::AsyncWriteExt;
pub const PLATFORM: &str = "Linux · BlueZ";

fn dbus_kind(name: &str) -> ErrorKind {
    match name {
        "org.freedesktop.DBus.Error.AccessDenied"
        | "org.bluez.Error.NotAuthorized"
        | "org.bluez.Error.NotPermitted" => ErrorKind::PermissionDenied,
        "org.freedesktop.DBus.Error.NoReply"
        | "org.freedesktop.DBus.Error.Timeout"
        | "org.bluez.Error.AuthenticationTimeout" => ErrorKind::TimedOut,
        "org.freedesktop.DBus.Error.UnknownObject" | "org.bluez.Error.DoesNotExist" => {
            ErrorKind::NotFound
        }
        "org.bluez.Error.AuthenticationRejected"
        | "org.bluez.Error.AuthenticationFailed"
        | "org.bluez.Error.Rejected" => ErrorKind::ConnectionRefused,
        "org.bluez.Error.NotReady" => ErrorKind::NetworkDown,
        "org.bluez.Error.NotConnected" => ErrorKind::NotConnected,
        "org.freedesktop.DBus.Error.Disconnected" => ErrorKind::NotConnected,
        "org.freedesktop.DBus.Error.ServiceUnknown"
        | "org.freedesktop.DBus.Error.NameHasNoOwner" => ErrorKind::AddrNotAvailable,
        _ => ErrorKind::Other,
    }
}

// btleplug wraps the Linux BLE backend in Error::Other, including D-Bus errors.
pub(super) fn ble_error_kind(source: &(dyn std::error::Error + 'static)) -> ErrorKind {
    use bluez_async::BluetoothError::*;
    match source.downcast_ref::<bluez_async::BluetoothError>() {
        Some(NoBluetoothAdapters) => ErrorKind::AddrNotAvailable,
        Some(DbusError(e)) => dbus_kind(e.name().unwrap_or_default()),
        Some(ServiceDiscoveryTimedOut) => ErrorKind::TimedOut,
        Some(UuidNotFound { .. } | UuidParseError(_) | FlagParseError(_)) => ErrorKind::InvalidData,
        _ => ErrorKind::Other,
    }
}

fn bluez_error(error: bluer::Error) -> io::Error {
    use bluer::{ErrorKind::*, InternalErrorKind};
    let kind = match &error.kind {
        NotAuthorized | NotPermitted => ErrorKind::PermissionDenied,
        AuthenticationRejected | AuthenticationFailed | AuthenticationCanceled => {
            ErrorKind::ConnectionRefused
        }
        AuthenticationTimeout => ErrorKind::TimedOut,
        NotReady => ErrorKind::NetworkDown,
        DoesNotExist | NotFound => ErrorKind::NotFound,
        InvalidLength | InvalidOffset | ServicesUnresolved => ErrorKind::InvalidData,
        NotSupported => ErrorKind::Unsupported,
        Internal(InternalErrorKind::Io(kind)) => *kind,
        Internal(InternalErrorKind::DBus(name)) => dbus_kind(name),
        _ => ErrorKind::Other,
    };
    io::Error::new(kind, error)
}

async fn powered_adapter(session: &Session) -> Result<bluer::Adapter> {
    let adapter = session.default_adapter().await.map_err(|error| {
        if error.kind == bluer::ErrorKind::NotFound {
            io::Error::new(ErrorKind::AddrNotAvailable, error)
        } else {
            bluez_error(error)
        }
    })?;
    let powered = adapter.is_powered().await.map_err(|e| {
        let error = bluez_error(e);
        if error.kind() == ErrorKind::NotFound {
            ErrorKind::AddrNotAvailable.into()
        } else {
            error
        }
    })?;
    if !powered {
        return Err(ErrorKind::NetworkDown.into());
    }
    Ok(adapter)
}

pub(super) fn scan(
    remaining: &Remaining<'_>,
    known: &mut HashMap<DeviceId, Option<Model>>,
    connected: &mut Vec<DeviceId>,
) -> Result<Found> {
    let peers = wait_with(8, remaining, async {
        let session = Session::new().await.map_err(bluez_error)?;
        let adapter = powered_adapter(&session).await?;
        let mut found = vec![];
        for address in adapter.device_addresses().await.map_err(bluez_error)? {
            let d = adapter.device(address).map_err(bluez_error)?;
            // A device can disappear between enumeration and the two D-Bus reads.
            // Skip only that device; propagate adapter and permission failures.
            let name = match async {
                if d.is_paired().await? {
                    d.name().await
                } else {
                    Ok(None)
                }
            }
            .await
            .map_err(bluez_error)
            {
                Err(e) if e.kind() == ErrorKind::NotFound => continue,
                result => result?,
            };
            if let Some(name) = name {
                let active = d.is_connected().await.map_err(bluez_error)?;
                let candidate = model(&name).is_none()
                    && active
                    && d.uuids()
                        .await
                        .map_err(bluez_error)?
                        .unwrap_or_default()
                        .contains(&Uuid::from_u128(plugbay_protocols::realme::SERVICE));
                found.push((DeviceId(address.to_string()), name, candidate, active));
            }
        }
        Ok(found)
    })?;
    let mut found = Vec::new();
    for (id, name, candidate, active) in peers {
        if let Some(m) = classic_model(&id, &name, candidate, known, remaining)?
            && !m.is_ble()
        {
            if active {
                connected.push(id.clone());
                found.insert(0, (id, m));
            } else {
                found.push((id, m));
            }
        }
    }
    Ok(found)
}
struct Serial {
    stream: Stream,
    _profile: Option<(ProfileHandle, Session)>,
    frames: Frames,
}
pub(super) fn open(
    id: &DeviceId,
    m: Model,
    remaining: &Remaining<'_>,
) -> Result<Box<dyn Transport>> {
    let addr =
        id.0.parse()
            .map_err(|e| io::Error::new(ErrorKind::NotFound, e))?;
    let (stream, profile) = wait_with(15, remaining, async {
        let session = Session::new().await.map_err(bluez_error)?;
        let adapter = powered_adapter(&session).await?;
        if let Some(channel) = m.rfcomm_channel() {
            return Ok((Stream::connect(SocketAddr { addr, channel }).await?, None));
        }
        let d = adapter.device(addr).map_err(bluez_error)?;
        let advertised = if m.protocol() == plugbay_core::Protocol::Soundcore {
            d.uuids().await.map_err(bluez_error)?.unwrap_or_default()
        } else {
            Default::default()
        };
        let uuid = Uuid::from_u128(crate::adapter::select_serial_service(
            m,
            advertised.into_iter().map(|uuid| uuid.as_u128()),
        )?);
        // BlueZ resolves the remote SDP channel and calls NewConnection before ConnectProfile returns.
        let mut profile = session
            .register_profile(Profile {
                uuid,
                role: Some(Role::Client),
                require_authentication: Some(true),
                ..Default::default()
            })
            .await
            .map_err(bluez_error)?;
        let (_, socket) = tokio::try_join!(
            async { d.connect_profile(&uuid).await.map_err(bluez_error) },
            async {
                while let Some(request) = profile.next().await {
                    if request.device() == addr {
                        return request.accept().map_err(bluez_error);
                    }
                }
                Err(io::ErrorKind::NotConnected.into())
            }
        )?;
        Ok((socket, Some((profile, session))))
    })?;
    Ok(Box::new(Serial {
        stream,
        _profile: profile,
        frames: Frames::new(m),
    }))
}
impl Transport for Serial {
    fn write(&mut self, frame: &[u8]) -> Result<()> {
        self.write_with(frame, &unlimited)
    }
    fn write_with(&mut self, frame: &[u8], remaining: &Remaining<'_>) -> Result<()> {
        wait_with(5, remaining, self.stream.write_all(frame))
    }
    fn read(&mut self) -> Result<Vec<u8>> {
        self.read_with(&unlimited)
    }
    fn read_with(&mut self, remaining: &Remaining<'_>) -> Result<Vec<u8>> {
        wait_with(
            5,
            remaining,
            read_serial(&mut self.stream, &mut self.frames),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::TransportError;

    #[test]
    fn bluez_distinguishes_refusal_from_permissions_and_recovers_wrapped_ble_errors() {
        let failure = |kind| {
            TransportError::from(bluez_error(bluer::Error {
                kind,
                message: String::new(),
            }))
        };
        assert!(matches!(
            failure(bluer::ErrorKind::NotAuthorized),
            TransportError::PermissionDenied(_)
        ));
        assert!(matches!(
            failure(bluer::ErrorKind::AuthenticationRejected),
            TransportError::DeviceRejected(_)
        ));
        let timeout = btleplug::Error::Other(Box::new(
            bluez_async::BluetoothError::ServiceDiscoveryTimedOut,
        ));
        assert!(matches!(
            TransportError::from(ble_error(timeout)),
            TransportError::Timeout(_)
        ));
    }
}
