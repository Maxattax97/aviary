use futures::{channel::mpsc, lock::Mutex, SinkExt};
use std::sync::Arc;

#[derive(Clone)]
struct SharedSender(Arc<Mutex<mpsc::Sender<u8>>>);
impl SharedSender {
    fn new(sender: mpsc::Sender<u8>) -> Self {
        Self(Arc::new(Mutex::new(sender)))
    }
    async fn send(&self, value: u8) -> Result<(), mpsc::SendError> {
        self.0.lock().await.send(value).await
    }
    fn try_send(&self, value: u8) -> Result<(), &'static str> {
        let Some(mut sender) = self.0.try_lock() else {
            return Err("busy");
        };
        sender
            .try_send(value)
            .map_err(|error| if error.is_full() { "full" } else { "closed" })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures::task::noop_waker;
    use std::{
        future::Future,
        task::{Context, Poll},
    };
    #[test]
    fn repeated_shared_handles_cannot_bypass_full_queue() {
        let (tx, mut rx) = mpsc::channel(1);
        let shared = SharedSender::new(tx);
        let mut accepted = 0;
        for _ in 0..100 {
            match shared.clone().try_send(1) {
                Ok(()) => accepted += 1,
                Err("full") => break,
                other => panic!("unexpected {other:?}"),
            }
        }
        assert!(accepted < 100);
        for _ in 0..100 {
            assert_eq!(shared.clone().try_send(1), Err("full"));
        }
        let mut drained = 0;
        while rx.try_recv().is_ok() {
            drained += 1;
        }
        assert_eq!(drained, accepted);
    }
    #[test]
    fn cancel_pending_send_releases_shared_sender() {
        let (tx, mut rx) = mpsc::channel(1);
        let shared = SharedSender::new(tx);
        while shared.try_send(1).is_ok() {}
        let waker = noop_waker();
        let mut cx = Context::from_waker(&waker);
        let mut pending = Box::pin(shared.send(2));
        assert!(matches!(pending.as_mut().poll(&mut cx), Poll::Pending));
        assert_eq!(shared.try_send(3), Err("busy"));
        drop(pending);
        assert_eq!(shared.try_send(3), Err("full"));
        while rx.try_recv().is_ok() {}
        assert!(shared.try_send(4).is_ok());
    }
    #[test]
    fn waiter_cancellation_does_not_strand_other_waiters() {
        let (tx, mut rx) = mpsc::channel(1);
        let shared = SharedSender::new(tx);
        while shared.try_send(1).is_ok() {}
        let waker = noop_waker();
        let mut cx = Context::from_waker(&waker);
        let mut first = Box::pin(shared.send(2));
        let mut second = Box::pin(shared.send(3));
        assert!(matches!(first.as_mut().poll(&mut cx), Poll::Pending));
        assert!(matches!(second.as_mut().poll(&mut cx), Poll::Pending));
        drop(first);
        while rx.try_recv().is_ok() {}
        assert!(matches!(second.as_mut().poll(&mut cx), Poll::Ready(Ok(()))));
        assert_eq!(rx.try_recv().expect("second send"), 3);
    }
    #[test]
    fn replacing_handle_does_not_retarget_old_pending_send() {
        let (old_tx, mut old_rx) = mpsc::channel(1);
        let old = SharedSender::new(old_tx);
        while old.try_send(1).is_ok() {}
        let (new_tx, mut new_rx) = mpsc::channel(1);
        let new = SharedSender::new(new_tx);
        let waker = noop_waker();
        let mut cx = Context::from_waker(&waker);
        let mut pending = Box::pin(old.send(2));
        assert!(matches!(pending.as_mut().poll(&mut cx), Poll::Pending));
        assert!(new.try_send(9).is_ok());
        assert_eq!(new_rx.try_recv().expect("new send"), 9);
        assert!(new_rx.try_recv().is_err());
        while old_rx.try_recv().is_ok() {}
        assert!(matches!(
            pending.as_mut().poll(&mut cx),
            Poll::Ready(Ok(()))
        ));
        assert_eq!(old_rx.try_recv().expect("old send"), 2);
    }
}

