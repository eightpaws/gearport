//! Replay of the synthetic G710+ fixture `fixtures/devices/g710-001`.
//!
//! The semantic profile/manifest of `g710-001` is a standalone raw-HID
//! specimen; its raw report records live beside it in
//! `fixtures/raw-hid/g710-001/records.json` so the HID++ corpus loader keeps
//! accepting the repository corpus (`docs/specs/g710-protocol.md` section 8).
//! This test replays every recorded report through the production decoders
//! and checks the reviewed expectation attached to each step.
//!
//! The crate stays dependency-free on purpose, so the fixture JSON is read
//! with a small parser covering the shapes the fixture uses: objects, arrays,
//! strings, non-negative integers, booleans, and null.

// The parser helpers below are free code outside any `#[test]` fn, so the
// test-only `allow-expect-in-tests` in `.cargo/clippy.toml` does not reach
// them: their `expect` calls fail `expect_used` at `-D warnings`.
#![expect(
    clippy::expect_used,
    reason = "the fixture parser must fail loudly on malformed input, not silently"
)]

use std::fs;
use std::path::PathBuf;

use gearport_legacy::{BacklightCache, DEFAULT_BRIGHTNESS, G710Record, Key3Event, decode_record};

/// Parsed JSON value, limited to the fixture's subset.
#[derive(Clone, Debug, PartialEq)]
enum Json {
    Null,
    Bool(bool),
    Num(i64),
    Str(String),
    Arr(Vec<Json>),
    Obj(Vec<(String, Json)>),
}

impl Json {
    fn get(&self, key: &str) -> &Self {
        let Self::Obj(entries) = self else {
            panic!("expected object while reading key {key:?}, got {self:?}");
        };
        entries
            .iter()
            .find_map(|(name, value)| (name == key).then_some(value))
            .unwrap_or_else(|| panic!("missing key {key:?}"))
    }

    fn as_str(&self) -> &str {
        let Self::Str(text) = self else {
            panic!("expected string, got {self:?}");
        };
        text
    }

    fn as_bool(&self) -> bool {
        let Self::Bool(flag) = self else {
            panic!("expected bool, got {self:?}");
        };
        *flag
    }

    fn as_u64(&self) -> u64 {
        let Self::Num(number) = self else {
            panic!("expected number, got {self:?}");
        };
        u64::try_from(*number).expect("non-negative fixture number")
    }

    fn as_array(&self) -> &[Self] {
        let Self::Arr(items) = self else {
            panic!("expected array, got {self:?}");
        };
        items
    }
}

struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
    const fn new(text: &'a str) -> Self {
        Self {
            bytes: text.as_bytes(),
            pos: 0,
        }
    }

    fn parse(mut self) -> Json {
        let value = self.value();
        self.whitespace();
        assert_eq!(self.pos, self.bytes.len(), "trailing JSON content");
        value
    }

    fn whitespace(&mut self) {
        while let Some(&byte) = self.bytes.get(self.pos)
            && byte.is_ascii_whitespace()
        {
            self.pos += 1;
        }
    }

    fn peek(&self) -> u8 {
        *self.bytes.get(self.pos).expect("unexpected end of JSON")
    }

    fn bump(&mut self) -> u8 {
        let byte = self.peek();
        self.pos += 1;
        byte
    }

    fn expect(&mut self, expected: u8) {
        let actual = self.bump();
        assert_eq!(actual, expected, "unexpected JSON byte");
    }

    fn value(&mut self) -> Json {
        self.whitespace();
        match self.peek() {
            b'{' => self.object(),
            b'[' => self.array(),
            b'"' => Json::Str(self.string()),
            b't' => {
                self.literal("true");
                Json::Bool(true)
            }
            b'f' => {
                self.literal("false");
                Json::Bool(false)
            }
            b'n' => {
                self.literal("null");
                Json::Null
            }
            b'-' | b'0'..=b'9' => self.number(),
            other => panic!("unexpected JSON byte {other:#x}"),
        }
    }

    fn literal(&mut self, text: &str) {
        assert!(
            self.bytes[self.pos..].starts_with(text.as_bytes()),
            "expected literal {text:?}"
        );
        self.pos += text.len();
    }

    fn object(&mut self) -> Json {
        self.expect(b'{');
        let mut entries = Vec::new();
        self.whitespace();
        if self.peek() == b'}' {
            self.pos += 1;
            return Json::Obj(entries);
        }
        loop {
            self.whitespace();
            let key = self.string();
            self.whitespace();
            self.expect(b':');
            let value = self.value();
            entries.push((key, value));
            self.whitespace();
            match self.bump() {
                b',' => {}
                b'}' => return Json::Obj(entries),
                other => panic!("unexpected object separator {other:#x}"),
            }
        }
    }

    fn array(&mut self) -> Json {
        self.expect(b'[');
        let mut items = Vec::new();
        self.whitespace();
        if self.peek() == b']' {
            self.pos += 1;
            return Json::Arr(items);
        }
        loop {
            items.push(self.value());
            self.whitespace();
            match self.bump() {
                b',' => {}
                b']' => return Json::Arr(items),
                other => panic!("unexpected array separator {other:#x}"),
            }
        }
    }

    fn string(&mut self) -> String {
        self.expect(b'"');
        let mut text = String::new();
        loop {
            let byte = self.bump();
            match byte {
                b'"' => return text,
                b'\\' => {
                    let escape = self.bump();
                    match escape {
                        b'"' => text.push('"'),
                        b'\\' => text.push('\\'),
                        b'/' => text.push('/'),
                        b'b' => text.push('\u{0008}'),
                        b'f' => text.push('\u{000c}'),
                        b'n' => text.push('\n'),
                        b'r' => text.push('\r'),
                        b't' => text.push('\t'),
                        other => panic!("unsupported JSON escape \\{other}"),
                    }
                }
                other => {
                    assert!(other.is_ascii(), "fixture JSON is ASCII");
                    text.push(char::from(other));
                }
            }
        }
    }

    fn number(&mut self) -> Json {
        let start = self.pos;
        if self.peek() == b'-' {
            self.pos += 1;
        }
        while matches!(self.bytes.get(self.pos), Some(b'0'..=b'9')) {
            self.pos += 1;
        }
        let text = std::str::from_utf8(&self.bytes[start..self.pos]).expect("ASCII number");
        Json::Num(text.parse::<i64>().expect("integer fixture number"))
    }
}

