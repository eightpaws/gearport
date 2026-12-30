# G HUB `settings.db` schema (Windows)

Source inspected: `C:\Users\Greensneak\AppData\Local\LGHUB\settings.db`
(copied together with `settings.db-wal` and `settings.db-shm` into `tmp/`
inside this worktree, opened read-only with Python `sqlite3`).

No secret / token / password VALUES appear in this document. The single
settings blob holds device serials and a hashed analytics id, so only
names, types, and counts are recorded here.

## TL;DR

`settings.db` is **not** a normalized device/profile database. It is a
two-table blob store in which the **entire G HUB configuration is one JSON
document** kept in a single row of `data.file`. Devices, profiles, the
application list, and every scalar setting are paths inside that JSON,
not SQL columns. Any Gearport/Gearport reader that expects device or
profile *tables* will find none - it must parse the one JSON blob.

## File / journal facts

| property        | value                                |
|-----------------|--------------------------------------|
| journal_mode    | `wal`                                |
| page_size       | 4096                                 |
| page_count      | 22 (about 88 KB committed)           |
| user_version    | 0                                    |
| settings.db     | 90,112 bytes                         |
| settings.db-wal | 4,190,072 bytes (about 4.0 MB)       |
| settings.db-shm | 32,768 bytes                         |

Observation: the committed logical state is only ~22 pages, yet the live
`-wal` was about 4 MB. G HUB rewrites the whole settings blob in place
(`UPDATE data SET file = ...`), so the WAL grows with repeated rewrites
while the committed state stays near 88 KB. A `wal_checkpoint(TRUNCATE)`
on the private copy confirms the same two tables and the same single row.

## SQL tables

### `data`

    CREATE TABLE data(
      _id            INTEGER PRIMARY KEY,
      _date_created  datetime default current_timestamp,
      file           BLOB NOT NULL
    )

Rows: **1**. `file` holds a pretty-printed (2-space indent) UTF-8 JSON
document of 73,807 bytes. Its first bytes are `7b 0a ...` (`{` + newline),
i.e. plain JSON, not gzip/msgpack/nested-SQLite.

### `snapshots`

    CREATE TABLE snapshots(
      _id            INTEGER PRIMARY KEY,
      _date_created  datetime default current_timestamp,
      uuid           TEXT NOT NULL,
      label          TEXT NOT NULL,
      file           BLOB NOT NULL
    )

Rows: **0**. Intended for named configuration snapshots (uuid + label +
blob); empty on this host.

## Where devices / profiles / settings live (inside `data.file` JSON)

### Devices

- `devices/known.knownList[]` - the known-device inventory. Per entry:
  `baseModelId` (str, 16), `modelId` (str, 16), `serialNumber` (str, 10 -
  MASKED, not printed), `signature` (str, 35), `type` (str, 5),
  `firstSeenTimestamp` (str, 13), `timestamp` (str, 13),
  `reportedToAnalytics` (bool).
  This host has **1** entry in the known list.
- Per-device battery telemetry is stored under synthetic top-level keys
  that embed the device model id, e.g. `battery/g502x-lightspeed/percentage`
  (`percentage`, `time`) and `battery/g502x-lightspeed/warning`
  (`deviceId`, `level`, `percentage`, `time`). The key name is a model
  identifier, not a secret.

### Profiles

- `profiles.profiles[]` - one entry per profile. Per entry:
  `id` (uuid str, 36), `name` (str, 20), `applicationId` (uuid str, 36),
  `activeForApplication` (bool), and `assignments[]` (27 entries on this
  host), each `{ cardId (uuid 36), slotId (str, 35) }`.
  Note: profiles are keyed by **applicationId**, not directly by a device.
  This host has **1** profile.
- `profiles/auto_switching/migrated` (bool) and
  `profiles/auto_switching/s_last_used_profile` (uuid str, 36) carry the
  auto-switch state.

### Settings (scalars and catalogs)

- Top-level scalar settings include: `autostart` (bool), `brand` (str, 8),
  `created` / `first_run_version` / `last_run_version` /
  `release_notes_build_id` (version/build strings), `language` (str, 5),
  `home_layout`, `gl_enabled`, `gl_tab_visible`,
  `mouse_buttons_swapped`, `notifications_enabled`,
  `lock_notifications_enabled`, `low_battery_notifications_enabled`,
  `device_recommendation_enabled`, `dismissed_device_recommendation_id`,
  `onboarding_shown`, `profile_setup_popup_shown`, `webcam_in_use` (bool),
  `settings_transferred` (bool), `marketing_emails_optin_shown` (bool).
- `cards.cards[]` - the 99 card (button/attribute) definitions:
  `attribute` (str, 28), `category` (str, 6), `id` (uuid 36), `name`,
  `readOnly` (bool), and optional `arcSettings { controlPoints[], curve,
  deadZone }`.
- `applications.applications[]` - detected applications: `applicationId`,
  `databaseId`, `name`, `version`, `categoryColors[]`, `commands[]`
  (44 entries: `cardId`, `category`, `name`).
- `analytics` - `{ hostId (str, 64 - MASKED, hashed device/analytics id),
  region (str, 2), versionNumber, pendingUserPrompt, userPrompted }`.
  Contains the one value with credential-like shape; kept masked.
- `installed_integrations` (array of 4), `integration_manager_settings`
  (`allowLedSdk` bool), `crash_reporting`, `scanned_applications` (keyed
  by application uuid -> `detectedTime`), `lighting_custom_palette`,
  `lighting_sleep`, and assorted migration/version flags.

## Implications for Gearport / Gearport

1. There are no per-device or per-profile SQL tables in `settings.db`.
   Device identity lives in `devices/known.knownList[]`; per-application
   profile bindings live in `profiles.profiles[].assignments[]` keyed by
   `applicationId`.
2. The whole config is one mutable JSON blob rewritten in place, so the
   `-wal` can grow to megabytes even when the committed state is tiny.
   Readers should checkpoint or tolerate a large WAL.
3. `serialNumber` and `analytics.hostId` are the only credential-shaped
   fields; treat them as sensitive and never log or commit them.
4. Sibling store `privacy_settings.db` (20,480 bytes + wal/shm) exists in
   the same folder and is out of scope for this schema note.

## Reproduction

    mkdir -p tmp
    cp "C:/Users/Greensneak/AppData/Local/LGHUB/settings.db"{,-wal,-shm} tmp/
    # open read-only with sqlite3; see tmp/inspect_ghub*.py for the probes