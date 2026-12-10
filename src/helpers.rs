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

// Takes `n` permits.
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

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn acquire_is_immediate_when_free() {
        let semaphore = Arc::new(Semaphore::new(5));
        let (_permit, waited) = acquire(&semaphore, 3).await;
        assert!(waited.is_none());
        assert_eq!(semaphore.available_permits(), 2);
    }

    #[tokio::test]
    async fn acquire_waits_until_permits_are_released() {
        let semaphore = Arc::new(Semaphore::new(2));
        let (held, _) = acquire(&semaphore, 2).await;

        let releaser = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(50)).await;
            drop(held);
        });
        let (_permit, waited) = acquire(&semaphore, 1).await;
        assert!(waited.expect("should have waited") >= Duration::from_millis(40));
        releaser.await.unwrap();
    }

    #[tokio::test]
    async fn receive_is_immediate_when_an_item_is_ready_and_none_when_closed() {
        let (tx, mut rx) = mpsc::channel(2);
        tx.send(1).await.unwrap();
        assert_eq!(receive(&mut rx).await, (Some(1), None));

        drop(tx);
        assert_eq!(receive(&mut rx).await, (None, None));
    }

    #[tokio::test]
    async fn receive_reports_the_wait() {
        let (tx, mut rx) = mpsc::channel(2);
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(50)).await;
            tx.send(7).await.unwrap();
        });
        let (item, waited) = receive(&mut rx).await;
        assert_eq!(item, Some(7));
        assert!(waited.expect("should have waited") >= Duration::from_millis(40));
    }

    #[tokio::test]
    async fn send_waits_only_when_the_channel_is_full() {
        let (tx, mut rx) = mpsc::channel(1);
        assert!(send(&tx, 1).await.unwrap().is_none());

        let drain = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(50)).await;
            rx.recv().await;
            rx
        });
        let waited = send(&tx, 2).await.unwrap();
        assert!(waited.expect("should have waited") >= Duration::from_millis(40));
        drain.await.unwrap();
    }

    #[tokio::test]
    async fn send_fails_when_the_channel_is_closed() {
        let (tx, rx) = mpsc::channel(1);
        drop(rx);
        assert!(send(&tx, 1).await.is_err());
    }

    #[test]
    fn blocking_send_waits_only_when_the_channel_is_full() {
        let (tx, mut rx) = mpsc::channel(1);
        assert!(blocking_send(&tx, 1).unwrap().is_none());

        let drain = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            rx.blocking_recv();
            rx
        });
        let waited = blocking_send(&tx, 2).unwrap();
        assert!(waited.expect("should have waited") >= Duration::from_millis(40));
        drain.join().unwrap();
    }
}
