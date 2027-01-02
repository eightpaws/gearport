# wave70 w14 review: GPUI layout for the two-column G710 panel

Scope: read-only layout review at HEAD `7a146a2c` (branch `wave70/w14`). Goal: audit
the existing G710 panel and its hosting in the device-detail screen, and give w4 a
concrete recipe for a two-column, Logitech-like panel that stays readable at the
target 1456x859 window and never overflows at the 720x680 minimum. Files traced:
`features/g710/panel.rs`, `features/g710/mod.rs`, `state/g710.rs`, `app/detail.rs`,
`app/home.rs`, `app/widgets.rs` (top bar only), `ui/theme.rs`, `ui/spacing.rs`,
`ui/components.rs`, `windows/main_window.rs`.

## Layout facts the redesign must respect (verified)

Shell and budgets:

- Main window: preferred 1280x820, minimum 720x680
  (`windows/main_window.rs:19-31`). The 1456x859 target fits the preference easily.
- Detail shell: identity top bar, then `detail_content` lays an `h_flex` of the
  navigation rail (`DETAIL_RAIL_W = 168 px`, fixed, `app/detail.rs:186-192`) beside
  the active section (`detail.rs:195-217`).
- Every tab body goes through `tab_body` (`app/detail.rs:402-417`): a
  `Scrollable` keyed by tab, padded `SCREEN_PAD` (20 px at 100 % scale,
  `ui/spacing.rs`), content capped at a `ContentWidth` semantic width
  (`ui/theme.rs:59-88`): Narrow 440, Small 560, Medium 680, Large 920,
  ExtraLarge 980, DoubleExtraLarge 1040 px at 100 %. Widths are rems, so they
  scale with the interface-size setting; pixels stay for geometry.
- Controls rhythm: `CONTROL_H = 30 px`, applied by `control_button`
  (`ui/theme.rs:52`, `ui/components.rs:38-42`).

Current G710 panel and hosting:

- `G710Panel::render` (`features/g710/panel.rs:345-409`) is a single-column
  `v_flex().w_full().gap_3()`: refresh/backup/rollback row, brightness label plus
  slider, four LED-bit buttons, game-mode button, the G-key bindings section
  (header, column headers, six picker rows, Apply), the M1-M3 profile row, three
  limit-note captions, and one joined status line.
- Hosting is the problem: `device_tab` (`app/detail.rs:1008-1062`) wraps the panel
  in a `PanelCard` titled "G710+" as the LAST child of a `v_flex` inside
  `tab_body(DetailTab::Device, ContentWidth::Small, ...)`. Two consequences:
  1. Width: the panel gets at most 560 px at 100 % scale, minus card padding -
     too tight for a comfortable two-column layout.
  2. Position: it sits below device details, the keyboard card, backlight,
     profiles, and the configuration card, so at any normal window size it starts
     below the fold and requires scrolling.
- w4 may only touch `features/g710/panel.rs` (+ state tests), so the hosting
  change belongs to w7; w4's job is to make the panel correct inside whatever
  width it is handed. The recipe below degrades safely at 560 px and shines at
  1040 px.

Precedents for two-column tab bodies already in the codebase:

- Pointer tab (`app/detail.rs:486-516`): `ContentWidth::Large` (920 px),
  `h_flex().w_full().items_stretch().gap_4().flex_wrap()`, cards sized by named
  `Rems` constants with explicit minimums (`POINTER_CARD_MIN_W` etc.).
- Light tab (`app/detail.rs:980-1004`): `ContentWidth::ExtraLarge` (980 px),
  visual beside a `w(rems(25.)/min_w(rems(22.5)))` controls column, same
  `flex_wrap` fallback.
- Flexible text truncation precedent: the header name uses
  `flex_1().min_w_0().truncate()` (`app/detail.rs:83-89`). Without `min_w_0` a
  flex child refuses to shrink below its content and pushes siblings out.
- Image fitting precedent: `device_image` / gallery cards deliberately use
  `max_*` sizing with `object_fit: Contain` because `size_full` makes gpui fall
  back to raw pixel dimensions and crop (`app/home.rs:665-672`,
  `home.rs:262-287`); the gallery photo stage is a fixed `GALLERY_PHOTO_H = 196 px`
  box (`ui/theme.rs:121`).

