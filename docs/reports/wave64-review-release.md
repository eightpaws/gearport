# wave64 review w16: can a release be cut now - tags, version, scripts, publish flow

Stream w16, read-only audit of the release-cut surface. Base: branch wave64/w16 at
770c33f1 (merge of wave63/w16 into develop), 34 commits after tag v0.1.2, 33 commits
ahead of origin/develop (6b3e5048, confirmed live via `git ls-remote --heads origin`).
No files outside this report were edited. Evidence commands were run against this
checkout on the audit date; outputs quoted inline.

## Verdict

**No, a release cannot be cut right now.** The workspace version is 0.1.2, its tag
v0.1.2 already exists (own release, on origin, annotated, pointing at an ancestor of
HEAD), and every natural next step is squatted on origin by foreign-lineage tags.
Both release paths are hard-blocked until a maintainer decides between deleting the
legacy tags on origin or jumping the version above every occupied name. Details and
the exact options below.

## P1

### P1-1: next version names are occupied on origin; both release paths refuse

Fresh evidence (`git ls-remote --tags origin`, run during this audit):

- origin carries 79 stable/beta tags. Stable ladder: v0.0.1, v0.1.0-v0.1.4, v0.2.0,
  v0.3.0-v0.3.4, v0.4.0-v0.4.1, v0.5.0-v0.5.3, v0.6.0-v0.6.27, v0.7.0-v0.7.7,
  v0.7.10, v0.8.0-v0.8.20, v0.9.0. Betas: v0.8.21-beta.58, v0.9.1-beta.144.
- This repo additionally holds local-only tags v0.9.1 and v0.9.2 that are NOT on
  origin (set difference computed from `git tag` vs the ls-remote output).
- v0.1.3 -> 6e782574 "chore: release v0.1.3" (2026-05-31) and v0.1.4 -> dcd38abd
  "chore: release v0.1.4 (#12)" (2026-05-31): foreign AprilNEA lineage
  (`git merge-base --is-ancestor <tag> HEAD` reports no for both). Same for the rest
  of the ladder up to v0.9.0: none are ancestors of the current develop tip.
- v0.1.2 -> 3971328d (2026-12-30) IS an ancestor of HEAD; annotated tag; the repo's
  own release. `gh release list --repo eightpaws/gearport` shows exactly three
  GitHub Releases: v0.1.0, v0.1.1, v0.1.2 (all ours, latest marked Latest). None of
  the squatted tag names has a GitHub Release attached on origin - they occupy tag
  names only, no published asset conflicts.
- Consequence for release-plz: computing the next patch from workspace version 0.1.2
  lands on occupied v0.1.3. Consequence for scripts\publish-release.cmd: the tag
  guard at :116-126 refuses an existing local OR remote v<version> before any build,
  so `publish-release.cmd --push` fails deterministically today. This matches
  wave63 w14 P1-1; re-verified, still true at this head.

Compounding policy contradiction (unchanged since wave63 w14 P1-1): AGENTS.md
"Releases" assigns stable-tag creation exclusively to release-plz and prerelease.yml,
while scripts\publish-release.cmd:141 hand-creates `git tag -a %TAG%`, pushes it
(:153) and creates the GitHub Release (:159). The fork wiring is deliberate on the
CI side - .github/workflows/release.yml:3-8 ignores all v* tags precisely so the
upstream pipeline does not fight the fork script - but guidance and script still say
opposite things. Whichever wins, one of the two must change before the next cut;
guidance edits belong to maintainers (flagged, not edited here).

### P1-2: exact next free version and the decision this forces

Occupied-name sets relevant to a future tag, measured:

- origin: everything listed in P1-1 up to v0.9.0 (plus the two betas).
- this repository (shared .git with the worktree, so the publisher sees these too):
  the origin set PLUS local-only v0.9.1 and v0.9.2.

Therefore:

- Smallest unoccupied semver above the current 0.1.2: **v0.1.5**. Verified absent
  both on origin (`git ls-remote` grep for v0.1.[5-9]: 0 hits) and locally
  (`git tag -l 'v0.1.[5-9]'`: empty). Only v0.1.3 and v0.1.4 are taken inside the
  0.1.x patch line. Skipping two names is legal semver but reads as arbitrary.
- Smallest version free in BOTH origin and this repo above the whole ladder:
  **v0.9.3** (v0.9.1/v0.9.2 are blocked by the local tags even though origin lacks
  them). Jumping 0.1.2 -> 0.9.3 is semantically loud; a maintainer may prefer any
  value clear of every occupied name (e.g. a round jump) - the constraint is only
  "above every name in the union of origin and local tag sets".
