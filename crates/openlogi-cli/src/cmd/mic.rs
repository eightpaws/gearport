//! `openlogi mic` — list capture endpoints and set their volume/mute.
//!
//! The read side reuses the same MMDevice enumeration as `devices`
//! (`openlogi_camera::list_microphones`); the writes go through
//! `IAudioEndpointVolume` (`SetMasterVolumeLevelScalar` / `SetMute`), so
//! they land system-wide: every app sees the new level. Writes require
//! `--confirm`: they change the machine's audio state, not a device's
//! registers.
//!
//! Endpoint ids and friendly names can carry a person's name (see
//! `cmd::devices`), so the list prints them under the same
//! [`SerialPolicy`] as everything else: suppressed by default,
//! `--include-private` for diagnostics, `--redact-serial` to mark them.
//! `--uid` selects the endpoint by id (exact) or by a substring of the id
//! or USB device path; with no `--uid`, the first endpoint is chosen —
//! the same default `camera` applies to cameras.

use std::io::Write;

use anyhow::{Context, Result, anyhow};
use clap::{Args, Subcommand};
use openlogi_camera::AudioEndpointInfo;
use serde_json::json;

use crate::cmd::devices::SerialPolicy;

/// The marker `--redact-serial` prints in place of a private value — the
/// same string `cmd::camera` uses.
const REDACTED: &str = "<redacted>";
/// The version of the `mic list --json` document: the schema is stable,
/// so a consumer can pin it.
const SCHEMA_VERSION: u8 = 1;

#[derive(Debug, Args)]
pub struct MicArgs {
    #[command(subcommand)]
    pub cmd: MicCmd,
    /// Operate on the endpoint whose id — or USB device path — contains
    /// this substring (default: first capture endpoint).
    #[arg(long, global = true)]
    pub uid: Option<String>,
    /// Confirm a write. `volume` and `mute` change system audio state and
    /// refuse to run without it.
    #[arg(long, global = true)]
    pub confirm: bool,
    /// Print endpoint names and ids as they are. Diagnostics only; off by
    /// default.
    #[arg(long, global = true, conflicts_with = "redact_serial")]
    pub include_private: bool,
    /// Replace private values with "<redacted>" instead of hiding them, so
    /// a reader can tell "withheld" from "absent".
    #[arg(long, global = true, conflicts_with = "include_private")]
    pub redact_serial: bool,
}

impl MicArgs {
    /// How this command treats endpoint names and ids: the same
    /// [`SerialPolicy`] `devices` applies to the same fields.
    #[must_use]
    fn serial_policy(&self) -> SerialPolicy {
        if self.include_private {
            SerialPolicy::Include
        } else if self.redact_serial {
            SerialPolicy::Redact
        } else {
            SerialPolicy::Suppress
        }
    }
}

#[derive(Debug, Subcommand)]
pub enum MicCmd {
    /// List every capture endpoint with its volume, mute and id.
    List {
        /// Print the endpoint list as a stable JSON document:
        /// `schema_version`, `count`, `private_suppressed` and
        /// `endpoints[]` with `name`, `id`, `default`, `volume_pct`,
        /// `muted`, `state`.
        #[arg(long)]
        json: bool,
    },
    /// Set the endpoint's volume, live and system-wide.
    Volume {
        /// Percent, 0..=100.
        #[arg(value_parser = parse_percent)]
        percent: u8,
    },
    /// Mute or unmute the endpoint, live and system-wide.
    Mute {
        /// on | off
        state: String,
    },
}

/// Parse a volume percent: digits only, within 0..=100. A leading
/// sign ("+50", "-5") is not digits and is rejected (finding
/// cli-F7, `docs/reports/bugs-summary.md`): `str::parse::<u8>`
/// would otherwise accept `+50`.
fn parse_percent(text: &str) -> Result<u8, String> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return Err(format!("{text:?} is not a percent (0..=100)"));
    }
    let percent: u8 = text
        .parse()
        .map_err(|_| format!("{text:?} is not a percent (0..=100)"))?;
    if percent > 100 {
        return Err(format!("{percent} is out of range 0..=100"));
    }
    Ok(percent)
}

/// Parse a mute state word: `on`/`true` mutes, `off`/`false` unmutes.
fn parse_mute_state(text: &str) -> Result<bool, String> {
    match text.to_ascii_lowercase().as_str() {
        "on" | "true" => Ok(true),
        "off" | "false" => Ok(false),
        _ => Err(format!("expected on or off, got {text:?}")),
    }
}

