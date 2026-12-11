// Small channel and semaphore helpers shared by the stages.
// Each returns how long it waited, or None if it didn't have to wait.

use std::{sync::Arc, time::Duration};

use tokio::{
    sync::{
        mpsc::{self, error::SendError, Receiver, Sender},
        OwnedSemaphorePermit, Semaphore,
    },
    time::Instant,
};

pub async fn acquire(semaphore: &Arc<Semaphore>, n: u32) -> (OwnedSemaphorePermit, Option<Duration>) {
    if let Ok(permit) = semaphore.clone().try_acquire_many_owned(n) {
        return (permit, None);
    }
    let start = Instant::now();
    let permit = semaphore.clone().acquire_many_owned(n).await.expect("Semaphore closed");
    (permit, Some(start.elapsed()))
}

// Receives the next item. The item is None when the channel is closed and empty.
pub async fn receive<T>(rx: &mut Receiver<T>) -> (Option<T>, Option<Duration>) {
    match rx.try_recv() {
        Ok(item) => (Some(item), None),
        Err(mpsc::error::TryRecvError::Disconnected) => (None, None),
        Err(mpsc::error::TryRecvError::Empty) => {
            let start = Instant::now();
            let item = rx.recv().await;
            (item, Some(start.elapsed()))
        }
    }
}

// Sends an item. Fails if the channel is closed.
pub async fn send<T>(tx: &Sender<T>, item: T) -> Result<Option<Duration>, SendError<T>> {
    match tx.try_send(item) {
        Ok(()) => Ok(None),
        Err(e) => {
            let start = Instant::now();
            tx.send(e.into_inner()).await?;
            Ok(Some(start.elapsed()))
        }
    }
}

// Same as send, for blocking threads
pub fn blocking_send<T>(tx: &Sender<T>, item: T) -> Result<Option<Duration>, SendError<T>> {
    match tx.try_send(item) {
        Ok(()) => Ok(None),
        Err(e) => {
            let start = Instant::now();
            tx.blocking_send(e.into_inner())?;
            Ok(Some(start.elapsed()))
        }
    }
}
