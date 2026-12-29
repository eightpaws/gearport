//! G710+ hypothesis coverage: exhaustive sweeps of the documented frame
//! byte spaces, the fixture frames seen on live hardware, and the
//! session/control paths those frames feed.
//!
//! The per-module unit tests cover the documented happy paths and a few
//! boundaries. This file sweeps the tables those frames live in - every
//! report-3 code byte, every LED nibble, every game-mode state byte, the
//! feature 9 round trip for 1..=6 entries - so a layout change anywhere in
//! the hypothesis space fails here first. The layouts stay `[hypothesis]`
//! until the USBPcap capture (`docs/specs/g710-protocol.md` section 7,
//! `g710-hidpp10-ids.md` section 5) confirms them; the sweeps pin the
//! current hypothesis table, wholesale.

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use gearport_legacy::{
        BacklightCache, ControlChannel, DEFAULT_BRIGHTNESS, G710Record, G710Session, GKeyMapping,
        GameModeState, Key3Event, LegacyError, PRE_STATE_IDS, Report3, StepVerdict, WriteError,
        WriteIntent, WritePlan, decode_gkey_mapping, decode_leds, encode_gkey_mapping,
        encode_game_mode, encode_leds_value, remap_table_from_usages, run_session,
        FEATURE_ID_BACKLIGHT, FEATURE_ID_GKEY_MAPPING, FEATURE_ID_LEDS, REPORT_ID_GAME_MODE,
    };

    /// The documented default G1..G6 -> F1..F6 mapping payload
    /// (g710-protocol.md section 4, `usagedata 0x003a..0x003f`).
    const DEFAULT_MAPPING_PAYLOAD: [u8; 12] = [
        0x3a, 0x00, 0x3b, 0x00, 0x3c, 0x00, 0x3d, 0x00, 0x3e, 0x00, 0x3f, 0x00,
    ];

    fn default_table() -> Vec<gearport_legacy::GKeyMapping> {
        decode_gkey_mapping(&DEFAULT_MAPPING_PAYLOAD).expect("documented table decodes")
    }

    /// Report 3: every code byte of the event table, against the crate's
    /// hypothesis (`0x01..=0x06` G1-G6, `0x11..=0x13` M1-M3, `0x21` M-R).
    /// The gap codes - including `0x10`, the other spec-review hypothesis
    /// for the M range (g710-spec-review.md Q3) - must refuse.
    #[test]
    fn report_3_sweeps_the_full_code_byte() {
        for code in 0u8..=0xff {
            let payload = [code, 0x00, 0x00, 0x00];
            let result = Report3::decode(&payload);
            match code {
                0x01..=0x06 => assert_eq!(
                    result.expect("G key must decode").event(),
                    Key3Event::GKey(code)
                ),
                0x11..=0x13 => assert_eq!(
                    result.expect("M key must decode").event(),
                    Key3Event::MKey(code - 0x11 + 1)
                ),
                0x21 => assert_eq!(
                    result.expect("M-R must decode").event(),
                    Key3Event::RecordStart
                ),
                other => {
                    let error = result.expect_err("a gap code must refuse");
                    assert_eq!(
                        error,
                        LegacyError::UnknownCode {
                            context: "report 3 event",
                            code: other
                        }
                    );
                }
            }
        }
    }

    /// Report 3 decodes the leading code byte only: trailing bytes are
    /// accepted and ignored, whatever they carry (the external drivers
    /// agree on the first position only, g710-hidpp10-ids.md row 3).
    #[test]
    fn report_3_payload_tail_is_ignored() {
        for code in [0x01u8, 0x06, 0x11, 0x13, 0x21] {
            let clean = Report3::decode(&[code, 0x00, 0x00, 0x00]).expect("documented code");
            let noisy =
                Report3::decode(&[code, 0xaa, 0xbb, 0xcc]).expect("tail must not change the event");
            assert_eq!(clean, noisy, "code {code:#04x}: the tail must not decode");
        }
    }

    /// LED nibble sweep: all 16 nibbles survive the `leds << 4` shift in
    /// both directions, and a decoded nibble never carries a bit above
    /// the low nibble even when the wire byte does (g710-hidpp10-ids.md
    /// row 4: the value byte is `leds << 4`).
    #[test]
    fn leds_sweep_all_16_nibbles() {
        for nibble in 0u8..=0x0f {
            let wire = nibble << 4;
            let bits = decode_leds(&[wire]).expect("nibble decodes");
            assert_eq!(bits.bits(), nibble, "nibble {nibble:#x}");
            assert_eq!(encode_leds_value(bits), wire, "nibble {nibble:#x} round trip");
        }
        // The shift drops the high nibble instead of wrapping it.
        assert_eq!(decode_leds(&[0xff]).expect("0xff decodes").bits(), 0x0f);
        // Extra payload bytes are ignored: the decoder reads the first byte.
        let bits = decode_leds(&[0x20, 0xaa, 0xbb]).expect("extra bytes");
        assert_eq!(bits.bits(), 0x02);
    }

    /// Game-mode sweep: every state byte of both documented frame lengths
    /// (7-byte write frame, 8-byte live GET answer, K900/g710 row 7).
    /// Only `0x00` is Off; the trailing byte of the 8-byte form must be
    /// `0xff`.
    #[test]
    fn game_mode_sweeps_every_state_byte() {
        for state in 0u8..=0xff {
            let frame7 = [0x05, state, 0x19, 0x49, 0x51, 0xff, 0xff];
            let expected = if state == 0 {
                GameModeState::Off
            } else {
                GameModeState::On
            };
            assert_eq!(
                gearport_legacy::decode_game_mode(&frame7),
                Ok(expected),
                "7-byte frame, state {state:#04x}"
            );
            let mut frame8 = frame7.to_vec();
            frame8.push(0xff);
            assert_eq!(
                gearport_legacy::decode_game_mode(&frame8),
                Ok(expected),
                "8-byte frame, state {state:#04x}"
            );
            // The live frame's trailing byte is not free: anything else
            // is a frame the spec does not document.
            frame8[7] = 0x00;
            assert!(
                matches!(
                    gearport_legacy::decode_game_mode(&frame8),
                    Err(LegacyError::UnknownCode { .. })
                ),
                "8-byte frame with a wrong trailing byte must refuse, state {state:#04x}"
            );
        }
    }

    /// The encoder writes exactly the documented states; anything else
    /// in the state byte is the device's, not ours.
    #[test]
    fn game_mode_encoder_writes_the_documented_states_only() {
        assert_eq!(encode_game_mode(GameModeState::Off)[1], 0x00);
        assert_eq!(encode_game_mode(GameModeState::On)[1], 0x01);
    }

    /// Feature 9 round trip for every table size the encoder ships:
    /// 1..=6 entries, two bytes per key, little-endian usages.
    #[test]
    fn gkey_mapping_round_trips_one_through_six_keys() {
        let full = default_table();
        for count in 1..=6usize {
            let entries: Vec<_> = full.iter().take(count).copied().collect();
            let payload = encode_gkey_mapping(&entries).expect("table encodes");
            assert_eq!(payload.len(), count * 2, "{count} keys encode");
            let back = decode_gkey_mapping(&payload).expect("payload decodes");
            assert_eq!(back, entries, "{count} keys round trip");
            for (index, entry) in back.iter().enumerate() {
                assert_eq!(
                    entry.key(),
                    u8::try_from(index).expect("index fits u8") + 1,
                    "entries keep the key order"
                );
            }
            // `remap_table_from_usages` produces the same bytes the
            // encoder carries - one consumer of the layout, not two.
            let usages: Vec<u16> = entries.iter().copied().map(GKeyMapping::usage).collect();
            assert_eq!(
                remap_table_from_usages(&usages).expect("usages build a table"),
                entries,
                "{count} usages rebuild the table"
            );
        }
    }

    /// The documented asymmetry (g710-code-review.md E3): the decoder
    /// accepts any even-length table, the encoder ships at most 6.
    #[test]
    fn gkey_mapping_encoder_stops_at_six_keys() {
        let mut payload = Vec::new();
        for _ in 0..8 {
            payload.extend_from_slice(&[0x3au8, 0x00]);
        }
        let entries = decode_gkey_mapping(&payload).expect("8 entries decode");
        // The encoder itself refuses the table, with the documented
        // expected/got pair.
        let error = encode_gkey_mapping(&entries).expect_err("8 entries must not encode");
        assert_eq!(
            error,
            LegacyError::BadLength {
                expected: 12,
                got: 16
            }
        );
        // And the write plan refuses it before any frame goes out.
        let plan_error = WritePlan::new(&[WriteIntent::Remap(entries.clone())])
            .expect_err("the plan must refuse 8 entries");
        assert_eq!(plan_error, WriteError::Encode(error));
        // The encoder's own boundary, straight: 1..=6 pass, 7 fails.
        for count in 1..=6 {
            let take: Vec<GKeyMapping> = entries.iter().take(count).copied().collect();
            encode_gkey_mapping(&take).expect("1..=6 entries encode");
        }
        assert!(encode_gkey_mapping(&entries).is_err());
    }

    /// Feature 8 cache heuristics (g710-code-review.md E4): the feature 6
    /// LED nibble is recorded as brightness - the mixing the spec flags
    /// as the crate's hypothesis - while `set_seen` stays the marker of a
    /// local set.
    #[test]
    fn backlight_cache_records_the_nibble_without_a_set() {
        let nibble = decode_leds(&[0xe0]).expect("nibble decodes");
        let mut cache = BacklightCache::new();
        cache.record_led_nibble(nibble);
        assert_eq!(cache.brightness(), 0x0e);
        // A feature 6 observation is not a local set: `set_seen` stays
        // false, and the cache reads the nibble as the brightness.
        assert!(!cache.set_seen());

        // A local set at the default byte is still authoritative.
        let mut cache = BacklightCache::new();
        cache.record_set(DEFAULT_BRIGHTNESS);
        assert!(cache.set_seen());
        assert_eq!(cache.brightness(), DEFAULT_BRIGHTNESS);
    }

    /// The session folds the documented fixture frames
    /// (`fixtures/raw-hid/g710-001/records.json` cases) into its state:
    /// M keys select the layer, G keys are history, feature 8 follows the
    /// trust rule, feature 6 records the LED nibble, mapping and
    /// mirror-disable stay mutually exclusive.
    #[test]
    fn session_folds_the_fixture_frames() {
        let mut session = G710Session::new(0);
        assert_eq!(session.active_layer(), 1);

        // M1-M3 (m1-m3 case payloads): each selects its layer.
        for (payload, layer) in [
            ([0x11, 0x00, 0x00, 0x00], 1u8),
            ([0x12, 0x00, 0x00, 0x00], 2),
            ([0x13, 0x00, 0x00, 0x00], 3),
        ] {
            assert_eq!(session.on_report3(&payload).expect("M key decodes"), layer);
        }
        // G keys are history, not layers.
        assert_eq!(session.on_report3(&[0x04, 0x00, 0x00, 0x00]).expect("G4 decodes"), 3);
        assert_eq!(session.on_report3(&[0x21, 0x00, 0x00, 0x00]).expect("M-R decodes"), 3);

        // Game mode from the 8-byte live frame (game-mode case).
        session.observe(&G710Record::GameMode(GameModeState::On));
        assert_eq!(session.game_mode(), GameModeState::On);
        session.observe(&G710Record::GameMode(GameModeState::Off));
        assert_eq!(session.game_mode(), GameModeState::Off);

        // Feature 8: the default byte is never trusted ...
        session.observe(&G710Record::Backlight(DEFAULT_BRIGHTNESS));
        assert!(!session.cache().set_seen());
        // ... a non-default byte is.
        session.observe(&G710Record::Backlight(0x04));
        assert!(session.cache().set_seen());
        assert_eq!(session.cache().brightness(), 0x04);

        // Feature 6 records the LED nibble into the same cache (E4).
        session.observe(&G710Record::Leds(decode_leds(&[0x20]).expect("nibble")));
        assert_eq!(session.cache().brightness(), 0x02);

        // Mapping and mirror-disable (g-keys case): mutually exclusive.
        session.observe(&G710Record::GKeyMapping(default_table()));
        assert!(!session.mirror_disabled());
        assert_eq!(session.mapping(), default_table());
        session.observe(&G710Record::MirrorDisabled);
        assert!(session.mirror_disabled());
        assert!(session.mapping().is_empty());
    }

    /// A device that answers nothing: the run stops at the first
    /// mismatched trusted read-back and rolls the mapping back to the
    /// documented default (g710-write-plan.md section 5).
    struct BlindChannel {
        reads: Vec<u8>,
        writes: Vec<(u8, Vec<u8>)>,
    }

    impl ControlChannel for BlindChannel {
        fn read_feature(&mut self, id: u8) -> Option<Vec<u8>> {
            self.reads.push(id);
            None
        }
        fn write_feature(&mut self, id: u8, payload: &[u8]) -> Result<(), String> {
            self.writes.push((id, payload.to_vec()));
            Ok(())
        }
    }

    #[test]
    fn a_blind_device_rolls_the_remap_back_to_the_documented_default() {
        let mut channel = BlindChannel {
            reads: Vec::new(),
            writes: Vec::new(),
        };
        let report = run_session(
            "Mock G710",
            &[WriteIntent::Remap(default_table())],
            &mut channel,
        )
        .expect("the session reports, never panics");

        assert!(report.rolled_back);
        assert_eq!(report.steps[0].verdict, StepVerdict::Failed);
        // The pre-state read asked every writable feature first, then the
        // failed run asked the step's feature once more for a read-back.
        assert_eq!(
            &channel.reads[..PRE_STATE_IDS.len()],
            &PRE_STATE_IDS,
            "the pre-state read covers every writable feature"
        );
        assert_eq!(
            channel.reads[PRE_STATE_IDS.len()],
            FEATURE_ID_GKEY_MAPPING,
            "the failing step reads its own feature back"
        );
        // The rollback rewrote the documented G1..G6 -> F1..F6 table.
        assert_eq!(
            channel.writes,
            vec![
                (FEATURE_ID_GKEY_MAPPING, DEFAULT_MAPPING_PAYLOAD.to_vec()),
                (FEATURE_ID_GKEY_MAPPING, DEFAULT_MAPPING_PAYLOAD.to_vec()),
            ],
            "the failed write plus the rollback"
        );
    }

    /// A healthy echo device: the full documented session runs, feature
    /// 8 skips verification, and the cache carries the brightness.
    struct EchoChannel {
        latched: BTreeMap<u8, Vec<u8>>,
        writes: Vec<(u8, Vec<u8>)>,
    }

    impl ControlChannel for EchoChannel {
        fn read_feature(&mut self, id: u8) -> Option<Vec<u8>> {
            self.latched.get(&id).cloned()
        }
        fn write_feature(&mut self, id: u8, payload: &[u8]) -> Result<(), String> {
            self.writes.push((id, payload.to_vec()));
            self.latched.insert(id, payload.to_vec());
            Ok(())
        }
    }

    #[test]
    fn a_full_session_verifies_every_trusted_feature() {
        let mut channel = EchoChannel {
            latched: BTreeMap::new(),
            writes: Vec::new(),
        };
        let report = run_session(
            "Mock G710",
            &[
                WriteIntent::Remap(default_table()),
                WriteIntent::Leds(decode_leds(&[0x20]).expect("nibble")),
                WriteIntent::Backlight(0x03),
                WriteIntent::GameMode(GameModeState::On),
            ],
            &mut channel,
        )
        .expect("the session runs");

        // The plan orders mapping, backlight, LEDs, game mode
        // (g710-write-plan.md section 3).
        assert_eq!(
            channel.writes.iter().map(|(id, _)| *id).collect::<Vec<_>>(),
            vec![
                FEATURE_ID_GKEY_MAPPING,
                FEATURE_ID_BACKLIGHT,
                FEATURE_ID_LEDS,
                REPORT_ID_GAME_MODE,
            ]
        );
        assert!(!report.rolled_back, "notes: {:?}", report.notes);
        let verdicts: Vec<(u8, StepVerdict)> =
            report.steps.iter().map(|step| (step.id, step.verdict)).collect();
        assert_eq!(
            verdicts,
            vec![
                (FEATURE_ID_GKEY_MAPPING, StepVerdict::Verified),
                (FEATURE_ID_BACKLIGHT, StepVerdict::NotTrusted),
                (FEATURE_ID_LEDS, StepVerdict::Verified),
                (REPORT_ID_GAME_MODE, StepVerdict::Verified),
            ]
        );
        // The game-mode frame is self-framing: its payload starts with
        // its own `0x05`, and the read-back latches the same bytes.
        let game = report
            .steps
            .iter()
            .find(|step| step.id == REPORT_ID_GAME_MODE)
            .expect("the game step");
        assert_eq!(
            game.payload,
            encode_game_mode(GameModeState::On).to_vec(),
            "the game frame is self-framing"
        );
        // Feature 8: the cache is the authority, the GET never verifies.
        assert_eq!(report.cache.brightness(), 0x03);
        assert!(report.cache.set_seen());
        // Every trusted feature latched what was written.
        for (id, payload) in &channel.writes {
            if *id == FEATURE_ID_BACKLIGHT {
                continue;
            }
            assert_eq!(channel.latched[id], *payload, "feature {id} latches");
        }
    }
}