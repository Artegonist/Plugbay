use axum_server::accept::Accept;
use std::{
    future::{Ready, ready},
    io,
    pin::Pin,
    sync::Arc,
    task::{Context, Poll},
};
use tokio::{
    io::{AsyncRead, AsyncWrite, ReadBuf},
    net::TcpStream,
    sync::{OwnedSemaphorePermit, Semaphore},
};

// The HTTP request limit does not cover TLS handshakes or idle connections.
// Share this budget across all of the receiver's local interface listeners.
#[derive(Clone)]
pub(super) struct Connections(Arc<Semaphore>);
impl Connections {
    pub(super) fn new(limit: usize) -> Self {
        Self(Arc::new(Semaphore::new(limit)))
    }
}
pub(super) struct Stream {
    inner: TcpStream,
    _permit: OwnedSemaphorePermit,
}
impl<S> Accept<TcpStream, S> for Connections {
    type Stream = Stream;
    type Service = S;
    type Future = Ready<io::Result<(Stream, S)>>;

    fn accept(&self, inner: TcpStream, service: S) -> Self::Future {
        // Reject immediately rather than spawning tasks waiting for a permit.
        ready(
            self.0
                .clone()
                .try_acquire_owned()
                .map(|permit| {
                    (
                        Stream {
                            inner,
                            _permit: permit,
                        },
                        service,
                    )
                })
                .map_err(|_| io::ErrorKind::ConnectionRefused.into()),
        )
    }
}
impl AsyncRead for Stream {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_read(cx, buf)
    }
}
impl AsyncWrite for Stream {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.inner).poll_write(cx, bytes)
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(cx)
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
    };

    #[tokio::test]
    async fn connections_share_a_budget_forward_io_and_release_capacity_on_drop() {
        let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let address = listener.local_addr().unwrap();
        let limit = Connections::new(1);
        let other_listener = limit.clone();
        let mut client = TcpStream::connect(address).await.unwrap();
        let (peer, _) = listener.accept().await.unwrap();
        let (mut accepted, ()) = limit.accept(peer, ()).await.unwrap();
        client.write_all(b"hello").await.unwrap();
        let mut bytes = [0; 5];
        accepted.read_exact(&mut bytes).await.unwrap();
        assert_eq!(&bytes, b"hello");
        let second_client = TcpStream::connect(address).await.unwrap();
        let (second, _) = listener.accept().await.unwrap();
        assert!(
            matches!(other_listener.accept(second, ()).await, Err(e) if e.kind() == io::ErrorKind::ConnectionRefused)
        );
        drop(second_client);
        drop(accepted);
        let _third_client = TcpStream::connect(address).await.unwrap();
        let (third, _) = listener.accept().await.unwrap();
        assert!(other_listener.accept(third, ()).await.is_ok());
    }
}
