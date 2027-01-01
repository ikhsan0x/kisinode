//! Connections of strangers who use HTTP. Each one takes memory, so they are limited, and
//! have to be quick enough.

use std::{
    io,
    net::SocketAddr,
    pin::Pin,
    sync::Arc,
    task::{Context, Poll},
    time::Duration,
};

use axum::{extract::connect_info::Connected, serve::IncomingStream};
use tokio::{
    io::{AsyncRead, AsyncWrite, ReadBuf},
    net::{TcpListener, TcpStream},
    sync::{OwnedSemaphorePermit, Semaphore},
    time::{Instant, Sleep},
};

use super::limit::{Place, Places};
use crate::network::is_shared;

/// Connections of all visitors together. Below the usual limit of 1,024 files per program.
const MAX_CONNECTIONS: usize = 600;
/// From one address, if it is known. Behind a proxy, all come from there, and it has its
/// own limits for visitors.
const MAX_CONNECTIONS_EACH: usize = 60;
/// Between two answers, or before the first one. A whole request has to arrive in this time.
/// WebSockets get a ping more often than that.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(75);
/// Whoever does not take so many bytes in this time does not get the rest of an answer.
const SLOWEST: (usize, Duration) = (64 * 1024, Duration::from_secs(20));

pub struct PublicListener {
    listener: TcpListener,
    all: Arc<Semaphore>,
    places: Arc<Places>,
    behind_proxy: bool,
}

impl PublicListener {
    pub fn new(listener: TcpListener, behind_proxy: bool) -> Self {
        Self {
            listener,
            all: Arc::new(Semaphore::new(MAX_CONNECTIONS)),
            places: Places::new(MAX_CONNECTIONS, MAX_CONNECTIONS_EACH),
            behind_proxy,
        }
    }

    /// For a page that is not for everybody, with the same patience for slow visitors.
    pub fn with_room_for(connections: usize, listener: TcpListener) -> Self {
        Self {
            all: Arc::new(Semaphore::new(connections)),
            ..Self::new(listener, true)
        }
    }
}

/// Who has opened a connection.
#[derive(Clone, Copy)]
pub struct Caller(pub SocketAddr);

impl Connected<IncomingStream<'_, PublicListener>> for Caller {
    fn connect_info(stream: IncomingStream<'_, PublicListener>) -> Self {
        Self(*stream.remote_addr())
    }
}

impl axum::serve::Listener for PublicListener {
    type Io = Connection<TcpStream>;
    type Addr = SocketAddr;

    async fn accept(&mut self) -> (Self::Io, Self::Addr) {
        loop {
            // The next one waits in the queue of the system until there is room
            let Ok(room) = self.all.clone().acquire_owned().await else {
                std::future::pending::<()>().await;
                continue;
            };
            let Ok((stream, address)) = self.listener.accept().await else {
                // Usually out of file descriptors. Give others time to close some
                tokio::time::sleep(Duration::from_secs(1)).await;
                continue;
            };
            let ip = address.ip();
            let place = if self.behind_proxy || is_shared(ip) {
                None
            } else if let Some(place) = self.places.take(ip) {
                Some(place)
            } else {
                continue;
            };
            return (Connection::new(stream, (room, place)), address);
        }
    }

    fn local_addr(&self) -> io::Result<SocketAddr> {
        self.listener.local_addr()
    }
}

/// Fails as soon as the other side is too slow.
pub struct Connection<S> {
    stream: S,
    /// When the last answer went out.
    answered: Instant,
    /// Since when an answer waits for the other side, and how much it has taken since.
    stuck: Option<(Instant, usize)>,
    /// Wakes the task up for the next check.
    alarm: Pin<Box<Sleep>>,
    _places: (OwnedSemaphorePermit, Option<Place>),
}

impl<S> Connection<S> {
    fn new(stream: S, places: (OwnedSemaphorePermit, Option<Place>)) -> Self {
        Self {
            stream,
            answered: Instant::now(),
            stuck: None,
            alarm: Box::pin(tokio::time::sleep(REQUEST_TIMEOUT)),
            _places: places,
        }
    }

    /// Makes sure that the task runs again at this time at the latest.
    fn wait_until<T>(&mut self, end: Instant, cx: &mut Context<'_>) -> Poll<io::Result<T>> {
        if self.alarm.deadline() > end || self.alarm.is_elapsed() {
            self.alarm.as_mut().reset(end);
        }
        match self.alarm.as_mut().poll(cx) {
            Poll::Ready(()) if Instant::now() >= end => Poll::Ready(Err(too_slow())),
            Poll::Ready(()) => {
                // It was set for something else
                self.alarm.as_mut().reset(end);
                match self.alarm.as_mut().poll(cx) {
                    Poll::Ready(()) => Poll::Ready(Err(too_slow())),
                    Poll::Pending => Poll::Pending,
                }
            }
            Poll::Pending => Poll::Pending,
        }
    }

