//! Pure encoders for the receiver register requests.
//!
//! The pairing registers carry raw payloads the session writes over the
//! [`HidppChannel`](hidpp::channel::HidppChannel): discovery, pairing,
//! cancellation, unpairing, and the `0xB5` slot reads. This module owns
//! those payloads and the register addresses they target, so the session,
//! `unpair`, and the slot listing all drive the receiver through one set of
//! bytes with a single owner. The wire layouts are reverse engineered from
//! Solaar, matching the notes in [`super`] — the module that runs the session.
//!
//! Nothing here touches a channel or a device: [`ReceiverRequest::encode`]
//! and [`slot_read`] are pure functions the tests assert directly.

use super::registers::{BOLT_DISCOVERY, BOLT_PAIRING, UNIFYING_PAIRING};

/// Bolt discovery register action: start discovery.
const BOLT_DISCOVERY_START: u8 = 0x01;
/// Bolt discovery register action: stop discovery.
const BOLT_DISCOVERY_STOP: u8 = 0x02;
/// Bolt pairing register action: pair the discovered device.
const BOLT_PAIRING_PAIR: u8 = 0x01;
/// Bolt pairing register action: cancel the in-progress pairing.
const BOLT_PAIRING_CANCEL: u8 = 0x02;
/// Bolt pairing register action: remove a slot's device.
const BOLT_PAIRING_UNPAIR: u8 = 0x03;
/// Bolt pairing register slot byte: `0x00` lets the receiver assign the slot.
const BOLT_PAIRING_AUTO_SLOT: u8 = 0x00;
/// Unifying pairing lock action: open the pairing lock.
const UNIFYING_LOCK_OPEN: u8 = 0x01;
/// Unifying pairing lock action: close the pairing lock.
const UNIFYING_LOCK_CLOSE: u8 = 0x02;
/// Unifying pairing lock action: remove a slot's device.
const UNIFYING_UNPAIR: u8 = 0x03;

/// The `0xB5` pairing register addresses slots by `0x50 | (slot & 0x0f)`.
/// The slot listing (see [`crate::slots`]) reads through the same base.
pub(crate) const PAIRING_SUB_REGISTER_BASE: u8 = 0x50;

/// One receiver request before encoding.
#[derive(Clone, Debug)]
pub enum ReceiverRequest {
    /// Open the Bolt discovery window for `timeout_seconds`.
    BoltDiscoveryStart {
        /// Window length in seconds.
        timeout_seconds: u8,
    },
    /// Close the Bolt discovery window.
    BoltDiscoveryStop {
        /// Window length in seconds the receiver was opened with.
        timeout_seconds: u8,
    },
    /// Pair the device at `address` into the receiver.
    BoltPair {
        /// The device's 6-byte BTLE address.
        address: [u8; 6],
        /// Authentication-method bitfield from discovery.
        authentication: u8,
        /// Pairing entropy: 20 bits for a keyboard, 10 otherwise.
        entropy: u8,
    },
    /// Cancel the in-progress Bolt pairing.
    BoltCancel,
    /// Remove the device in `slot` from the Bolt receiver.
    BoltUnpair {
        /// Slot index to remove.
        slot: u8,
    },
    /// Open the Unifying pairing lock for `timeout_seconds`.
    UnifyingLockOpen {
        /// Lock window length in seconds.
        timeout_seconds: u8,
    },
    /// Close the Unifying pairing lock.
    UnifyingLockClose,
    /// Remove the device in `slot` from the Unifying receiver.
    UnifyingUnpair {
        /// Slot index to remove.
        slot: u8,
    },
}

/// The payload width a receiver register write takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RequestPayload {
    /// Three-byte short-register write.
    Short([u8; 3]),
    /// Sixteen-byte long-register write.
    Long([u8; 16]),
}

/// A [`ReceiverRequest`] encoded for the channel: register address and payload.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EncodedRequest {
    /// The receiver register the payload targets.
    pub register: u8,
    /// The payload bytes the receiver reads.
    pub payload: RequestPayload,
}

impl ReceiverRequest {
    /// Encode the request into its register address and payload.
    #[must_use]
    pub fn encode(&self) -> EncodedRequest {
        match *self {
            Self::BoltDiscoveryStart { timeout_seconds } => EncodedRequest {
                register: BOLT_DISCOVERY,
                payload: RequestPayload::Short([timeout_seconds, BOLT_DISCOVERY_START, 0x00]),
            },
            Self::BoltDiscoveryStop { timeout_seconds } => EncodedRequest {
                register: BOLT_DISCOVERY,
                payload: RequestPayload::Short([timeout_seconds, BOLT_DISCOVERY_STOP, 0x00]),
            },
            Self::BoltPair {
                address,
                authentication,
                entropy,
            } => {
                let mut payload = [0u8; 16];
                payload[0] = BOLT_PAIRING_PAIR;
                payload[1] = BOLT_PAIRING_AUTO_SLOT;
                payload[2..8].copy_from_slice(&address);
                payload[8] = authentication;
                payload[9] = entropy;
                EncodedRequest {
                    register: BOLT_PAIRING,
                    payload: RequestPayload::Long(payload),
                }
            }
            Self::BoltCancel => {
                let mut payload = [0u8; 16];
                payload[0] = BOLT_PAIRING_CANCEL;
                EncodedRequest {
                    register: BOLT_PAIRING,
                    payload: RequestPayload::Long(payload),
                }
            }
            Self::BoltUnpair { slot } => {
                let mut payload = [0u8; 16];
                payload[0] = BOLT_PAIRING_UNPAIR;
                payload[1] = slot;
                EncodedRequest {
                    register: BOLT_PAIRING,
                    payload: RequestPayload::Long(payload),
                }
            }
            Self::UnifyingLockOpen { timeout_seconds } => EncodedRequest {
                register: UNIFYING_PAIRING,
                payload: RequestPayload::Short([UNIFYING_LOCK_OPEN, 0x00, timeout_seconds]),
            },
            Self::UnifyingLockClose => EncodedRequest {
                register: UNIFYING_PAIRING,
                payload: RequestPayload::Short([UNIFYING_LOCK_CLOSE, 0x00, 0x00]),
            },
            Self::UnifyingUnpair { slot } => EncodedRequest {
                register: UNIFYING_PAIRING,
                payload: RequestPayload::Short([UNIFYING_UNPAIR, slot, 0x00]),
            },
        }
    }
}

