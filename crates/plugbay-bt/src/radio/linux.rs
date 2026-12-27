use super::*;
use bluer::{
    Session,
    rfcomm::{Profile, ProfileHandle, Role, SocketAddr, Stream},
};
use plugbay_protocols::{huawei_freebuds, nothing_cmf_buds};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
pub const PLATFORM: &str = "Linux · BlueZ";

pub(super) fn scan() -> Result<Found> {
    wait(8, async {
        let session = Session::new().await.map_err(failed)?;
        let adapter = session.default_adapter().await.map_err(failed)?;
        if !adapter.is_powered().await.map_err(failed)? {
            return Err(io::ErrorKind::NotConnected.into());
        }
        let mut found = vec![];
        for address in adapter.device_addresses().await.map_err(failed)? {
            let d = adapter.device(address).map_err(failed)?;
            if d.is_paired().await.unwrap_or(false)
                && let Ok(Some(name)) = d.name().await
                && let Some(m) = model(&name)
                && m != Model::CmfWatch2Pro
            {
                found.push((DeviceId(address.to_string()), m));
            }
        }
        Ok(found)
    })
}
struct Serial {
    stream: Stream,
    _profile: Option<(ProfileHandle, Session)>,
    frames: Frames,
}
pub(super) fn open(id: &DeviceId, m: Model) -> Result<Box<dyn Transport>> {
    let addr = id.0.parse().map_err(failed)?;
    let (stream, profile) = wait(15, async {
        if m == Model::HuaweiFreeBuds5i {
            return Ok((
                Stream::connect(SocketAddr {
                    addr,
                    channel: huawei_freebuds::CHANNEL,
                })
                .await?,
                None,
            ));
        }
        let session = Session::new().await.map_err(failed)?;
        let d = session
            .default_adapter()
            .await
            .map_err(failed)?
            .device(addr)
            .map_err(failed)?;
        let uuid = Uuid::from_u128(nothing_cmf_buds::SERVICE);
        // BlueZ resolves the remote SDP channel and calls NewConnection before ConnectProfile returns.
        let mut profile = session
            .register_profile(Profile {
                uuid,
                role: Some(Role::Client),
                require_authentication: Some(true),
                ..Default::default()
            })
            .await
            .map_err(failed)?;
        let (_, socket) = tokio::try_join!(
            async { d.connect_profile(&uuid).await.map_err(failed) },
            async {
                while let Some(request) = profile.next().await {
                    if request.device() == addr {
                        return request.accept().map_err(failed);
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
        wait(5, self.stream.write_all(frame))
    }
    fn read(&mut self) -> Result<Vec<u8>> {
        wait(5, async {
            loop {
                if let Some(data) = self.frames.take()? {
                    return Ok(data);
                }
                if self.stream.read_buf(&mut self.frames.bytes).await? == 0 {
                    return Err(io::ErrorKind::UnexpectedEof.into());
                }
            }
        })
    }
}