    fn has_written(
        &mut self,
        written: Poll<io::Result<usize>>,
        cx: &mut Context<'_>,
    ) -> Poll<io::Result<usize>> {
        let now = Instant::now();
        if let Poll::Ready(Ok(len)) = written {
            self.answered = now;
            if let Some((_, taken)) = &mut self.stuck {
                *taken += len;
                if *taken >= SLOWEST.0 {
                    self.stuck = None;
                }
            }
            return Poll::Ready(Ok(len));
        }
        if written.is_ready() {
            return written;
        }
        let (since, _) = *self.stuck.get_or_insert((now, 0));
        self.wait_until(since + SLOWEST.1, cx)
    }
}

fn too_slow() -> io::Error {
    io::Error::new(io::ErrorKind::TimedOut, "the other side is too slow")
}

impl<S: AsyncRead + Unpin> AsyncRead for Connection<S> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let end = self.answered + REQUEST_TIMEOUT;
        if Instant::now() >= end {
            return Poll::Ready(Err(too_slow()));
        }
        if let Poll::Ready(read) = Pin::new(&mut self.stream).poll_read(cx, buffer) {
            return Poll::Ready(read);
        }
        self.wait_until(end, cx)
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for Connection<S> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        let written = Pin::new(&mut self.stream).poll_write(cx, bytes);
        self.has_written(written, cx)
    }

    fn poll_write_vectored(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        parts: &[io::IoSlice<'_>],
    ) -> Poll<io::Result<usize>> {
        let written = Pin::new(&mut self.stream).poll_write_vectored(cx, parts);
        self.has_written(written, cx)
    }

    fn is_write_vectored(&self) -> bool {
        self.stream.is_write_vectored()
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let flushed = Pin::new(&mut self.stream).poll_flush(cx);
        if flushed.is_ready() {
            // Everything is out
            self.stuck = None;
        }
        flushed
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_shutdown(cx)
    }
}

#[cfg(test)]
mod tests {
    use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};

    use super::*;

    fn connection(room: usize) -> (Connection<DuplexStream>, DuplexStream) {
        let (own, other) = tokio::io::duplex(room);
        let permit = Arc::new(Semaphore::new(1)).try_acquire_owned().unwrap();
        (Connection::new(own, (permit, None)), other)
    }

    /// Lets time pass without waiting for it.
    fn paused<F: Future>(test: F) -> F::Output {
        let mut runtime = tokio::runtime::Builder::new_current_thread();
        let runtime = runtime.enable_all().start_paused(true).build().unwrap();
        runtime.block_on(test)
    }

    #[test]
    fn a_request_has_to_arrive_in_time() {
        paused(async {
            // One byte after the other does not help
            let (mut own, mut other) = connection(1_000);
            tokio::spawn(async move {
                while other.write_all(b"x").await.is_ok() {
                    tokio::time::sleep(Duration::from_secs(5)).await;
                }
            });
            let started = Instant::now();
            let mut all = Vec::new();
            let error = own.read_to_end(&mut all).await.unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::TimedOut);
            assert_eq!(started.elapsed().as_secs(), REQUEST_TIMEOUT.as_secs());

            // After an answer, there is time for another one
            let (mut own, _other) = connection(1_000);
            tokio::time::sleep(Duration::from_secs(70)).await;
            own.write_all(b"answer").await.unwrap();
            let started = Instant::now();
            own.read_u8().await.unwrap_err();
            assert_eq!(started.elapsed().as_secs(), REQUEST_TIMEOUT.as_secs());
        });
    }

    #[test]
    fn an_answer_has_to_be_taken_in_time() {
        // Bytes per second, and whether that is enough
        for (speed, enough) in [(0, false), (1_000, false), (20_000, true)] {
            paused(async {
                let (mut own, mut other) = connection(1_000);
                tokio::spawn(async move {
                    let mut buffer = vec![0; (speed / 10).max(1)];
                    loop {
                        tokio::time::sleep(Duration::from_millis(100)).await;
                        if speed > 0 && other.read_exact(&mut buffer).await.is_err() {
                            break;
                        }
                    }
                });
                let sent = own.write_all(&vec![0; 1_000_000]).await;
                assert_eq!(sent.is_ok(), enough, "{speed}: {sent:?}");
            });
        }
    }
}
