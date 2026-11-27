# PLAN: move behaviour onto the owning types (METHODS)

> **COMPLETE — roadmap step 3 of TARGET-ARCHITECTURE.md.** Written and
> reviewed at `c6281bf`; delivered in phases M1-M6 plus this docs
> phase, listed in *Status*.

Task: convert the free-function-with-`game`-parameter style into methods
on the types that own the data (principles 2-3 of TARGET-ARCHITECTURE).
OWNED-GAME-STATE deliberately landed as `fn f(game: &mut Game, ...)` free
fns — mechanical and golden-verified. Phase 8 already showed the target
shape for video: `video_write(pos, text)` became `game.video.write(pos,
text)`. This plan generalizes that to every module.

Rules:

- **Pure behaviour-preserving refactor.** Goldens byte-identical; never
  `UPDATE_GOLDEN=1`. If a gate fails, revert that commit and report.
- One commit per module group (phases below). Don't push.
- Commit messages per AGENTS.md (imperative subject ≤50 chars, 72-col
  body, `Assisted-by:` trailers).
- Gates after every commit: `cargo fmt --check`, `cargo clippy
  --all-targets --locked -- -D warnings`, `cargo test --locked`,
  `cargo build --locked`.
- Spawn the `reviewer` subagent after each phase; apply only what its
  verdict proves.
- Line anchors below were measured at `c6281bf`; re-grep before editing.

---

## Why

- `fn miner_ticker(game: &mut Game)` is C with a context pointer.
  `game.miner.ticker(...)` says who owns the behaviour; the remaining
  parameters are exactly the other owners' data the call lends out.
- Phase 8 (video) proved the shape works and the goldens pin it.
- The borrow checker gets stronger: today `f(game); game.miner.x += 1;`
  while holding nothing is fine but nothing *stops* a by-value fork of a
  `Copy` type inside a free fn; on a method, `self` makes the owner
  explicit and the `Copy` trap (Miner) stays a compile error.

## Inventory (measured at `c6281bf`)

133 `pub(crate) fn` total, 31 `impl` blocks (many are small enum impls).
~61 fns take `game: &Game` / `&mut Game`:

| file | fns taking game |
|---|---|
| game.rs | 16 (do_game_*, game_*, clock_ticker, do_pause_*, do_draw_*, game_draw_*) |
| miner.rs | 7 pub (miner_set_seq/inc_seq/save/restore/init, miner_ticker, miner_drawer; plus private move_left_right/update_dir/do_miner_ticker) |
| levels.rs | 3 (level_init/level_drawer/level_set_border; level_ticker/level_restore_items/level_erase_item already take `&mut LevelsFx`) |
| title.rs | 5 (game_start, do_title_*) |
| loader.rs | 5 (do_loader_*) |
| codes.rs | 4 (do_codes_*, codes_enter) |
| robots.rs | 4 (robots_ticker/drawer/init/flush; robots_draw_cheat takes only video) |
| rope.rs | 3 (rope_tick/rope_draw/rope_init) |
| die.rs | 3 (die_drawer/ticker/init) |
| gameover.rs | 3 (gameover_drawer/ticker/init) |
| dispatch.rs | 4 (run_pending/run_responder/run_ticker/run_drawer) |
| cheat.rs | 3 (cheat_handler/cheat_level_select/cheat_code_entry) |
| game_main.rs | game_frame (+ platform fns that stay free, see Rule C) |

## Design — the conversion rules

