//! Offline diagnostic for peer replacement during an in-flight poll.

#[path = "../../../vendor/zeromq/src/fair_queue.rs"]
mod fair_queue;

use fair_queue::FairQueue;
use futures::{task::noop_waker_ref, Stream};
use std::{
    pin::Pin,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    task::{Context, Poll},
};

struct PeerStream {
    replace: Option<Box<dyn FnOnce() + Send>>,
    old_ends: bool,
    value: u8,
}

impl Stream for PeerStream {
    type Item = u8;

    fn poll_next(mut self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<Option<u8>> {
        if let Some(replace) = self.replace.take() {
            replace();
            if self.old_ends {
                Poll::Ready(None)
            } else {
                Poll::Pending
            }
        } else {
            Poll::Ready(Some(self.value))
        }
    }
}

fn exercise(old_ends: bool) -> (Poll<Option<(u8, u8)>>, bool) {
    let mut queue = FairQueue::<PeerStream, u8>::new(true);
    let disconnected = Arc::new(AtomicBool::new(false));
    let callback_flag = disconnected.clone();
    queue.set_on_disconnect(move |_| {
        callback_flag.store(true, Ordering::SeqCst);
    });
    let inner = queue.inner();
    let replacement_inner = inner.clone();
    inner.lock().insert(
        1,
        PeerStream {
            replace: Some(Box::new(move || {
                replacement_inner.lock().insert(
                    1,
                    PeerStream {
                        replace: None,
                        old_ends: false,
                        value: 2,
                    },
                );
            })),
            old_ends,
            value: 1,
        },
    );
    let mut context = Context::from_waker(noop_waker_ref());
    assert!(Pin::new(&mut queue).poll_next(&mut context).is_pending());
    let next = Pin::new(&mut queue).poll_next(&mut context);
    (next, disconnected.load(Ordering::SeqCst))
}

fn main() {
    let pending = exercise(false);
    let ended = exercise(true);
    println!(
        "old Pending: next={:?}, disconnect={}",
        pending.0, pending.1
    );
    println!("old ended: next={:?}, disconnect={}", ended.0, ended.1);
    assert_eq!(
        pending,
        (Poll::Ready(Some((1, 2))), false),
        "a replacement must survive completion of the old poll"
    );
    assert_eq!(
        ended,
        (Poll::Ready(Some((1, 2))), false),
        "old-stream termination must not disconnect the replacement"
    );
}
