# PLAN: consolidate thread-local statics into owned per-module structs

> **COMPLETE** - history only, do not re-execute. The commit list is in the *Status* section at the bottom.

Task: remove the "one `thread_local!` static per field" pattern left over
from the C-global era. Today there are 30 mutable thread-local statics in
17 `thread_local!` blocks across 11 files (measured at `e1628d0`). End
state: one struct per module in a single module-local `RefCell` (Phase 1),
and the four cross-module scalars moved into `GAME_STATE` as atomics or a
mutex (Phase 2). Pure behavior-preserving refactor: all golden replays
byte-identical, never run `UPDATE_GOLDEN=1`. If any test fails at any
point, stop, revert that commit, and report. Do not push; one commit per
phase, imperative mood, no type prefix, <=50-char subject, 72-col body,
`Assisted-by: harness:model` trailers for the current session. Gates
after every commit: `cargo fmt --check`,
`cargo clippy --all-targets -- -D warnings`, `cargo test` (69 unit + 24
replay), `cargo build`. Spawn the `reviewer` subagent after each phase
(AGENTS.md independent-review rule) and apply only what its verdict
proves.

## Inventory (measured at e1628d0)

| module | statics (lines) | refs | files touched |
|---|---|---|---|
| game_main.rs | GAME_INPUT (147), VIDEO_FLASH (148), JOY_STATE (161), EVENT_PUMP (162), FRAMEBUFFER (163), REPLAY_HELD (166) | 17 / 11 / 7 / 4 / 5 / 3 | GAME_INPUT + VIDEO_FLASH are cross-module (5 files each) |
| audio.rs | AUDIO_PAN_X (260) | 13 | audio, die, game, miner, robots — cross-module |
| rng.rs | RNG (83) | 6 | rng, game_main, replay — cross-module |
| miner.rs | MINER_FRAME (99), MINER_SEQ_INDEX (100), MINER_TIMER (101), MINER_STORE (133) | 13 | miner only |
| title.rs | TEXT_JSW (27), TEXT_POS (29), TEXT_FRAME (30), COLOUR_CYCLE (31) | 23 | title only |
| gameover.rs | BOOT_TICKS (23), TEXT_GAME (24), TEXT_OVER (28) | 12 | gameover only |
| levels.rs | ACTIVE_LEVELS (4936), CONVEY_ROTATE (4937), LEVEL_TILE (4938) | 16 | levels only |
| rope.rs | ROPE (170), ROPE_ACTIVE (187) | 9 | rope only |
| robots.rs | ROBOT_THIS (1211) | 6 | robots only (rope.rs:169 is a comment) |
| loader.rs | LOADER_TICKS (10), LOADER_TEXT (12) | 7 | loader only |
| codes.rs | CODES_STATE (12) | 5 | codes only — already one struct, done |
| die.rs | DIE_LEVEL (16) | 5 | die only — singleton |
| game.rs | CLOCK_REDRAW (53) | 5 | game only — singleton |
| video.rs | TEXT_INK (79) | 5 | video only — singleton |
| dispatch.rs | DISPATCH (90) | 4 | dispatch only — already one Copy struct, the target pattern |

## Design

- **Phase 1 (per-module grouping).** Each multi-static module gets one
  struct in one `thread_local!` `RefCell` (or `Cell` where the struct is
  `Copy`): `MinerFx { frame, seq_index, timer, store }` in miner.rs,
  `TitleFx { text_jsw, text_pos, text_frame, colour_cycle }` in title.rs,
  `GameOverFx { boot_ticks, text_game, text_over }`, `LoaderFx {
  ticks, text }`, `LevelsFx { active, convey_rotate, tile }`, rope's
  `ROPE_ACTIVE: Cell<bool>` folds into `RopeState.active` (one `ROPE`
  RefCell), `ROBOT_THIS` wraps in a `RobotsState` struct. Call sites
  change from `MINER_FRAME.with(|c| c.get())` to
  `MINER_FX.with(|f| f.borrow().frame)` etc. Singletons (DIE_LEVEL,
  CLOCK_REDRAW, TEXT_INK, JOY_STATE) and the already-grouped CODES_STATE /
  DISPATCH stay as they are.
- **Phase 2 (cross-module scalars into GAME_STATE).** The four statics
  read from other modules become `GameState` fields, following the
  existing `mode: AtomicU8` + private-field + typed-accessor template
  (game.rs:238-242):
  - `VIDEO_FLASH: Cell<bool>` -> `flash: AtomicBool`; the toggle at
    game_main.rs:371 becomes `fetch_xor(flip, Relaxed)` (same semantics).
  - `GAME_INPUT: Cell<Key>` -> `input: AtomicU8` storing the `Key`
    discriminant; add `Key::to_u8`/`Key::from_u8` in common.rs (bare `as`
    is denied by the cast lints; discriminants are already pinned to C
    numbering, ENUMS-AS-INTEGERS phase 3a; `from_u8` gets an
    `unreachable!` arm like `GameMode::from_u8`). The set-per-input /
    clear-before-ticker ordering in `game_frame` (game_main.rs:357-372)
    is preserved exactly — atomics on the main thread change nothing.
  - `AUDIO_PAN_X: Cell<i32>` -> `audio_pan_x: AtomicI32`. Safe: the
    audio.rs:254 comment pins pan as main-thread-only (it is consumed at
    SFX start inside `audio_sfx`/`audio_willy_sfx` while holding the
    AUDIO_STATE lock, never per-sample on the callback thread), so the
    audio thread still never touches `GAME_STATE`.
  - `RNG: RefCell<GlibcRand>` -> `rng: Mutex<GlibcRand>`;
    `rng.rs`'s `srand`/`rand` lock it. Replay determinism unchanged (in
    replay everything is one thread, lockstep).