- **Rule A — module-state handlers become methods on the module's type.**
  If a body touches only `game.<fx>` plus narrow borrows/copies of other
  owners' fields (scalars, `&Miner`, `&mut Video`, …), it becomes
  `impl <Fx> { fn f(&mut self, ...narrow args...) }`; the body's
  `game.<fx>.x` becomes `self.x`. Call site: `game.<fx>.f(args)`.
  The receiver borrow and the argument borrows are disjoint fields, so
  e.g. `game.robots.ticker(&game.miner, game.clock_ticks)` compiles.
  - robots.rs: `robots_ticker` → `RobotsState::ticker(&mut self, miner:
    &Miner, clock_ticks: i32)`; `robots_drawer` → `drawer(&mut self,
    video: &mut Video)`; `robots_init` → `init(&mut self, level: i32,
    maria_done: bool)`; `robots_flush` → `flush(&mut self)`;
    `robots_draw_cheat` → associated fn `RobotsState::draw_cheat(video:
    &mut Video)` (touches no robot state, only static gfx).
  - rope.rs: `rope_tick` → `RopeState::tick(&mut self)`;
    `rope_draw` → `draw(&mut self, miner: &mut Miner, willy_rope: &mut
    i32, video: &mut Video, level: i32)` (the multi-field case: four
    disjoint field borrows/copies at the call site; `do_rope_drawer`
    reads `game.level` at rope.rs:269); `rope_init` → `init(&mut self,
    level: i32)`.
  - miner.rs: `miner_set_seq`/`miner_inc_seq`/`miner_save`/`miner_restore`
    → `MinerFx` methods (they own seq/timer/store); `miner_draw_sprite`
    stays free (pure: picks a row, calls `video.draw_sprite`);
    `miner_init` → `impl Game` (Rule B: writes `game.miner.*`, then the
    save path).
  - levels.rs: `level_init`/`level_drawer`/`level_ticker`/
    `level_set_border`/`level_restore_items`/`level_erase_item` →
    `LevelsFx` methods; the lookups `level_get_tile_type`/
    `level_get_tile_ramp` → `LevelsFx::tile_type(&self, tile, air,
    jump)` / `tile_ramp(&self, tile)` (call sites and closures pass
    `&game.levels`).
- **Rule B — multi-field orchestrators become `impl Game` in their
  current file.** If a body touches several `Game` fields, it becomes
  `impl Game { pub(crate) fn f(&mut self, ...) }` in the same module
  file (impl blocks may live in any module of the crate); the body's
  `game.` becomes `self.`; call site `f(game, args)` → `game.f(args)`.
  Where a body needs several fields at once, destructure:
  `let Game { miner, levels, video, .. } = self;`. Covers game.rs's
  own fns, miner.rs's `do_miner_ticker`/`miner_ticker`/`miner_drawer`/
  `move_left_right`/`update_dir`, and the screen handlers in
  loader/title/codes/gameover/die/cheat that touch more than their fx.
- **Rule C — the dispatch `run_*` stay free.** The Dispatch-receiver
  form `game.dispatch.run_ticker(game)` is E0499 (`game.dispatch`
  mutably borrowed while whole `game` is passed). An `impl Game {
  fn run_ticker(&mut self) }` would compile, but principle 3 explicitly
  allows `&mut Game` in "the screen state machine", so we keep
  `run_pending`/`run_responder`/`run_ticker`/`run_drawer` as free fns
  taking `&mut Game` (they read a fresh `game.dispatch.screen` copy at
  entry — unchanged). Same for the platform fns in game_main.rs.
  Phase M6 separately moves `game_frame` to `Game::frame` (see M6).
- **Rule D — pure leaves stay free fns.** `jump_step`, `fall_step`,
  `solid_check`, `is_solid`, `ground_check`, `decide_movement`,
  `tile_type_for`, `tile_type_ramp_for`, `level_dir`,
  `level_item_count`, `video_text_width`, `buf_index`, `text_tokens`,
  `map_keycode`, the pacer fns, `GlibcRand` — unchanged, still
  unit-tested directly.
- **Naming.** On module types, drop the now-redundant module prefix
  (Phase 8 already dropped `video_`): `robots_ticker` →
  `RobotsState::ticker`. On `Game`, keep the full name
  (`game.do_game_ticker()` reads fine and preserves the C map). Where a
  rename happens, keep/add the `// C: Robots_Ticker` citation comment
  (TARGET-ARCHITECTURE *Shape parity* rule).
- **Watch.** `unused_variables` on `self` is the stop signal for a
  wrong target type (Rule A vs B). Never "fix" a borrow error by copying
  `self.miner` (not Copy). Keep every golden byte-identical.

## Phases (one commit each, gates + reviewer after each)

| phase | scope | shape |
|---|---|---|
| M1 | robots.rs + rope.rs | Rule A (RobotsState/RopeState methods); rope is the multi-field test case |
| M2 | miner.rs | MinerFx methods + `impl Game` for the miner orchestrators (Rule B) |
| M3 | levels.rs | LevelsFx methods incl. tile lookups (Rule A) |
| M4 | game.rs core | `impl Game` for do_game_*/game_*/clock_*/do_pause_*/do_draw_*/game_draw_* (Rule B) |
| M5 | loader/title/codes/gameover/die/cheat | Rule A where the handler touches only its fx (+ narrow scalars), else Rule B |
| M6 | dispatch.rs + game_main.rs | run_* stay free (Rule C); `game_frame` → `Game::frame` keeping today's params |
| M7 | docs | AGENTS.md module table, TARGET-ARCHITECTURE Status, this plan's Status |

