// btleplug Source Code File
//
// Copyright 2020 Nonpolynomial. All rights reserved.
//
// Licensed under the BSD 3-Clause license. See LICENSE file in the project root
// for full license information.

use crate::api::ValueNotification;
use futures::stream::{Stream, StreamExt};
use std::pin::Pin;
use tokio::sync::broadcast::Receiver;
use tokio_stream::wrappers::BroadcastStream;

pub fn notifications_stream_from_broadcast_receiver(
    receiver: Receiver<ValueNotification>,
) -> Pin<Box<dyn Stream<Item = ValueNotification> + Send>> {
    // A gap invalidates any partially assembled protocol message. End the
    // stream so the caller can disconnect; silently skipping Lagged splices
    // unrelated fragments together.
    Box::pin(
        BroadcastStream::new(receiver)
            .take_while(|value| std::future::ready(value.is_ok()))
            .filter_map(|value| std::future::ready(value.ok())),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::sync::broadcast;
    use uuid::Uuid;

    #[tokio::test]
    async fn large_burst_preserves_every_notification_in_order() {
        let (tx, rx) = broadcast::channel(2048);
        let mut events = notifications_stream_from_broadcast_receiver(rx);
        for i in 0u32..1024 {
            tx.send(ValueNotification { uuid: Uuid::nil(), value: i.to_be_bytes().to_vec() }).unwrap();
        }
        for i in 0u32..1024 {
            assert_eq!(events.next().await.unwrap().value, i.to_be_bytes());
        }
        drop(tx);
        assert!(events.next().await.is_none());
    }

    #[tokio::test]
    async fn broadcast_lag_permanently_ends_the_stream_instead_of_splicing_frames() {
        let (tx, rx) = broadcast::channel(16);
        let mut events = notifications_stream_from_broadcast_receiver(rx);
        for i in 0u32..1024 {
            tx.send(ValueNotification { uuid: Uuid::nil(), value: i.to_be_bytes().to_vec() }).unwrap();
        }
        assert!(events.next().await.is_none());
        tx.send(ValueNotification { uuid: Uuid::nil(), value: vec![1] }).unwrap();
        assert!(events.next().await.is_none());
    }
}