/// The endpoint `uid` names: exact id match first, then a case-insensitive
/// substring of the id or of the USB device path; with no `uid`, the first
/// endpoint. An empty list, or a `uid` nothing matches, is an error.
fn pick(endpoints: &[AudioEndpointInfo], uid: Option<String>) -> Result<&AudioEndpointInfo> {
    let Some(uid) = uid else {
        return endpoints
            .first()
            .ok_or_else(|| anyhow!("no capture endpoint found"));
    };
    if let Some(endpoint) = endpoints
        .iter()
        .find(|endpoint| endpoint.id.eq_ignore_ascii_case(&uid))
    {
        return Ok(endpoint);
    }
    let needle = uid.to_lowercase();
    endpoints
        .iter()
        .find(|endpoint| {
            endpoint.id.to_lowercase().contains(&needle)
                || endpoint
                    .device_path
                    .as_deref()
                    .is_some_and(|path| path.to_lowercase().contains(&needle))
        })
        .ok_or_else(|| anyhow!("no capture endpoint matches {uid:?}"))
}

/// A private field under [`SerialPolicy`]: kept for `Include`, marked for
/// `Redact`, hidden (as the `camera` command hides camera ids) otherwise.
#[must_use]
fn masked(value: &str, policy: SerialPolicy) -> String {
    match policy {
        SerialPolicy::Include => value.to_string(),
        SerialPolicy::Redact => REDACTED.to_string(),
        SerialPolicy::Suppress => "(private)".to_string(),
    }
}

/// An endpoint's reported volume: `60%`, or `n/a` when the endpoint
/// refused to answer (disabled).
#[must_use]
fn volume_label(volume_pct: Option<u8>) -> String {
    volume_pct.map_or_else(|| "n/a".to_string(), |pct| format!("{pct}%"))
}

/// An endpoint's reported mute state: `on`/`off`, or `n/a` when the
/// endpoint refused to answer.
#[must_use]
fn mute_label(muted: Option<bool>) -> String {
    muted.map_or_else(
        || "n/a".to_string(),
        |muted| if muted { "on" } else { "off" }.to_string(),
    )
}

/// The JSON projection of one endpoint: the same fields `mic list`
/// prints for humans — `name`, `id`, `default`, `volume_pct`, `muted`,
/// `state` — with the private `name` and `id` under the caller's
/// [`SerialPolicy`], exactly like the text form.
fn endpoint_json(endpoint: &AudioEndpointInfo, policy: SerialPolicy) -> serde_json::Value {
    json!({
        "name": masked(&endpoint.name, policy),
        "id": masked(&endpoint.id, policy),
        "default": endpoint.is_default,
        "volume_pct": endpoint.volume_pct,
        "muted": endpoint.muted,
        "state": endpoint.state,
    })
}

/// The whole `mic list --json` document: `schema_version`, `count`,
/// `private_suppressed` and the projected `endpoints` in order.
#[must_use]
fn list_json(endpoints: &[AudioEndpointInfo], policy: SerialPolicy) -> serde_json::Value {
    json!({
        "schema_version": SCHEMA_VERSION,
        "count": endpoints.len(),
        // `false` only when the document really carries the private
        // fields; redaction still hides them.
        "private_suppressed": !matches!(policy, SerialPolicy::Include),
        "endpoints": endpoints
            .iter()
            .map(|endpoint| endpoint_json(endpoint, policy))
            .collect::<Vec<_>>(),
    })
}