## Gates and verification

- The four cargo gates after every commit; goldens byte-identical.
- M6 note: `Game::frame` keeps today's signature (`&mut self,
  timer_flash: &mut Timer, next_input: impl FnMut() -> Option<Key>`);
  the `FrameInput`/`AudioStatus` unification in TARGET-ARCHITECTURE's
  sketch belongs to PLATFORM-SEAM (step 4), which does not exist yet.
  Both call sites move: game_main.rs `run()` (`game_frame(&mut game,
  ..)` → `game.frame(..)`) and replay.rs:267.
- Grep end states: `grep -rn "fn [a-z_0-9]*(game: &" src/` matches only
  dispatch.rs's `run_*` (and whatever Rule C keeps); `pub(crate) fn`
  count falls from 133 toward the pure-leaf count; `impl` count rises.
- The Copy-trap grep from OWNED-GAME-STATE still applies: no by-value
  `self.miner` reads.
- Reviewer after each phase, given the phase diff and these rules.

## Size estimate

| phase | files | fns | risk |
|---|---|---|---|
| M1 | 2 | ~8 | low; rope multi-field borrow is the test |
| M2 | 1 | ~10 | medium (borrows inside the miner ticker) |
| M3 | 1 | ~8 | low |
| M4 | 1 | ~17 | low semantically, wide |
| M5 | 6 | ~20 | low-medium |
| M6 | 2 | ~5 | low |
| M7 | 3 docs | — | — |

## Review log

**Plan review at `c6281bf`** (reviewer-methods-plan subagent,
reviewer.toml profile): verdict ACCEPT-WITH-CHANGES. It verified the
Rule A disjoint-field borrow claims (receiver + argument borrows of
different fields are legal without two-phase), the Rule C E0499
reasoning, the Rule B any-module impl blocks, and the phase coverage.
Applied its six findings: the levels.rs inventory row; the missing
`level: i32` param on `RopeState::draw` (do_rope_drawer reads
game.level at rope.rs:269); `miner_init` assigned to Rule B; Rule C
reworded to "principle 3's screen-state-machine carve-out" (an
`impl Game` form would compile, we chose free); the M6 note pinning
`Game::frame` to today's signature with FrameInput/AudioStatus deferred
to PLATFORM-SEAM and both call sites named; Rule A restated to allow
narrow borrows of other owners' fields, and `level_dir`/
`level_item_count` added to Rule D's pure list.

## Status

COMPLETE at `bdff85a` (M6) + this docs commit. Phase commits, each
gated (fmt/clippy/test/build, goldens byte-identical) and reviewer-
checked:

- M1 `10a3209` (+ comment fix `323bc4b`): robots.rs/rope.rs -> `impl
  RobotsState` / `impl RopeState` (Rule A). reviewer-m1
  ACCEPT-WITH-CHANGES, applied.
- M2 `22ab2db`: miner.rs -> `impl Game` miner orchestrators + `impl
  MinerFx` methods (Rule B). reviewer-m2 ACCEPT-WITH-CHANGES, applied
  via amend.
- M3 `a703b1a` (+ citation fix `247d85c`): levels.rs -> `impl LevelsFx`
  incl. tile lookups (Rule A). reviewer-m3 ACCEPT-WITH-CHANGES, applied.
- M4 `6b4f05b`: game.rs core, 16 fns -> `impl Game` (Rule B).
  reviewer-m4 ACCEPT.
- M5 `efdbf6b`: loader/codes/title/die/gameover/cheat -> `impl Game`
  (Rule B; `code_progress` stays a free leaf, Rule D). reviewer-m5
  ACCEPT.
- M6 `bdff85a`: `game_frame` -> `Game::frame` keeping today's signature;
  dispatch `run_*` stay free (Rule C). reviewer-m6 ACCEPT.
- M7 (this commit): docs only.

End state: `grep -rn "fn [a-z_0-9]*(game: &" src/` matches only
dispatch.rs's four `run_*`; every other former `fn f(game: &mut Game)`
is a method on `Game` or on its module's fx type.
