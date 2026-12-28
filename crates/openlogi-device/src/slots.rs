//! Listing a receiver's pairing slots.
//!
//! Both receiver families answer the same `0xB5` long register per slot:
//! `0x5N` carries the slot's pairing information (kind, encryption, link
//! state, unit id) and the name lives in a sibling sub-register (`0x6N` on
//! Bolt, `0x40 + (n - 1)` on Unifying). The parsers here are pure functions
//! over reply bodies so they can be exercised on synthetic bytes; the
//! register reads are done over a [`HidppChannel`].

use std::time::Duration;

use hidpp::{
    channel::HidppChannel,
    receiver::{RECEIVER_DEVICE_INDEX, bolt},
};
use thiserror::Error;

/// How many pairing slots a receiver of either family exposes.
pub const MAX_SLOTS: u8 = openlogi_device_registry::receiver::BOLT_PAIRING_SLOTS;

/// The pairing register ([`bolt::Register::ReceiverInfo`]) addresses slots
/// by `0x50 | (slot & 0x0f)`.
const PAIRING_SUB_REGISTER_BASE: u8 = 0x50;

/// One pairing slot reported by the receiver.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReceiverSlot {
    /// 1-based slot index.
    pub index: u8,
    /// Whether the receiver reports a device occupying this slot.
    pub paired: bool,
    /// The slot's unit id, `None` when the receiver reports an all-zero id
    /// (unidentifiable device or an empty slot).
    pub device_id: Option<u32>,
    /// The device name the receiver stored for the slot, when it answered
    /// one.
    pub name: Option<String>,
}

/// Failure to read the receiver's slot table.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum SlotsError {
    /// No slot could be read — the receiver is unreachable or does not
    /// answer the pairing register.
    #[error("receiver slot read failed: {0}")]
    Register(String),
}

/// Decode one `0x5N` pairing-information reply body.
///
/// The reply body is what a long-register read returns: its first byte is
/// the echoed sub-register, then the device-status byte (kind in the low
/// nibble), then the wireless product id, then the four-byte unit id.
#[must_use]
pub fn parse_pairing_reply(index: u8, reply: &[u8]) -> ReceiverSlot {
    let unit_id = [
        *reply.get(4).unwrap_or(&0),
        *reply.get(5).unwrap_or(&0),
        *reply.get(6).unwrap_or(&0),
        *reply.get(7).unwrap_or(&0),
    ];
    // An all-zero unit id is the receiver telling us it has nothing
    // identifiable for this slot; probe code uses the same rule.
    let paired = unit_id != [0u8; 4];
    ReceiverSlot {
        index,
        paired,
        device_id: paired.then_some(u32::from_le_bytes([
            unit_id[0], unit_id[1], unit_id[2], unit_id[3],
        ])),
        name: None,
    }
}

/// Join the two Bolt codename chunks into a name, clamping the reported
/// length to the bytes actually present. Mirrors the receiver reply layout
/// captured from hardware by `hidpp`'s `get_device_codename`.
fn parse_bolt_codename(first: &[u8], second: Option<&[u8]>) -> Option<String> {
    const SECOND_CHUNK_NAME_BYTES: usize = 14;
    // `[sub, chunk, length, data...]` on the first read, `[sub, chunk]` on
    // the second.
    let len = usize::from(*first.get(2)?);
    let mut name = first.get(3..3 + len.min(FIRST_CHUNK_NAME_BYTES))?.to_vec();
    if let Some(second) = second.filter(|second| second.get(1) == Some(&0x02)) {
        let rest = len
            .saturating_sub(FIRST_CHUNK_NAME_BYTES)
            .min(SECOND_CHUNK_NAME_BYTES);
        name.extend_from_slice(second.get(2..2 + rest)?);
    }
    String::from_utf8(name).ok()
}

/// Parse a Unifying name reply `[sub, length, data...]` (no chunk byte).
fn parse_unifying_codename(reply: &[u8]) -> Option<String> {
    let len = usize::from(*reply.get(1)?).min(reply.len().saturating_sub(2));
    core::str::from_utf8(reply.get(2..2 + len)?)
        .ok()
        .map(str::to_string)
}

/// How long an optional name read may wait. The receiver answers its own
/// registers in milliseconds; a lost reply must not spend the caller's
/// budget, so this stays short like the codename reads in `inventory`.
const CODENAME_TIMEOUT: Duration = Duration::from_millis(250);