fn fixture_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read_json(path: &PathBuf) -> Json {
    let text = fs::read_to_string(path).unwrap_or_else(|error| {
        panic!("cannot read {}: {error}", path.display());
    });
    Parser::new(&text).parse()
}

fn parse_hex(text: &str) -> Vec<u8> {
    assert!(
        text.len().is_multiple_of(2),
        "hex payload has odd length: {text:?}"
    );
    (0..text.len())
        .step_by(2)
        .map(|index| u8::from_str_radix(&text[index..index + 2], 16).expect("valid hex"))
        .collect()
}

fn bytes_of(value: &Json, key: &str) -> Vec<u8> {
    parse_hex(value.get(key).as_str())
}

fn small_u8(value: &Json) -> u8 {
    u8::try_from(value.as_u64()).expect("fits u8")
}

fn check_expectation(record: &G710Record, expect: &Json) {
    match expect.get("kind").as_str() {
        "g-key" => {
            let index = small_u8(expect.get("index"));
            assert!(
                matches!(record, G710Record::KeyEvent(event) if event.event() == Key3Event::GKey(index)),
                "expected G{index}, got {record:?}"
            );
        }
        "m-key" => {
            let index = small_u8(expect.get("index"));
            assert!(
                matches!(record, G710Record::KeyEvent(event) if event.event() == Key3Event::MKey(index)),
                "expected M{index}, got {record:?}"
            );
        }
        "record-start" => assert!(
            matches!(
                record,
                G710Record::KeyEvent(event) if event.event() == Key3Event::RecordStart
            ),
            "expected M-R record start, got {record:?}"
        ),
        "leds" => {
            let bits = small_u8(expect.get("bits"));
            assert!(
                matches!(record, G710Record::Leds(leds) if leds.bits() == bits),
                "expected LED nibble {bits:#x}, got {record:?}"
            );
        }
        "backlight" => {
            let brightness = small_u8(expect.get("brightness"));
            assert_eq!(
                record,
                &G710Record::Backlight(brightness),
                "backlight expectation mismatch"
            );
        }
        "gkey-mapping" => {
            let usages: Vec<u16> = expect
                .get("usages")
                .as_array()
                .iter()
                .map(|value| u16::try_from(value.as_u64()).expect("u16 usage"))
                .collect();
            match record {
                G710Record::GKeyMapping(entries) => {
                    assert_eq!(entries.len(), usages.len(), "mapping entry count");
                    for (index, (entry, usage)) in entries.iter().zip(&usages).enumerate() {
                        assert_eq!(
                            entry.key(),
                            u8::try_from(index + 1).expect("key index"),
                            "mapping key order"
                        );
                        assert_eq!(entry.usage(), *usage, "G{} usage", entry.key());
                    }
                }
                other => panic!("expected G-key mapping, got {other:?}"),
            }
        }
        "mirror-disabled" => assert!(
            matches!(record, G710Record::MirrorDisabled),
            "expected mirror disable, got {record:?}"
        ),
        "game-mode" => {
            let expected = if expect.get("on").as_bool() {
                gearport_legacy::GameModeState::On
            } else {
                gearport_legacy::GameModeState::Off
            };
            assert_eq!(record, &G710Record::GameMode(expected), "game mode");
        }
        other => panic!("unknown expectation kind {other:?}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CASES: [&str; 4] = ["m1-m3", "g-keys", "backlight", "game-mode"];

    #[test]
    fn replays_every_recorded_g710_case() {
        let records = read_json(&fixture_root().join("fixtures/raw-hid/g710-001/records.json"));
        assert_eq!(records.get("specimen").as_str(), "g710-001");
        let cases = records.get("cases").as_array();
        assert_eq!(cases.len(), CASES.len(), "fixture case coverage changed");
        let mut seen = Vec::new();
        let mut steps = 0usize;
        for case in cases {
            let name = case.get("name").as_str();
            seen.push(name.to_string());
            let case_steps = case.get("steps").as_array();
            assert!(!case_steps.is_empty(), "{name}: no recorded steps");
            for step in case_steps {
                let report = small_u8(step.get("report"));
                let payload = bytes_of(step, "payload");
                let decoded = decode_record(report, &payload).unwrap_or_else(|error| {
                    panic!("{name}: report {report} payload {payload:02x?}: {error}")
                });
                check_expectation(&decoded, step.get("expect"));
                // The envelope decoder and the raw decoder must agree.
                let mut full = vec![report];
                full.extend_from_slice(&payload);
                assert_eq!(
                    gearport_legacy::decode_report(&full).expect("report envelope decodes"),
                    decoded
                );
                steps += 1;
            }
        }
        seen.sort();
        let mut expected = CASES.to_vec();
        expected.sort_unstable();
        assert_eq!(seen, expected, "case set");
        assert_eq!(steps, 19, "recorded step count");
    }

    #[test]
    fn backlight_cache_survives_the_default_only_feature_8_get() {
        let mut cache = BacklightCache::new();
        assert_eq!(cache.brightness(), DEFAULT_BRIGHTNESS);
        assert!(!cache.set_seen());

        // A feature 8 GET always reports the firmware default and must not be
        // treated as the value the host last set.
        let get_default = decode_record(8, &[0x00]).expect("feature 8 decodes");
        assert_eq!(get_default, G710Record::Backlight(0x00));
        assert_eq!(cache.brightness(), 0x00);

        cache.record_set(0x02);
        assert_eq!(cache.brightness(), 0x02);
        assert!(cache.set_seen());

        // A feature 6 LED nibble observed on the wire updates the cache.
        let led = decode_record(6, &[0x40]).expect("feature 6 decodes");
        let G710Record::Leds(bits) = led else {
            panic!("expected LED record, got {led:?}");
        };
        assert_eq!(bits.bits(), 0x04);
        cache.record_led_nibble(bits);
        assert_eq!(cache.brightness(), 0x04);
    }

    #[test]
    fn fixture_identity_matches_the_crate_constants() {
        let root = fixture_root();
        let profile = read_json(&root.join("fixtures/devices/g710-001/profile.json"));
        assert_eq!(profile.get("id").as_str(), "g710-001-profile");
        let address = profile.get("standalone").as_array()[0].get("address");
        assert_eq!(
            address.get("vendor_id").as_u64(),
            u64::from(gearport_legacy::LOGITECH_VENDOR_ID)
        );
        assert_eq!(
            address.get("product_id").as_u64(),
            u64::from(gearport_legacy::PRODUCT_ID)
        );
        assert_eq!(
            address.get("usage_page").as_u64(),
            u64::from(gearport_legacy::USAGE_PAGE)
        );
        // usage_id stays 0 until the USBPcap capture fixes it.
        assert_eq!(address.get("usage_id").as_u64(), 0);

        let manifest = read_json(&root.join("fixtures/devices/g710-001/manifest.json"));
        assert_eq!(manifest.get("id").as_str(), "g710-001");
        assert_eq!(manifest.get("profile_id").as_str(), "g710-001-profile");
        assert_eq!(manifest.get("cases").as_array().len(), 0);
        let route = manifest.get("identity_ledger").as_array()[0]
            .get("principal")
            .get("route");
        assert_eq!(route.get("kind").as_str(), "raw_hid");
        assert_eq!(
            route.get("product_id").as_u64(),
            u64::from(gearport_legacy::PRODUCT_ID)
        );
    }
}