- **Considered and kept as TLS:** EVENT_PUMP / FRAMEBUFFER / REPLAY_HELD
  are SDL handles, the pixel buffer, and the replay script — I/O
  resources, not game state. DISPATCH is already the single-Copy-struct
  pattern. Module-local `*Fx` structs stay module-private: threading a
  context through `run_pending`/`run_responder`/`run_ticker`/
  `run_drawer` (dispatch.rs:124-184, called with no params from
  `game_frame`, game_main.rs:357) would be a much wider change for no
  behavior gain; a single central "Locals" god-object was rejected for
  the same reason — it would break module privacy and re-centralize what
  Phase 1 decentralizes.

## Phases

- P1a miner.rs -> `MinerFx` (4 statics -> 1 RefCell)
- P1b title.rs -> `TitleFx`
- P1c gameover.rs -> `GameOverFx`, loader.rs -> `LoaderFx`
- P1d levels.rs -> `LevelsFx` (audit nested borrows first, see Risks)
- P1e rope.rs (fold `active` into `RopeState`), robots.rs -> `RobotsState`
- P2a VIDEO_FLASH -> `GAME_STATE.flash: AtomicBool`
- P2b GAME_INPUT -> `GAME_STATE.input: AtomicU8` + Key u8 accessors
- P2c AUDIO_PAN_X -> `GAME_STATE.audio_pan_x: AtomicI32`
- P2d RNG -> `GAME_STATE.rng: Mutex<GlibcRand>`
- P3 docs: update the AGENTS.md architecture paragraph (it names
  GAME_INPUT/VIDEO_FLASH thread-locals) and mark this plan COMPLETE

## Risks

- **RefCell re-entrancy when merging.** Today separate statics can be
  borrowed independently across a nested call; after merging, a fn that
  holds `MINER_FX.borrow_mut()` and calls another fn that borrows
  `MINER_FX` panics at runtime. Audit each module for nested borrows
  before merging (levels.rs is the likeliest: `level_erase_item`,
  `level_get_tile_type`, `level_ticker` share LEVEL_TILE/ACTIVE_LEVELS).
  If a module needs two independent live borrows, keep that pair as
  separate cells and say so in the commit. The panic is loud and the
  goldens exercise nearly every path, so this cannot silently corrupt.
- **Miner lock rule (AGENTS.md).** The grouped `MinerFx` must stay
  module-local — never inside `GAME_STATE.miner` (non-reentrant Mutex,
  holding the guard across a re-lock self-deadlocks). `MINER_STORE` is a
  save/restore copy of `Miner`, not the live one; same rule.
- **Key u8 conversion** must go through explicit accessors (cast lints
  deny `as`); pin `to_u8`/`from_u8` with a unit test round-tripping every
  `Key` variant.
- **Pan invariant:** audio.rs:462 `expect("pan >= 0")` — AtomicI32
  preserves the values (robots.rs sets 256/0, miner/die set `miner.x`),
  no behavior change.

## Size

~15 files, ~180 call-site edits. P1 ~10 files, P2 ~6 files + common.rs +
game.rs, P3 docs. Each phase an independent commit with all gates green
and goldens byte-identical throughout.

## Status: COMPLETE

Nine commits, all gates green after each (`cargo fmt --check`,
`cargo clippy --all-targets -- -D warnings`, `cargo test` 69 unit + 24
replay, `cargo build`); goldens byte-identical throughout (never
`UPDATE_GOLDEN=1`):

- `de77f7a` P1a - miner.rs: MINER_FRAME/MINER_SEQ_INDEX/MINER_TIMER/
  MINER_STORE -> MinerFx in one RefCell
- `c6106c9` P1b - title.rs: TEXT_JSW/TEXT_POS/TEXT_FRAME/COLOUR_CYCLE
  -> TitleFx
- `8f6fe33` P1c - gameover.rs -> GameOverFx, loader.rs -> LoaderFx
- `5646063` P1d - levels.rs: ACTIVE_LEVELS/CONVEY_ROTATE/LEVEL_TILE ->
  LevelsFx (fields destructured out of the RefMut in level_init, since
  Deref hides field disjointness from the borrow checker)
- `a9201a4` P1e - rope.rs: ROPE_ACTIVE folded into RopeState.active;
  robots.rs: ROBOT_THIS -> RobotsState.this
- `befde1c` P2a - VIDEO_FLASH -> GAME_STATE.flash: AtomicBool
  (fetch_xor toggle in game_frame)
- `98bebb5` P2b - GAME_INPUT -> GAME_STATE private input: AtomicU8 with
  input()/set_input(); Key::to_u8/from_u8 + round-trip test
- `e429c64` P2c - AUDIO_PAN_X -> GAME_STATE.audio_pan_x: AtomicI32
- `ec443e1` P2d - RNG -> GAME_STATE.rng: Mutex<GlibcRand>
- this commit - P3 docs (AGENTS.md + this status block)
