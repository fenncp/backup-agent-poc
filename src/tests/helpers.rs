use crate::helpers::*;
use std::{sync::Arc, time::Duration};
use tokio::sync::{mpsc, Semaphore};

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