// An isolated retirement experiment. This does not make the backend's
// publication, receive callbacks or durable submission outcomes atomic.
#[cfg(test)]
mod retirement_experiment {
    use super::*;
    use futures::{channel::oneshot, future::BoxFuture, FutureExt};

    #[derive(Clone)]
    struct RetiringSender {
        shared: SharedSender,
        retire: Arc<std::sync::Mutex<Option<oneshot::Sender<()>>>>,
        retired: futures::future::Shared<BoxFuture<'static, ()>>,
    }

    #[derive(Debug, PartialEq)]
    enum Outcome {
        Queued,
        Retired,
        Unknown,
        Closed,
    }

    impl RetiringSender {
        fn new(sender: mpsc::Sender<u8>) -> Self {
            let (tx, rx) = oneshot::channel();
            let retired = async move {
                let _ = rx.await;
            }
            .boxed()
            .shared();
            Self {
                shared: SharedSender::new(sender),
                retire: Arc::new(std::sync::Mutex::new(Some(tx))),
                retired,
            }
        }

        fn retire(&self) {
            if let Some(tx) = self.retire.lock().expect("retirement lock").take() {
                let _ = tx.send(());
            }
        }

        async fn send(&self, value: u8) -> Outcome {
            let retired = self.retired.clone().fuse();
            let send = self.shared.send(value).fuse();
            futures::pin_mut!(retired, send);
            futures::select_biased! {
                () = retired => Outcome::Retired,
                result = send => {
                    if self.retired.clone().now_or_never().is_some() { Outcome::Unknown }
                    else if result.is_ok() { Outcome::Queued }
                    else { Outcome::Closed }
                },
            }
        }
    }

    #[test]
    fn retirement_cancels_a_blocked_old_send() {
        use std::{
            future::Future,
            task::{Context, Poll},
        };
        let (old_tx, mut old_rx) = mpsc::channel(1);
        let old = RetiringSender::new(old_tx);
        while old.shared.try_send(1).is_ok() {}
        let waker = futures::task::noop_waker();
        let mut cx = Context::from_waker(&waker);
        let mut pending = Box::pin(old.send(2));
        assert!(matches!(pending.as_mut().poll(&mut cx), Poll::Pending));
        old.retire();
        assert!(matches!(
            pending.as_mut().poll(&mut cx),
            Poll::Ready(Outcome::Retired)
        ));
        while let Ok(value) = old_rx.try_recv() {
            assert_ne!(value, 2);
        }
    }

    #[test]
    fn a_retired_session_does_not_start_a_new_send() {
        let (tx, mut rx) = mpsc::channel(1);
        let session = RetiringSender::new(tx);
        session.retire();
        assert_eq!(
            futures::executor::block_on(session.send(5)),
            Outcome::Retired
        );
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn retirement_is_observed_by_each_polled_waiter() {
        use std::{
            future::Future,
            task::{Context, Poll},
        };
        let (tx, mut rx) = mpsc::channel(1);
        let session = RetiringSender::new(tx);
        while session.shared.try_send(1).is_ok() {}
        let waker = futures::task::noop_waker();
        let mut cx = Context::from_waker(&waker);
        let mut first = Box::pin(session.send(2));
        let mut second = Box::pin(session.send(3));
        assert!(matches!(first.as_mut().poll(&mut cx), Poll::Pending));
        assert!(matches!(second.as_mut().poll(&mut cx), Poll::Pending));
        session.retire();
        assert!(matches!(
            first.as_mut().poll(&mut cx),
            Poll::Ready(Outcome::Retired)
        ));
        assert!(matches!(
            second.as_mut().poll(&mut cx),
            Poll::Ready(Outcome::Retired)
        ));
        while let Ok(value) = rx.try_recv() {
            assert_eq!(value, 1);
        }
    }
}