pub fn run(args: MicArgs) -> Result<()> {
    let policy = args.serial_policy();
    match args.cmd {
        MicCmd::List { json } => {
            let endpoints = openlogi_camera::list_microphones();
            if json {
                let mut stdout = std::io::stdout().lock();
                serde_json::to_writer_pretty(&mut stdout, &list_json(&endpoints, policy))
                    .context("не удалось сериализовать список микрофонов")?;
                writeln!(stdout)?;
                return Ok(());
            }
            for endpoint in endpoints {
                println!(
                    "{}  volume={}  mute={}  id={}",
                    masked(&endpoint.name, policy),
                    volume_label(endpoint.volume_pct),
                    mute_label(endpoint.muted),
                    masked(&endpoint.id, policy),
                );
            }
            Ok(())
        }
        MicCmd::Volume { percent } => {
            if !args.confirm {
                return Err(anyhow!("volume write needs --confirm"));
            }
            let endpoints = openlogi_camera::list_microphones();
            let endpoint = pick(&endpoints, args.uid)?;
            openlogi_camera::set_audio_endpoint_volume(&endpoint.id, percent)
                .map_err(|error| anyhow!("{error}"))?;
            println!("volume = {percent}%");
            Ok(())
        }
        MicCmd::Mute { state } => {
            if !args.confirm {
                return Err(anyhow!("mute write needs --confirm"));
            }
            let mute = parse_mute_state(&state).map_err(anyhow::Error::msg)?;
            let endpoints = openlogi_camera::list_microphones();
            let endpoint = pick(&endpoints, args.uid)?;
            openlogi_camera::set_audio_endpoint_mute(&endpoint.id, mute)
                .map_err(|error| anyhow!("{error}"))?;
            println!("mute = {}", if mute { "on" } else { "off" });
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::cmd::Command;

    use super::*;

    /// The real CLI parser, for the parsing tests (same pattern as
    /// `cmd::camera`). `disable_help_subcommand` - как в живом `Cli`.
    fn mic_command() -> clap::Command {
        Command::augment_subcommands(clap::Command::new("openlogi").disable_help_subcommand(true))
    }

    /// `mic volume 50 --confirm --uid X` parses; the private flags keep
    /// their exclusivity; `--include-private` and `--redact-serial`
    /// conflict.
    #[test]
    fn mic_arguments_parse_and_the_private_flags_stay_exclusive() {
        let top = mic_command()
            .try_get_matches_from([
                "openlogi",
                "mic",
                "volume",
                "50",
                "--confirm",
                "--uid",
                "{0.0.1.00000000}",
            ])
            .expect("volume parses");
        let mic = top.subcommand_matches("mic").expect("the mic subcommand");
        assert!(mic.get_flag("confirm"));
        mic_command()
            .try_get_matches_from([
                "openlogi",
                "mic",
                "list",
                "--include-private",
                "--redact-serial",
            ])
            .expect_err("the two privacy flags conflict");
    }

    /// The percent validator: digits within 0..=100, nothing else.
    /// Standing sign is not a digit (finding cli-F7): `+50` is rejected.
    #[test]
    fn percent_parser_accepts_only_0_to_100() {
        assert_eq!(parse_percent("0"), Ok(0));
        assert_eq!(parse_percent("60"), Ok(60));
        assert_eq!(parse_percent("100"), Ok(100));
        parse_percent("101").expect_err("over 100");
        parse_percent("abc").expect_err("not a number");
        parse_percent("-5").expect_err("negative");
        parse_percent("50%").expect_err("percent sign");
        parse_percent("+50").expect_err("standing plus is not a digit");
        parse_percent("+100").expect_err("standing plus is not a digit");
        parse_percent("050").expect("digits only: leading zero is fine");
    }

    /// The mute-state validator: `on`/`true` and `off`/`false`, case
    ///-insensitive, nothing else.
    #[test]
    fn mute_state_parser_accepts_only_on_off_words() {
        assert_eq!(parse_mute_state("on"), Ok(true));
        assert_eq!(parse_mute_state("OFF"), Ok(false));
        assert_eq!(parse_mute_state("true"), Ok(true));
        assert_eq!(parse_mute_state("false"), Ok(false));
        parse_mute_state("1").expect_err("1 is not a state word");
        parse_mute_state("yes").expect_err("yes is not a state word");
    }

    /// `pick`: exact id wins over a substring of another endpoint's id;
    /// a USB path substring also selects; no `uid` takes the first;
    /// nothing matching is an error.
    #[test]
    fn endpoint_selection_prefers_exact_id_then_substring_then_first() {
        let endpoints = vec![
            endpoint("id-one", "USB\\VID_046D&PID_0AD8"),
            endpoint("id-two", "USB\\VID_046D&PID_0AD9"),
        ];
        assert_eq!(
            pick(&endpoints, Some("id-two".into())).expect("exact id"),
            &endpoints[1]
        );
        assert_eq!(
            pick(&endpoints, Some("id-one".into())).expect("exact id"),
            &endpoints[0]
        );
        // Substring of the device path selects the second.
        assert_eq!(
            pick(&endpoints, Some("pid_0ad9".into())).expect("path substring"),
            &endpoints[1]
        );
        // No uid: the first endpoint (the `camera` default).
        assert_eq!(
            pick(&endpoints, None).expect("first default"),
            &endpoints[0]
        );
        pick(&endpoints, Some("nope".into())).expect_err("no match");
        pick(&[], None).expect_err("empty list");
    }

    fn endpoint(id: &str, device_path: &str) -> AudioEndpointInfo {
        AudioEndpointInfo {
            name: "Test".to_string(),
            id: id.to_string(),
            kind: openlogi_camera::AudioKind::Microphone,
            direction: openlogi_camera::AudioDirection::Capture,
            state: openlogi_camera::AudioState::Active,
            is_default: true,
            volume_pct: Some(60),
            muted: Some(false),
            device_path: Some(device_path.to_string()),
            class: "AudioEndpoint".to_string(),
        }
    }

    /// The list labels follow the privacy policy; `None` (endpoint
    /// refused to answer) prints `n/a`, never masked or hidden.
    #[test]
    fn labels_mask_private_fields_and_show_missing_data() {
        assert_eq!(volume_label(Some(60)), "60%");
        assert_eq!(volume_label(None), "n/a");
        assert_eq!(mute_label(Some(true)), "on");
        assert_eq!(mute_label(Some(false)), "off");
        assert_eq!(mute_label(None), "n/a");
        assert_eq!(masked("secret", SerialPolicy::Include), "secret");
        assert_eq!(masked("secret", SerialPolicy::Redact), REDACTED);
        assert_eq!(masked("secret", SerialPolicy::Suppress), "(private)");
    }

    /// `mic list --json` parses; `list` accepts the flag.
    #[test]
    fn mic_list_accepts_the_json_flag() {
        let top = mic_command()
            .try_get_matches_from(["openlogi", "mic", "list", "--json"])
            .expect("list --json parses");
        let mic = top.subcommand_matches("mic").expect("the mic subcommand");
        let list = mic.subcommand_matches("list").expect("the list subcommand");
        assert!(list.get_flag("json"));
    }

    /// `list_json`: стабильная схема — `schema_version`, `count`,
    /// `private_suppressed`, `endpoints[]`; приватные `name`/`id`
    /// маскируются той же `SerialPolicy`, что и text-режим.
    #[test]
    fn list_json_keeps_the_stable_schema_and_masks_private_fields() {
        let endpoints = vec![endpoint("secret-id", "USB\\VID_046D&PID_C53B")];

        // По умолчанию (Suppress): приватные поля скрыты.
        let suppressed = list_json(&endpoints, SerialPolicy::Suppress);
        assert_eq!(suppressed["schema_version"], u64::from(SCHEMA_VERSION));
        assert_eq!(suppressed["count"], 1);
        assert_eq!(suppressed["private_suppressed"], true);
        assert_eq!(suppressed["endpoints"][0]["name"], "(private)");
        assert_eq!(suppressed["endpoints"][0]["id"], "(private)");

        // `--redact-serial`: приватные поля помечены, не скрыты.
        let redacted = list_json(&endpoints, SerialPolicy::Redact);
        assert_eq!(redacted["private_suppressed"], true);
        assert_eq!(redacted["endpoints"][0]["id"], REDACTED);

        // `--include-private`: настоящие значения, честный `false`.
        let included = list_json(&endpoints, SerialPolicy::Include);
        assert_eq!(included["private_suppressed"], false);
        assert_eq!(included["endpoints"][0]["id"], "secret-id");
    }

    /// Поля одного эндпоинта в JSON: `default`, `volume_pct`, `muted`,
    /// `state`; `None` (эндпоинт не ответил) — честный `null`, а не
    /// `0`/`false`.
    #[test]
    fn endpoint_json_carries_default_volume_mute_and_state() {
        let mut endpoint = endpoint("id-one", "USB\\VID_046D&PID_C53B");
        endpoint.is_default = true;
        endpoint.volume_pct = Some(76);
        endpoint.muted = Some(false);
        assert_eq!(endpoint.state, openlogi_camera::AudioState::Active);
        let value = endpoint_json(&endpoint, SerialPolicy::Include);
        assert_eq!(value["default"], true);
        assert_eq!(value["volume_pct"], 76);
        assert_eq!(value["muted"], false);
        assert_eq!(value["state"], "active");

        // Эндпоинт не ответил: `null`, а не `0`/`false`.
        endpoint.volume_pct = None;
        endpoint.muted = None;
        endpoint.state = openlogi_camera::AudioState::NotPresent;
        let silent = endpoint_json(&endpoint, SerialPolicy::Include);
        assert_eq!(silent["volume_pct"], serde_json::Value::Null);
        assert_eq!(silent["muted"], serde_json::Value::Null);
        assert_eq!(silent["state"], "notpresent");
    }
}
