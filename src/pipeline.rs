use crossbeam_channel::{bounded, Receiver, Sender, TrySendError};

use crate::RawPacket;

pub const RAW_QUEUE_CAPACITY: usize = 2_048;

/// Construct a bounded capture queue. Capture never waits for a slow processor.
pub fn raw_packet_queue() -> (Sender<RawPacket>, Receiver<RawPacket>) {
    bounded(RAW_QUEUE_CAPACITY)
}

/// Enqueue a packet without stalling the capture thread. Returns false if the
/// queue is full or the processor has exited, allowing callers to count drops.
pub fn try_send_packet(tx: &Sender<RawPacket>, packet: RawPacket) -> bool {
    match tx.try_send(packet) {
        Ok(()) => true,
        Err(TrySendError::Full(_)) | Err(TrySendError::Disconnected(_)) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raw_queue_is_bounded_and_reports_overflow() {
        let (tx, rx) = raw_packet_queue();
        for _ in 0..RAW_QUEUE_CAPACITY {
            assert!(try_send_packet(
                &tx,
                RawPacket {
                    data: vec![0],
                    timestamp: 0
                }
            ));
        }
        assert!(!try_send_packet(
            &tx,
            RawPacket {
                data: vec![0],
                timestamp: 0
            }
        ));
        assert_eq!(rx.len(), RAW_QUEUE_CAPACITY);
    }

    #[test]
    fn disconnected_processor_is_reported_without_panicking() {
        let (tx, rx) = raw_packet_queue();
        drop(rx);
        assert!(!try_send_packet(
            &tx,
            RawPacket {
                data: vec![0],
                timestamp: 0
            }
        ));
    }
}