- Alternative that keeps the version ladder sane: delete the foreign-lineage tags
  (v0.1.3 ... v0.9.0 and the two betas) on origin, prune the stale local refs, and
  v0.1.3 opens up again. Since no squatted tag has a GitHub Release here, deletion
  destroys no published artifact on this repo - but it is destructive on a shared
  remote and is a release-policy call, not a review fix. Unresolved: needs the
  maintainer.

## P2

### P2-1: version string appears in five places; any bump must move all of them

Cargo.toml carries `version = "0.1.2"` five times: workspace.package at :49 plus
workspace.dependencies pins at :62 (gearport-hidpp), :63 (gearport-device-registry),
:64 (gearport-fixture), :65 (gearport-async-hid). release-plz moves these together;
a manual bump (which the fork path effectively is) must update all five or the
published crates resolve inconsistently. Today findstr /b /c:"version = " matches
exactly one line (:49; the dependency pins are indented), so publish-release.cmd:101,
package-msi.cmd:21 and build-release.cmd:135 agree - but build-release keeps the LAST
match while the other two keep the FIRST (wave63 w14 P2-3); the class stays latent
until a second top-level line appears.

### P2-2: version-suffixed script names become stale on the next cut

Three scripts embed "0.1.2" in their filename and internals:

- scripts\gate-0.1.2.cmd (name; invokes scripts\check-wxs-0.1.2.ps1 at :35).
- scripts\check-wxs-0.1.2.ps1 (name; header :3).
- scripts\acceptance-0.1.2.ps1 (name; default parameter `-Version "0.1.2"` at :46).

References that must move with a rename: docs\USAGE.md:29, docs\reports\gate-0.1.2.md,
docs\reports\wxs-check.md:40-48, docs\reports\release-0.1.2.md:21-35. Wave64 w4 fixes
gate internals but is explicitly barred from renaming ("Do not rename scripts here"),
so the renames remain open work for whoever owns the next release prep. Until then
the names lie about the version they certify, cosmetic but confusing.

### P2-3: beta pipeline still assumes master

Carried from wave63 w14 P2-7, unchanged: prerelease.yml documents running from
`master`, while the trunk is develop (master is an ancestor far behind). Irrelevant
to a stable cut via publish-release.cmd, but part of "can we ship" honesty: the beta
leg would tag a stale commit if dispatched per its own docs. Guidance fix belongs to
maintainers.

## Facts on the --push flow (audit asked; nothing broken found)

Verified against scripts\publish-release.cmd at this head, line numbers current:

- Argument scan is exhaustive; unknown args abort before any build (:48-84);
  GEARPORT_NO_PUSH=1 vetoes --push (:66, :85-87).
- --push requires branch == develop (:92-97); this worktree is on wave64/w16, so a
  cut must happen from the main tree on develop - expected, noted for the operator.
- Dirty-tree guard (:106-110); version parsed from the single Cargo.toml line (:100-102).
- Tag guard refuses existing local (:116-120) and remote (:121-126) v<version>
  before building - the exact check that blocks v0.1.3 today.
- Order: build-release + overlay (:129-134), MSI + SHA256SUMS (:136-138), local
  annotated tag (:140-142), only then push develop and tag (:150-154) and
  `gh release create` with MSI and SHA256SUMS against eightpaws/gearport (:156-159).
  Updater contract unaffected: platform/updater.rs reads the newest GitHub Release
  of the same owner/repo with SHA256SUMS verification (wave63 w14 informational).
- Pushing develop publishes all 33 commits currently ahead of origin/develop; that
  is inherent to the flow, flagged so nobody is surprised mid-push.

## Areas verified clean (no gaps found)

- GitHub Releases on origin contain only our three releases (v0.1.0/0.1.1/0.1.2);
  squatted tags carry no release objects here, so tag deletion (option A) or a
  version jump (option B) both avoid asset collisions on this repo.
- Tag v0.1.2 is annotated, on origin, and an ancestor of HEAD - the "released" point
  is real history, and the 34-commit delta to HEAD is what a next cut would cover.
- cargo-msvc.cmd is git-tracked at the repo root (git ls-files), so the wrapper the
  publisher calls resolves in any checkout of this commit.
- Version agreement across the three consuming scripts today (single matching
  Cargo.toml line); no disagreement is possible at the current tree shape.

## Unresolved / needs a maintainer decision

- Which way out of the tag squatting: delete foreign tags on origin (freeing v0.1.3)
  or jump the version (minimum unambiguous target free everywhere: v0.9.3; minimal
  in-ladder skip: v0.1.5). Destructive-on-remote options are not for a review stream
  to execute.
- Whether AGENTS.md (release-plz owns tags) or publish-release.cmd (hand-cut tags)
  is the intended future; both cannot stay true.