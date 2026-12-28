//! `gearport g710` — live control of the connected G710+ (046d:c24d).
//!
//! Read and write sessions over the legacy raw-HID channel owned by
//! `gearport-legacy`: status (read-only probe), pre-state backup, and the
//! documented set directions (LED, backlight, game mode, profile layer,
//! G-key remap). Every write session backs the pre-state up first,
//! verifies each trusted read-back, and rolls back on a mismatch —
//! the contract lives in `gearport_legacy::apply_live`
//! (g710-write-plan.md, sections 3-5). The layouts stay `[hypothesis]`
//! until the USBPcap capture confirms them.

use anyhow::{Context, Result, anyhow};
use clap::{Args, Subcommand, ValueEnum};
use gearport_legacy::{self, G710LiveError, GameModeState, WriteIntent, profile_intent};

/// One `gearport g710` invocation: a subcommand per setting.
#[derive(Debug, Subcommand)]
pub enum G710Cmd {
    /// Read the live G710+ state without writing (LED, backlight, game mode).
    Status,
    /// Read and print the pre-state backup a write session would take.
    Backup,
    /// Write the feature 6 LED nibble, verified, with rollback on mismatch.
    Leds(LedsArgs),
    /// Write the feature 8 backlight byte; the GET never verifies, the
    /// host cache is the authority.
    Backlight(BacklightArgs),
    /// Write the `0x0305` game-mode frame (Windows path).
    GameMode(GameModeArgs),
    /// Select a profile layer (M1..M3) by its LED nibble, verified.
    Profile(ProfileArgs),
    /// Remap the G keys (feature 9) as a table of usages, verified.
    Remap(RemapArgs),
}

#[derive(Debug, Args)]
pub struct LedsArgs {
    /// The LED nibble byte as written on the wire, e.g. `0x30` (nibble 3).
    value: String,
}

#[derive(Debug, Args)]
pub struct BacklightArgs {
    /// The brightness byte, `0..=0xff`.
    value: u8,
}

#[derive(Debug, Clone, ValueEnum)]
pub enum GameModeArg {
    /// Game mode off.
    Off,
    /// Game mode on.
    On,
}

#[derive(Debug, Args)]
pub struct GameModeArgs {
    /// The game-mode state to write.
    state: GameModeArg,
}

#[derive(Debug, Args)]
pub struct ProfileArgs {
    /// The profile layer: 1, 2, or 3 (M1..M3).
    layer: u8,
}

#[derive(Debug, Args)]
pub struct RemapArgs {
    /// The usages, one per G key from G1, as 16-bit values, e.g.
    /// `0x003a 0x003b 0x003c 0x003d 0x003e 0x003f` (F1..F6).
    usages: Vec<String>,
}

impl G710Cmd {
    /// Dispatch one subcommand; every write session reports its steps,
    /// rollback, and notes.
    pub fn run(self) -> Result<()> {
        match self {
            Self::Status => status(),
            Self::Backup => backup(),
            Self::Leds(args) => {
                let value = parse_hex(&args.value, "LED value")?;
                report(&[WriteIntent::Leds(
                    gearport_legacy::decode_leds(&[value])
                        .context("the LED nibble byte does not decode")?,
                )])
            }
            Self::Backlight(args) => report(&[WriteIntent::Backlight(args.value)]),
            Self::GameMode(args) => {
                let state = match args.state {
                    GameModeArg::Off => GameModeState::Off,
                    GameModeArg::On => GameModeState::On,
                };
                report(&[WriteIntent::GameMode(state)])
            }
            Self::Profile(args) => {
                let intent = profile_intent(args.layer).context("the profile layer")?;
                report(&[intent])
            }
            Self::Remap(args) => {
                // Feature 9 carries two little-endian bytes per G key
                // (`g710-hidpp10-ids.md`, row 6): every usage is a 16-bit
                // value, and the table layout belongs to the crate that
                // owns the wire format, not to this wrapper.
                let mut usages = Vec::new();
                for usage in &args.usages {
                    usages.push(parse_hex16(usage, "usage")?);
                }
                let table = gearport_legacy::remap_table_from_usages(&usages)
                    .context("the remap table does not carry a G key")?;
                report(&[WriteIntent::Remap(table)])
            }
        }
    }
}

fn status() -> Result<()> {
    match gearport_legacy::probe_g710_live() {
        Ok(snapshot) => {
            println!("{snapshot}");
            Ok(())
        }
        Err(G710LiveError::DeviceNotFound) => {
            println!("no G710+ (046d:c24d) is connected");
            Ok(())
        }
        Err(G710LiveError::Unsupported) => {
            println!("the live G710+ transport is Windows-only for now");
            Ok(())
        }
        Err(error) => Err(anyhow!("{error}")),
    }
}