## Findings

P1 - The panel cannot host a real two-column layout where it lives today.
At `ContentWidth::Small` the usable inner width is roughly 560 px minus
`CARD_PAD`; a photo column plus a commands column will collapse. Action split:
w4 builds the responsive `h_flex` (recipe below); w7 raises the hosting to
`ContentWidth::DoubleExtraLarge` (1040 px) and moves the G710 card to the top of
the Device tab stack (or gives it the main area), which is exactly what the w7
task description asks for. Until w7 lands, the `flex_wrap` fallback keeps the
single stacked reading order, so nothing breaks mid-wave.

P1 - Selector contract mismatch. The contract renames things: profile buttons
become `g710-layer-1..3` plus `g710-layer-mr`, while the current buttons are
`g710-profile-1..3` (`panel.rs:317-342`) with no MR control at all; the current
LED-bit row owns `g710-m1/m2/m3/m-r`. The w4 rewrite must not leave two owners
of "layer selection": decide whether the profile row and the LED-bit row merge
into the new top bar (they toggle the same nibble) or stay distinct, and keep
exactly one selector set. Existing tests pin the old names
(`panel.rs:593-605, 652-676`), so the state-test allowance in w4's file list is
where those assertions move.

P2 - Locale borrowing becomes stale. The Apply button borrows
`import_wizard.apply` with an explicit note that this wave may not touch locales
(`panel.rs:296-298`). The contract now ships `g710.apply_bindings`, so once w6
lands, switch the label and drop the borrow; ordering note for the merge: w4's
final form depends on w6's keys existing.

P2 - The status line is one unbounded join. `status_text` concatenates every
report field with " · " separators (`panel.rs:466-505`) into a single
`text_body` div. It wraps, but at narrow widths a long rollback-notes report
produces an unreadable paragraph and variable height that shifts everything
below. In the redesign, render status as labeled caption rows (one fact per
row) or keep the summary line with `.truncate()` and put details in a tooltip;
either way keep `status_text`'s pure functions tested as-is - they are good unit
tests already.

P3 - Brightness row is unconstrained. The slider sits in an `h_flex` next to its
label with no width bound (`panel.rs:379-388`); in a narrower column it still
works, but pair label and slider with an explicit max width (say
`div().max_w(px(320))`) so the control does not stretch oddly in the new layout.

P3 - Row-building pattern must be preserved. `gkey_bindings_section` builds its
rows eagerly into a `Vec` because closures capturing the window context fight
edition-2024 RPIT escape rules (`panel.rs:227-232`). Any new clickable list
(G-keys column, commands panel) should copy this pattern or the compiler will
show why.

## Recipe for the two-column panel (w4)

Element tree, all inside the existing `Render`:

```text
v_flex().w_full().gap_3()                          // root, unchanged outer shape
  profile_bar:                                     // NEW top bar
    h_flex().gap_1()
      control_button("g710-layer-1").label(M1).selected(active==1)
      control_button("g710-layer-2").label(M2).selected(active==2)
      control_button("g710-layer-3").label(M3).selected(active==3)
      control_button("g710-layer-mr").label(MR)    // LED bit 0x08 toggle look
  body:                                            // THE two columns
    h_flex().w_full().gap_4().items_start().flex_wrap()
      keyboard_col:                                // left
        div().flex_1().min_w(px(300))
          photo_stage:
            div().w_full().h(px(260)).overflow_hidden()
              img(g710-plus asset, object_fit Contain, max_w/full max_h/full)
          gkey_list:                               // six rows, clickable
            v_flex().gap_1()
              control_button("g710-gkey-{i}").label("G{i}: {target}")
                .selected(i == picked)             // click selects for assignment
      commands_col:                                // right
        div().w(rems(15.)).min_w(rems(13.))
          header: tr!(g710.commands)
          v_flex().gap_1()
            row per target (F1..F12 first):
              control_button(id).label(name).selected(picked_target == t)
          Apply: control_button("g710-gkey-apply").label(tr!(g710.apply_bindings))
  retained_controls:                               // below, one compact section
    brightness row (bounded max_w), LED/game-mode as now or merged into
    profile bar per the P1 selector decision, backup/rollback row
  notes_and_status: limit notes, then status as caption rows
```

