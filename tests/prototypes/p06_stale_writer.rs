//! Injected into a temporary vendored backend by the diagnostic script.
#[cfg(all(test, feature = "tokio-runtime"))]
mod delayed_writer_diagnostic {
    use super::*;
    use futures::io::Cursor;
    use futures::AsyncWrite;
    use std::io;
    use std::pin::Pin;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::task::{Context, Poll, Waker};
    use std::time::Duration;
    use tokio::sync::Notify;

    struct DelayedFailure {
        started: Arc<Notify>,
        released: Arc<AtomicBool>,
        waker: Arc<Mutex<Option<Waker>>>,
    }
    impl AsyncWrite for DelayedFailure {
        fn poll_write(
            self: Pin<&mut Self>,
            cx: &mut Context<'_>,
            _: &[u8],
        ) -> Poll<io::Result<usize>> {
            if self.released.load(Ordering::SeqCst) {
                return Poll::Ready(Err(io::Error::new(
                    io::ErrorKind::BrokenPipe,
                    "injected old writer failure",
                )));
            }
            *self.waker.lock() = Some(cx.waker().clone());
            self.started.notify_one();
            Poll::Pending
        }
        fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
            Poll::Ready(Ok(()))
        }
        fn poll_close(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
            Poll::Ready(Ok(()))
        }
    }
    #[crate::async_rt::test]
    async fn old_writer_failure_removes_new_peer_diagnostic() {
        let backend = Arc::new(GenericSocketBackend::with_options(
            None,
            SocketType::ROUTER,
            SocketOptions::default(),
        ));
        let peer: PeerIdentity = "reused-identity".parse().expect("identity");
        let started = Arc::new(Notify::new());
        let released = Arc::new(AtomicBool::new(false));
        let waker = Arc::new(Mutex::new(None::<Waker>));
        let old_io = FramedIo::new(
            Box::new(Cursor::new(Vec::<u8>::new())),
            Box::new(DelayedFailure {
                started: started.clone(),
                released: released.clone(),
                waker: waker.clone(),
            }),
            Arc::new(SocketOptions::default()),
        );
        backend.clone().peer_connected(&peer, old_io).await;
        backend
            .send_to_peer(&peer, Message::Message("old-send".into()))
            .await
            .expect("queue old send");
        tokio::time::timeout(Duration::from_secs(2), started.notified())
            .await
            .expect("old writer entered poll");
        let new_io = FramedIo::new(
            Box::new(Cursor::new(Vec::<u8>::new())),
            Box::new(Cursor::new(Vec::<u8>::new())),
            Arc::new(SocketOptions::default()),
        );
        backend.clone().peer_connected(&peer, new_io).await;
        assert!(backend.peers.contains_sync(&peer));
        released.store(true, Ordering::SeqCst);
        waker.lock().take().expect("old writer waker").wake();
        tokio::time::timeout(Duration::from_secs(2), async {
            while backend.peers.contains_sync(&peer) {
                tokio::task::yield_now().await;
            }
        })
        .await
        .expect("old writer removed replacement");
        assert!(
            !backend.peers.contains_sync(&peer),
            "diagnostic reproduces replacement removal"
        );
    }
}