fn backup() -> Result<()> {
    let pre = gearport_legacy::backup_live().context("the pre-state backup")?;
    println!("{pre}");
    Ok(())
}

fn report(intents: &[WriteIntent]) -> Result<()> {
    let report = gearport_legacy::apply_live(intents).context("the live session")?;
    println!("{report}");
    if report.rolled_back {
        println!("the session rolled back to the pre-state");
    }
    Ok(())
}

/// Parse a hex literal: optional `0x` prefix, one or two digits.
fn parse_hex(text: &str, what: &str) -> Result<u8> {
    let trimmed = text
        .strip_prefix("0x")
        .or_else(|| text.strip_prefix("0X"))
        .unwrap_or(text);
    u8::from_str_radix(trimmed, 16).with_context(|| format!("`{text}` is not a valid {what}"))
}

/// Parse a 16-bit hex usage: optional `0x` prefix, up to four digits.
/// The remap usages are the full `u16` values of `g710-protocol.md`
/// section 4 (`0x003a..=0x003f` are F1..F6).
fn parse_hex16(text: &str, what: &str) -> Result<u16> {
    let trimmed = text
        .strip_prefix("0x")
        .or_else(|| text.strip_prefix("0X"))
        .unwrap_or(text);
    u16::from_str_radix(trimmed, 16).with_context(|| format!("`{text}` is not a valid {what}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_parsing_accepts_both_prefixes() {
        assert_eq!(parse_hex("0x30", "test").expect("prefixed"), 0x30);
        assert_eq!(parse_hex("30", "test").expect("bare"), 0x30);
        assert_eq!(parse_hex("0X0F", "test").expect("upper"), 0x0f);
        parse_hex("zz", "test").expect_err("invalid hex must fail");
    }

    #[test]
    fn hex16_parsing_keeps_the_full_usage_width() {
        // The remap usages are 16-bit values (`g710-protocol.md` §4):
        // the parser must not truncate them to a byte.
        assert_eq!(parse_hex16("0x0349", "test").expect("prefixed"), 0x0349);
        assert_eq!(parse_hex16("003a", "test").expect("bare"), 0x003a);
        assert_eq!(parse_hex16("0X003f", "test").expect("upper"), 0x003f);
        parse_hex16("10000", "test").expect_err("over 16 bits must fail");
        parse_hex16("zz", "test").expect_err("invalid hex must fail");
    }

    #[test]
    fn the_remap_table_carries_two_bytes_per_usage() {
        // The regression this guards: the old wrapper packed one byte per
        // usage, so even argument counts silently produced a corrupted
        // table (e.g. `0x003a 0x003b` as one entry `0x3b3a`). The payload
        // the session sends must hold every usage as two little-endian
        // bytes in order.
        let usages = ["0x003a", "0x003b", "0x003c"];
        let mut parsed = Vec::new();
        for usage in usages {
            parsed.push(parse_hex16(usage, "usage").expect("usage parses"));
        }
        let table = gearport_legacy::remap_table_from_usages(&parsed).expect("table builds");
        assert_eq!(table.len(), 3, "one entry per usage");
        let expected: Vec<u16> = vec![0x003a, 0x003b, 0x003c];
        for (entry, usage) in table.iter().zip(&expected) {
            assert_eq!(entry.usage(), *usage);
        }
        // The wire bytes match the documented feature 9 layout.
        let payload = gearport_legacy::encode_gkey_mapping(&table).expect("encode");
        assert_eq!(payload, vec![0x3a, 0x00, 0x3b, 0x00, 0x3c, 0x00]);
    }

    #[test]
    fn an_empty_remap_is_refused_before_any_write() {
        // No usages: the table carrier refuses, no session starts.
        let usages: [u16; 0] = [];
        let error = gearport_legacy::remap_table_from_usages(&usages)
            .expect_err("an empty list must be refused");
        assert!(matches!(
            error,
            gearport_legacy::LegacyError::BadLength { .. }
        ));
    }

    #[test]
    fn the_command_tree_is_well_formed() {
        use clap::Subcommand;
        // The derive tree (conflicts, value parsers) must stay valid. The
        // top-level `Cli` tree test in the crate root covers the whole
        // subcommand set; this checks the g710 subtree builds on its own.
        let command = clap::Command::new("g710");
        G710Cmd::augment_subcommands(command).build();
    }
}