Concrete numbers (100 % scale):

- Photo: source is 1200x585 (aspect ~2.05:1). A 260 px-tall stage shows it at
  ~533 px wide; at the collapsed 560 px hosting the column is narrower, so rely
  on `Contain` + a fixed stage height, never `size_full` on the img (the crop
  bug is documented at `app/home.rs:665-672`). Give the stage a named constant,
  e.g. `G710_PHOTO_STAGE_H: f32 = 260.` in pixels (geometry follows the px rule).
- Command column: name your constants like the pointer tab does -
  `G710_COMMANDS_W = rems(15.)` (240 px), `G710_COMMANDS_MIN_W = rems(13.)`
  (208 px). Labels are short (`F1`..`F12`, later `Play/Pause`), so 208 px at the
  floor is ample; rows are `CONTROL_H` (30 px) each.
- Left column floor: `min_w(px(300))` keeps the photo legible; below that the
  `flex_wrap` drops the commands column underneath, which is the graceful path
  at the current 560 px hosting.
- Text that can grow (target names, status): always `min_w_0()` + `truncate()`
  on the shrinking side, per the header-name precedent.
- Selection states: gpui-component `Button` already carries `.selected()`
  (used by the detail rail and the G-shift segment), so "active layer",
  "picked G-key", and "picked command" each get the existing selected fill -
  no custom painting, and the design guide's "state must be visible" is met
  with tokens, not raw colors.

Height budget at 1456x859 (100 % scale): top bar 48 + `SCREEN_PAD` x2 +
profile bar ~34 + photo stage 260 + six G rows ~6 x 34 + gap, roughly 560-620 px
for the left column; commands column 12-18 rows x 30 ≈ 400-580 px. Both fit the
~760 px content height without scrolling; anything taller simply scrolls inside
the existing per-tab `Scrollable` - do not add nested scroll areas.

Interaction sequence implied by the contract (click G-key, then command, then
Apply): keep assignment state in the panel entity (`picked: Option<usize>` for
the G-key index; the command pick is the pending target), write it into the
per-layer table on Apply, and send the confirmed `G710Request::Remap` built from
the live state inside the click handler - exactly the existing `send`/
`remap_usages` discipline (`panel.rs:299-312`).

## Test guidance (fits w4's allowance)

Existing harness to reuse verbatim: `TestAppContext` + `gpui_kit::init` +
`register_builtin_themes` + in-memory `Sources` + `add_window_view` +
`window.draw(cx).clear(cx)` + `cx.debug_bounds(selector)` / `simulate_click`
(`panel.rs:576-628`). Additions worth having:

1. Render-selector test: every contract selector exists after draw -
   `g710-layer-1..3`, `g710-layer-mr`, `g710-gkey-1..6`, `g710-gkey-apply`, and
   the retained set (`g710-status`, `g710-backup`, `g710-rollback`,
   `g710-game-mode`). This is the existing name-pinning test updated, not new.
2. Overflow guard: collect `debug_bounds` of the contract selectors and assert
   each rect lies within the drawn viewport width (compare against the root
   element's bounds). Catches a column pushing past the edge at the test window
   size; cheap and deterministic.
3. Assignment flow: click `g710-gkey-2`, click a command row, click Apply;
   assert the intercepted `Command::RunG710` carries `Remap` with the expected
   usage list for layer state - extends `gkey_apply_button_sends_the_default_table`
   rather than replacing it.
4. Pure-state tests (no window): the layer-table model from w3-style state and
   `remap_usages` clamping already have unit coverage; extend only if the panel
   gains new arithmetic.

## Cross-stream notes / unresolved

- w7 owns the hosting fix (width + position). Flagged above as P1; w4 alone
  cannot fully deliver "takes the main area".
- w6 key availability gates the final labels (`g710.apply_bindings`,
  `g710.commands`, `g710.select_key`, `g710.binding_assigned`, layer names).
  Merge order matters; until then the panel compiles against existing keys.
- The MR control is new surface: no current selector, no current request shape
  beyond the LED bit 0x08. If w3 models MR as a toggle of bit 0x08 only, w4's
  button and w3's state must agree on who sends `Leds` vs `Profile` - propose
  resolving in the w4/w3 interface discussion before both land.