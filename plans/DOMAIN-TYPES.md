# PLAN: domain types (DOMAIN-TYPES)

> **COMPLETE (D1) - roadmap step 6 of TARGET-ARCHITECTURE.md.** Written at
> `bd9788f` from a fresh-eyes reviewer assessment, revised per reviewer
> passes, shrunk to D1-only at `ae8e248` (see *Scope decision*), D1
> delivered at `900257f`, docs at the final commit. Continues the
> NARROW-TYPES plans (NARROW-TYPES-AT-BOUNDARIES and
> NARROW-TYPES-RESIDUAL, both COMPLETE - history only). D2-D4 are parked,
> not delivered.

Task: give the domain values that are still raw `i32`/`u8` real types -
newtypes and enums for rooms, palette indices, audio notes/pan and tile
slots - so an invariant lives in the type once instead of being
re-proven by `expect("level 0..59")` / `try_from(..).expect(..)` at every
use site. This is TARGET-ARCHITECTURE principle 6 ("types carry
meaning"). The roadmap sentence says "rooms, tiles, positions, colours
and notes"; this plan deliberately narrows it. The tile-*cell* domain
and pixel positions stay `i32` (rationale under *Deferred*), because
physics probes transiently negative / out-of-range cells mid-jump.
The crisp, high-certainty domains are rooms, palette indices,
notes/pan and the tile slot.

Line anchors are at `bd9788f` and will drift; treat them as "as of
writing".

## Scope decision (2026-11-27, at `ae8e248`)

Shrunk to **D1 (`RoomId`) only**; D2-D4 are parked, not deleted. A
fresh-eyes necessity review found the plan's yield is mostly
consolidation of guards that never fire: the ~110 `.expect(` / 84
`try_from(` are data-guaranteed invariants that the arrays
bounds-panic on anyway, on paths the 73 goldens cover. The concrete
payoffs that survive that test are all in D1: the one live
out-of-range producer (replay `set level` parses an unchecked `i32`,
`replay.rs:122-123,283` - `RoomId` turns it into a clean script
error), the confusable same-typed `i32` signatures
(`erase_item(level, tile)` `levels.rs:4977`; `rope.draw`'s adjacent
`i32`s `rope.rs:205-211`), and writing the `map` 0-sentinel ambiguity
down where it lives (`rope.rs:283-284`).

Parked, with rationale:

- **D2 `PaletteIndex`** - worst value-per-churn: it threads through
  ~30-40 of video.rs's draw/text param sites, AND unifying the nibble
  decodes would silently change the data-typo path (`init` decodes
  masked, `levels.rs:5072`; `erase_item` decodes guarded,
  `levels.rs:4986`) - a behaviour change the golden-safety clause did
  not acknowledge. Needs its own audit before anyone revives it.
- **D3 `Note`/`Pan`** - notes/pans are data-guaranteed (scores <= 72,
  SFX pitches <= 96, all < 128); the types only relocate the panic to
  a constructor. ~zero live safety.
- **D4 `TileSlot`** - removes exactly 1 expect (`levels.rs:5067`) for
  a DSL retype whose glyph validation is already compile-time.

## Baseline metrics (re-measured at `bd9788f`)

| metric | count | note |
|---|---|---|
| `.expect(` in src/ | 110 | was 149 at the `b76a605` baseline; steps 3-5 removed 39 |
| `try_from(` in src/ | 84 | 85 occurrences; 82 lines chained to `.expect` |
| lines mentioning `i32` | 315 | up from 299 at baseline (platform plumbing moved in) |
| `pub(crate) fn` | 135 | now ~108 methods / ~27 free fns after METHODS (brace-depth approx) |

DOMAIN-TYPES should move the first two down by carrying invariants in
types. The payoff is the invariant carrier, not the raw count.

## Why these four domains, and not tile-cells/positions

- The tile-*cell* index (0..512, but transiently negative mid-jump)
  is a documented, deliberate `i32`-with-one-checked-boundary design:
  `levels.rs:4992-4996` (tile-domain boundary comment) and
  `miner.rs:166` (`if tile < 0 || tile == 512`), `miner.rs:265`
  (`tile_base + 64`). Typing it would fight that written rationale for
  golden-pinned risk with no invariant gained.
- Pixel positions pervade bit-packed arithmetic (`tile_2_pixel`,
  `video.rs:53`; `buf_index`, `video.rs:582`) and are the C layout;
  a `PixelPos` newtype is a later phase only if it earns its keep.
- `Game.die_level` (`game.rs:143`) is a *dim* level 0..=15, not a room.
  Do not sweep it into `RoomId`; give it its own type only if a real
  invariant exists.

## Design

### D1: `RoomId` - newtype over `u8`, invariant 0..=59

- `pub(crate) struct RoomId(u8)` with a `const fn from_index(v: u8) ->
  RoomId` that const-asserts `v <= 59` (for the room consts) and a
  runtime `try_from_index(v: i32) -> Option<RoomId>` (for parsing).
  `usize::from(room.0)` replaces `usize::try_from(level).expect(...)`,
  so both the `try_from` and the `expect` disappear at each index site.
- `Game.level: i32` -> `RoomId` (`game.rs:116`); the ten room consts
  (`game.rs:27-36`, `THEDRIVE`..`THEBEACH`) become `RoomId` consts.
- Table indexing by `RoomId`: `LEVEL_BORDER` (`game.rs:302`),
  `LEVEL_DATA` (`levels.rs:5132`), `ROBOT_START` (`robots.rs:1398`).
  These kill the seven `expect("level 0..59")` sites:
  `game.rs:323,388,545`, `levels.rs:4980,5054,5132`, `robots.rs:1398`.
- `cheat_level_select` (`cheat.rs:63-91`): the only arithmetic is
  `level += 30` (Shift) then `level -= 1` over matched position
  `1..=30`; do it in `u8` and construct `RoomId` once.
- Replay `set level N` (`replay.rs:121-123,283`): parse via
  `try_from_index`; out-of-range becomes a script parse error naming
  `level 0..=59` instead of an index panic.
- `LevelData.map: [i32; 4]` and the `exit!` DSL (`levels.rs:36,121-128`)
  stay `i32`: the C layout uses `0` as the "no exit" sentinel, which
  collides with valid room 0. Document that collision on the field.
  `level_dir` (`levels.rs:5131`) keeps returning `i32`;
  `game_change_level` (`game.rs:559,572`) re-wraps the returned map
  cell with a documented constructor carrying a
  `debug_assert!(cell <= 59)` (the cells are data-guaranteed rooms or
  the 0 sentinel; that guarantee is data-level, not checked).
  `rope.rs:283-284`'s raw `== 0` no-exit test keeps taking `i32` (or an
  `is_no_exit()` helper); `miner.rs:144-148`'s `NIGHTMAREROOM` compare
  takes `RoomId`. Converting map values to an `Option<RoomId>`-style
  type is a possible later phase (it changes `level_dir`'s return) and
  is NOT in D1.
- Golden coverage: all 60 rooms via `sweep-00..59`, plus transitions,
  cheat, victory/death/gameover scenarios.

### D2: `PaletteIndex` - newtype over `u8`, invariant 0..=15

Name is `PaletteIndex`, not `Colour`: `Colour` is already the RGB
struct in `misc.rs:5-9`.

- `pub(crate) struct PaletteIndex(u8)` (home: `misc.rs`, next to the
  RGB `Colour` struct) with a `const fn from_nibble` (masked `& 0xf`)
  for the attr-decode sites.
- Carriers: `Pixel.ink` (`video.rs:58-61`), `Tile.paper`/`Tile.ink`
  (`levels.rs:5123-5129`, `[u8; 3]` arrays), `Video.border` +
  `set_border` (`video.rs:71,98-102`; `border_index()` still returns
  `usize` at the platform boundary).
- Retype `LEVEL_BORDER: [i32; 60]` (`game.rs:302`) to
  `[PaletteIndex; 60]`. This kills the three
  `expect("border palette index")` sites (`game.rs:325,390,546`).
- The nibble decodes become `PaletteIndex::from_nibble(..)`:
  `u8::try_from(attr >> 4).expect(..)` (`levels.rs:4986`),
  `(attr & 15) as u8` (`:4987`), `((info.attr >> 4) & 0xf) as u8`
  (`:5072`), `(info.attr & 0xf) as u8` (`:5073`), `(item & 3) + 3`
  (`:5076`). Those `as` sites are the deliberate masked-narrowing stays
  the cast lints currently permit, now expressed as one checked
  constructor.
- Risk: very low. `VIDEO_COLOUR: [Colour; 16]` indexing takes
  `usize::from(palette.0)`.

### D3: `Note` + `Pan` in audio.rs

- `Note(u8)` 0..=127: indexes `FREQUENCY_TABLE: [u32; 128]`
  (`audio.rs:164-181`). Today's guard is only `>= 0`; the type makes
  the real table bound explicit.
- `Pan(u8)` 0..=256: the full stereo axis. `channel_stereo`
  (`audio.rs:403-410`) does `256 - pan` / `pan`, so both extremes are
  real values. The `PAN_TABLE: [i32; 241]` sub-invariant (0..=240)
  stays where it lives today: as the bare array index inside
  `channel_pan` (`audio.rs:412-415`), so a pan > 240 there is the same
  hard index panic as now - no behaviour change. Both send paths then
  typecheck: Willy's x (0..=240) via `WillySfx`, and the arrow SFX's
  256/0 extremes (`robots.rs:1309,1315`) through the same
  `AudioCommand::Sfx` pan field (`channel_stereo(ch, 256 - pan, pan)`,
  `audio.rs:491-492`).
- Type the note/pan fields of `AudioCommand::Sfx` / `WillySfx`
  (`audio.rs:446-447`).
- The five table-site expects (`audio.rs:488,494,508,512,605` -
  `pan >= 0` / `note >= 0`) fall; 1-2 range checks reappear once,
  inside the `Note`/`Pan` constructors (score byte -> `Note`,
  `miner.x` -> `Pan`).
- Risk: low; audio values are pinned by the goldens and the audio
  unit tests.

### D4: `TileSlot` - newtype over `u8`, invariant 0..=9

- `TileSlot(u8)` for the room's ten tile slots: `LevelData.data`
  values, and the `info: [LevelInfo; 10]` / `gfx: [[u8; 8]; 10]` slot
  indices (`levels.rs:33-42`).
- The `level!` DSL grid glyphs (`.`, `1`-`9`, `levels.rs:130+`) map to
  `TileSlot` in the const parser (a bad glyph stays a compile error).
- Kills `expect("tile index 0..=9")` (`levels.rs:5067`). The item
  expects `expect("item pos >= 0")` (`levels.rs:4971`) and
  `expect("item tile is non-negative")` (`levels.rs:4979`) guard the
  0..511 cell domain - deferred (see *Deferred*), not slot-domain.
- Contained in `levels.rs` + the DSL. Risk: low-medium (the DSL is the
  unreviewable part of the tables, so the goldens are the real gate).

### Deferred (with rationale, do not pull into D1-D4)

- Tile-cell `TileIndex` over the 0..512 physics domain and `PixelPos`:
  see *Why these four* above (`levels.rs:4992-4996`, `miner.rs:166`).
  The item-position expects at `levels.rs:4971,4979` live here too.
- `LevelData.map` exit values as `Option<RoomId>`: changes
  `level_dir`'s return and the 0-sentinel collision; revisit after D1
  if the call sites want it.
- `die_level` as its own dim-level type.

## Golden safety

Every phase is behaviour-preserving: the goldens pin per-frame video
and audio hashes, and `UPDATE_GOLDEN=1` is never part of this plan. A
newtype is a zero-cost wrapper; the only behaviour-visible change
allowed is replay's `set level` out-of-range turning from an index
panic into a clean script error (a parse-time message, not a frame).
Run the full `cargo test` golden suite after every commit.

## Phases (one commit each, gates + reviewer after each)

Only **D1** and **D5** execute; D2-D4 are parked (see *Scope decision*).

| phase | scope | shape |
|---|---|---|
| D1 - DONE `900257f` | `RoomId` | common.rs (or game.rs) newtype + consts; `Game.level`, room consts, `LEVEL_BORDER`/`LEVEL_DATA`/`ROBOT_START` indexing, cheat select, replay `set level`, `level_dir`; miner.rs:144-148 and rope.rs:283-284 convert; the 7 level expects fall; `map` stays `i32` with a documented sentinel and a `debug_assert`-style re-wrap in `game_change_level` (`room_from_map_cell`) |
| D2 - PARKED | `PaletteIndex` | parked: worst churn ratio + unacknowledged masking change on the nibble-decode path (`levels.rs:4986` vs `:5072`) |
| D3 - PARKED | `Note` + `Pan` | parked: data-guaranteed bounds, panics only relocate to constructors |
| D4 - PARKED | `TileSlot` | parked: removes 1 expect for a DSL retype already compile-time-validated |
| D5 - this commit | docs | AGENTS.md module table, TARGET-ARCHITECTURE step 6 + yardstick refresh, plans/README, ROOMS.md, this plan's Status; also repair the stale lines listed below |

D5 also repairs the doc staleness the reviewer flagged at `bd9788f`:
`TARGET-ARCHITECTURE.md:189` ("24 scenarios" is the test-fn count; 73
scenario files), `:199` ("1 file with thread_local!" - now 0 since
`e0030ad`), `:201`/principle 7 (the `MIXER` Mutex target cell - reword
to match step 5's shipped reality: game code never holds the lock
beyond one batch-apply), `:209` ("135 vs 22" - now ~108 methods /
~27 free), `:210-212` (stale "today" cells: `i32` 295 / `.expect(` 149
/ `try_from` 81 - refresh to HEAD), `:214-216` ("one FNV constant" -
two, `replay.rs:205,208`), `:288-304` (dead step-5 audit line numbers -
mark "as of audit"), and `ROOMS.md:23` (`GAME_STATE.level` ->
`Game.level`).

## Gates and verification

- The four cargo gates after every commit: `cargo fmt --check`,
  `cargo clippy --all-targets --locked -- -D warnings`, `cargo test
  --locked` (goldens byte-identical), `cargo build --locked`. Never
  `UPDATE_GOLDEN=1`.
- Per-phase metric recording: `.expect(` and `try_from(` counts (from
  110 / 84) and the phase's target expects falling; paste the grep
  counts into the phase commit body.
- Cast lints stay denied: newtypes must use `usize::from` /
  `u8::from`-style lossless conversions, not `as`, at boundaries.
- Reviewer after each phase, given the phase diff and this plan.
- New code should digit-group long literals and backtick doc words where
  cheap; the 221-literal cleanup from the TARGET-ARCHITECTURE decision
  record is now a standalone tiny mechanical commit (D3 is parked), not
  a gate. Full `clippy::pedantic` is deliberately not enforced (roadmap
  step 7 dropped at `4166639`).

## Size estimate

| phase | files | risk |
|---|---|---|
| D1 | common.rs or game.rs, game.rs, levels.rs, robots.rs, cheat.rs, replay.rs, miner.rs, rope.rs | medium: ~8 files, ~40 sites; all rooms/transitions/cheat golden-covered |
| D2-D4 | parked | see *Scope decision* |
| D5 | 4 docs (TARGET-ARCHITECTURE, AGENTS.md, plans/README, ROOMS.md) | - |

## Status

COMPLETE at `900257f` (D1) + this docs commit (D5). D2-D4 parked per the
*Scope decision* at `ae8e248`.

- D1 `900257f`: `RoomId` newtype (common.rs) for `Game.level`, the room
  consts and the 60-entry table indexing; `level_dir`,
  `LevelsFx::init`/`erase_item`, `RobotsState::init`/`robots_for`,
  `RopeState::draw`/`init`, `MinerFx::save` take `RoomId`;
  `cheat_level_select` does its arithmetic in `u8`; replay `set level`
  validates `0..=59` at parse time; `title.rs` drops its duplicate
  `THEBATHROOM` const. Gates green (fmt/clippy/test/build, goldens
  byte-identical, 24 passed). Metrics: `.expect(` 110 -> 103,
  `try_from(` 84 -> 79; the seven `expect("level 0..59")` are gone.
  reviewer-d1 ACCEPT-with-nits (nits are D5/cosmetic items).
- D5 (this commit): docs only - this Status, plans/README, TARGET-
  ARCHITECTURE step 6 + Status + yardstick/trend refresh, ROOMS.md:23,
  AGENTS.md plan-index line, and the stale-line repairs listed above.

Parked nits to pick up only if someone revives D2-D4 or does a cosmetic
pass: `video.rs:203 draw_miner(.., level: i32)` is a sprite attr-split
shift, not a room (rename to `attr_split`); `levels.rs:62-64` DSL bullet
overstates a coded no-exit guard (the sentinel is empirical, walled
edges - see `LevelData.map`).

Roadmap note: step 7 (PEDANTIC) was dropped at `4166639` - full
`clippy::pedantic` enforcement buys no correctness over the curated
deny-list and would tax deliberate design (see TARGET-ARCHITECTURE
step 7). The only keeper, digit-grouping the 221 `unreadable_literal`
sites in the pinned tables, is a standalone cleanup that lands as its
own tiny mechanical commit; it is not a gate. DOMAIN-TYPES is
now the last open roadmap item, scoped to D1 (`RoomId`) only.