/// Name bytes a Bolt codename's first `[sub, chunk, length]` reply holds.
const FIRST_CHUNK_NAME_BYTES: usize = 13;

/// The first name sub-register Unifying receivers answer at (base `0x40`,
/// device `n` at `0x40 + (n - 1)`), different from Bolt's `0x60` base.
const UNIFYING_CODENAME_BASE: u8 = 0x40;

/// List every pairing slot the receiver reports.
///
/// Reads `0xB5/0x5N` for each slot `1..=MAX_SLOTS` and best-effort reads
/// the stored names. Empty or unreadable slots are reported with
/// `paired: false` rather than dropped, so the count stays stable for the
/// UI. A receiver where no slot at all could be read is an error.
pub async fn list_receiver_slots(channel: &HidppChannel) -> Result<Vec<ReceiverSlot>, SlotsError> {
    let mut slots = Vec::with_capacity(MAX_SLOTS as usize);
    for index in 1..=MAX_SLOTS {
        let reply = channel
            .read_long_sub_register(
                RECEIVER_DEVICE_INDEX,
                u8::from(bolt::Register::ReceiverInfo),
                PAIRING_SUB_REGISTER_BASE | (index & 0x0f),
                [0x00, 0x00],
            )
            .await;
        let Ok(reply) = reply else {
            // An empty slot may answer with a register error; an
            // unreachable receiver fails every slot, caught below.
            continue;
        };
        let mut slot = parse_pairing_reply(index, &reply);
        slot.name = read_codename(channel, index).await;
        slots.push(slot);
    }
    if slots.is_empty() {
        return Err(SlotsError::Register(
            "no pairing slot could be read".to_string(),
        ));
    }
    Ok(slots)
}