/// The `0xB5` pairing-information sub-register and read arguments for the
/// slot `index`, as [`list_receiver_slots`](crate::slots::list_receiver_slots)
/// reads them.
#[must_use]
pub fn slot_read(index: u8) -> (u8, [u8; 2]) {
    (PAIRING_SUB_REGISTER_BASE | (index & 0x0f), [0x00, 0x00])
}

#[cfg(test)]
mod tests {
    use super::{
        super::registers::{BOLT_DISCOVERY, BOLT_PAIRING, UNIFYING_PAIRING},
        *,
    };
    use crate::slots::MAX_SLOTS;

    /// Every receiver request encodes against the register its family owns.
    #[test]
    fn bolt_registration_requests_target_the_bolt_registers() {
        let requests = [
            ReceiverRequest::BoltDiscoveryStart { timeout_seconds: 7 },
            ReceiverRequest::BoltDiscoveryStop { timeout_seconds: 7 },
            ReceiverRequest::BoltPair {
                address: [0u8; 6],
                authentication: 0,
                entropy: 10,
            },
            ReceiverRequest::BoltCancel,
            ReceiverRequest::BoltUnpair { slot: 1 },
        ];
        for (index, request) in requests.into_iter().enumerate() {
            let encoded = request.encode();
            let expected = match index {
                0..=1 => BOLT_DISCOVERY,
                _ => BOLT_PAIRING,
            };
            assert_eq!(encoded.register, expected);
        }
    }

    #[test]
    fn unifying_registration_requests_target_the_unifying_register() {
        let requests = [
            ReceiverRequest::UnifyingLockOpen { timeout_seconds: 7 },
            ReceiverRequest::UnifyingLockClose,
            ReceiverRequest::UnifyingUnpair { slot: 1 },
        ];
        for request in requests {
            assert_eq!(request.encode().register, UNIFYING_PAIRING);
        }
    }

    #[test]
    fn bolt_discovery_opens_with_its_window_and_stops_with_the_same_timeout() {
        assert_eq!(
            ReceiverRequest::BoltDiscoveryStart { timeout_seconds: 7 }.encode(),
            EncodedRequest {
                register: BOLT_DISCOVERY,
                payload: RequestPayload::Short([7, 0x01, 0x00]),
            }
        );
        assert_eq!(
            ReceiverRequest::BoltDiscoveryStop { timeout_seconds: 7 }.encode(),
            EncodedRequest {
                register: BOLT_DISCOVERY,
                payload: RequestPayload::Short([7, 0x02, 0x00]),
            }
        );
    }

    #[test]
    fn bolt_pair_carries_the_address_authentication_and_entropy() {
        let request = ReceiverRequest::BoltPair {
            address: [0xde, 0xad, 0xbe, 0xef, 0x01, 0x02],
            authentication: 0x11,
            entropy: 20,
        };
        assert_eq!(
            request.encode(),
            EncodedRequest {
                register: BOLT_PAIRING,
                payload: RequestPayload::Long([
                    0x01, 0x00, 0xde, 0xad, 0xbe, 0xef, 0x01, 0x02, 0x11, 20, 0, 0, 0, 0, 0, 0,
                ]),
            }
        );
    }

    #[test]
    fn bolt_cancel_and_unpair_are_single_action_writes() {
        assert_eq!(
            ReceiverRequest::BoltCancel.encode(),
            EncodedRequest {
                register: BOLT_PAIRING,
                payload: RequestPayload::Long([0x02, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
            }
        );
        assert_eq!(
            ReceiverRequest::BoltUnpair { slot: 3 }.encode(),
            EncodedRequest {
                register: BOLT_PAIRING,
                payload: RequestPayload::Long([0x03, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
            }
        );
    }

    #[test]
    fn unifying_lock_and_unpair_are_three_byte_writes() {
        assert_eq!(
            ReceiverRequest::UnifyingLockOpen { timeout_seconds: 7 }.encode(),
            EncodedRequest {
                register: UNIFYING_PAIRING,
                payload: RequestPayload::Short([0x01, 0x00, 7]),
            }
        );
        assert_eq!(
            ReceiverRequest::UnifyingLockClose.encode(),
            EncodedRequest {
                register: UNIFYING_PAIRING,
                payload: RequestPayload::Short([0x02, 0x00, 0x00]),
            }
        );
        assert_eq!(
            ReceiverRequest::UnifyingUnpair { slot: 4 }.encode(),
            EncodedRequest {
                register: UNIFYING_PAIRING,
                payload: RequestPayload::Short([0x03, 4, 0x00]),
            }
        );
    }

    #[test]
    fn slot_reads_walk_the_pairing_sub_register_window() {
        // The `0xB5` register addresses slots `1..=MAX_SLOTS` at `0x5N`; the
        // sub-register nibble masks to the slot's low bits.
        for index in 1..=MAX_SLOTS {
            assert_eq!(slot_read(index), (0x50 | (index & 0x0f), [0x00, 0x00]));
        }
        // Slot 16 wraps within the nibble the way the register does.
        assert_eq!(slot_read(16).0, 0x50);
    }
}