/// Read a slot's stored device name. Bolt stores it at `0x60 + (n - 1)` in
/// two chunks; Unifying at `0x40 + (n - 1)` in one. Best-effort: `None`
/// when neither family replies with a usable name.
async fn read_codename(channel: &HidppChannel, index: u8) -> Option<String> {
    let bolt_sub = u8::from(bolt::InfoSubRegister::DeviceCodename) | (index & 0x0f);
    let first = channel
        .read_long_sub_register_with_timeout(
            RECEIVER_DEVICE_INDEX,
            u8::from(bolt::Register::ReceiverInfo),
            bolt_sub,
            [0x01, 0x00],
            CODENAME_TIMEOUT,
        )
        .await
        .ok()?;
    let continues = usize::from(*first.get(2).unwrap_or(&0)) > FIRST_CHUNK_NAME_BYTES;
    // The receiver answers `[sub, chunk, length, data...]`; a length past
    // the first chunk's bytes requires a read of the tail, which the
    // receiver answers with `[sub, chunk]` and no repeated length.
    let second = if continues {
        channel
            .read_long_sub_register_with_timeout(
                RECEIVER_DEVICE_INDEX,
                u8::from(bolt::Register::ReceiverInfo),
                bolt_sub,
                [0x02, 0x00],
                CODENAME_TIMEOUT,
            )
            .await
            .ok()
    } else {
        None
    };
    if let Some(name) = parse_bolt_codename(&first, second.as_ref().map(<[u8; 16]>::as_slice)) {
        return Some(name);
    }

    // Unifying layout: `[sub, length, data...]`, no chunk byte.
    let unifying = channel
        .read_long_sub_register_with_timeout(
            RECEIVER_DEVICE_INDEX,
            u8::from(bolt::Register::ReceiverInfo),
            UNIFYING_CODENAME_BASE + index - 1,
            [0x00, 0x00],
            CODENAME_TIMEOUT,
        )
        .await
        .ok()?;
    parse_unifying_codename(&unifying)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pairing_reply(status: u8, unit_id: [u8; 4]) -> Vec<u8> {
        let mut reply = vec![0x51, status, 0x01, 0x00];
        reply.extend_from_slice(&unit_id);
        reply.extend_from_slice(&[0u8; 8]);
        reply
    }

    #[test]
    fn a_zero_unit_id_marks_the_slot_empty() {
        let slot = parse_pairing_reply(1, &pairing_reply(0x02, [0u8; 4]));
        assert_eq!(
            slot,
            ReceiverSlot {
                index: 1,
                paired: false,
                device_id: None,
                name: None,
            }
        );
    }

    #[test]
    fn a_paired_slot_decodes_index_id_and_statusless_fields() {
        let slot = parse_pairing_reply(2, &pairing_reply(0x42, [0x11, 0x22, 0x33, 0x44]));
        assert_eq!(slot.index, 2);
        assert!(slot.paired);
        // Unit ids read as little-endian words off the wire.
        assert_eq!(
            slot.device_id,
            Some(u32::from_le_bytes([0x11, 0x22, 0x33, 0x44]))
        );
    }

    #[test]
    fn a_truncated_reply_degrades_to_an_empty_slot_instead_of_panicking() {
        let slot = parse_pairing_reply(1, &[0x51, 0x02]);
        assert!(!slot.paired);
        assert_eq!(slot.device_id, None);
    }

    #[test]
    fn a_bolt_codename_uses_its_first_thirteen_bytes() {
        let mut first = [0u8; 16];
        first[0] = 0x61;
        first[1] = 0x01;
        first[2] = 5;
        first[3..8].copy_from_slice(b"Casa!");
        assert_eq!(parse_bolt_codename(&first, None).as_deref(), Some("Casa!"));
    }

    #[test]
    fn a_long_bolt_codename_is_completed_by_its_second_chunk() {
        // The MX Anywhere 3S layout captured from hardware: the first
        // chunk reports 14 bytes but holds only 13.
        let mut first = [0u8; 16];
        first[0] = 0x61;
        first[1] = 0x01;
        first[2] = 14;
        first[3..16].copy_from_slice(b"MX Anywhere 3");
        let mut second = [0u8; 16];
        second[0] = 0x61;
        second[1] = 0x02;
        second[2] = b'S';
        assert_eq!(
            parse_bolt_codename(&first, Some(&second)).as_deref(),
            Some("MX Anywhere 3S")
        );
    }

    #[test]
    fn an_unechoed_second_chunk_is_ignored() {
        let mut first = [0u8; 16];
        first[0] = 0x61;
        first[1] = 0x01;
        first[2] = 14;
        first[3..16].copy_from_slice(b"MX Anywhere 3");
        let mut second = first;
        second[1] = 0x01; // echoes the wrong chunk instead of 0x02
        assert_eq!(
            parse_bolt_codename(&first, Some(&second)).as_deref(),
            Some("MX Anywhere 3")
        );
    }

    #[test]
    fn an_oversized_reported_length_clamps_to_the_bytes_present() {
        let mut first = [0u8; 16];
        first[0] = 0x61;
        first[1] = 0x01;
        first[2] = 200; // claims far more than a reply can carry
        first[3..16].copy_from_slice(b"AAAAAAAAAAAAA");
        assert_eq!(
            parse_bolt_codename(&first, None).as_deref(),
            Some("AAAAAAAAAAAAA")
        );
    }

    #[test]
    fn a_unifying_codename_has_no_chunk_byte() {
        // Wire-verified Unifying reply: `[sub, len, data...]`.
        let reply: Vec<u8> = [0x40, 0x0c]
            .into_iter()
            .chain(b"MX Master 2S".iter().copied())
            .collect();
        assert_eq!(
            parse_unifying_codename(&reply).as_deref(),
            Some("MX Master 2S")
        );
    }

    #[test]
    fn a_unifying_length_past_the_payload_clamps_instead_of_overreading() {
        let reply: Vec<u8> = [0x40u8, 200]
            .into_iter()
            .chain(b"ab".iter().copied())
            .collect();
        assert_eq!(parse_unifying_codename(&reply).as_deref(), Some("ab"));
    }

    #[test]
    fn invalid_utf8_is_rejected_by_unifying_names_too() {
        let reply = vec![0x40u8, 2, 0xff, 0xfe];
        assert_eq!(parse_unifying_codename(&reply), None);
    }

    #[test]
    fn the_slot_table_is_bounded_by_the_receiver_family_register() {
        // MAX_SLOTS must agree with the shared registry both probe passes
        // walk; the lint surface is the assertion, not the constant.
        assert_eq!(
            MAX_SLOTS,
            openlogi_device_registry::receiver::BOLT_PAIRING_SLOTS
        );
    }
}
