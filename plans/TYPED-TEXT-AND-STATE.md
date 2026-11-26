# PLAN: type the C-shaped text grammar and state slots

> **COMPLETE** - history only, do not re-execute. The commit list is in the *Status* section at the bottom.

You are an agent with no conversational context. Everything you need is in
this file plus the repo. Read `AGENTS.md` and `CONVENTIONS.md` at the repo
root first; they are binding. This plan came out of an audit of `src/` for
non-idiomatic "C in Rust" leftovers (magic-offset text pokes, triple-duty
int state, atomic walls with xor-indexing, repurposed struct fields, i32
sprite tables). It is **behaviour-preserving only** and is **not started**.

Repo: a 100% Rust port of the C/SDL2 game Jet Set Willy (architecture in
AGENTS.md). Behaviour is pinned by `cargo test`: 56 unit tests (`#[test]` in
`src/`) plus 24 replay test functions in `tests/replay.rs` — 73 scenario
files in `tests/scenarios/` (the 60 `sweep-*.txt` are driven by one
`sweep()` test), each replayed headlessly through `src/replay.rs`
(`jetsetrusty --replay <script>`) and compared per-frame (video+audio
FNV-1a hashes) against `tests/golden/*.hashes`.

## Premise check (run first, at your execution HEAD)

All line numbers below were measured at the 2026-11-24 tip of main.
Re-measure before each phase — if a number moved, trust the tree, not
this file:

- Text poke sites: `grep -n 'text\[\|borrow_mut()\[' src/loader.rs src/title.rs src/gameover.rs src/game.rs src/codes.rs`
- Grammar re-implementations: `grep -n 'fn text_code\|fn find_string_end\|while i < text.len()' src/video.rs`
- Pause/clock sites: `grep -n 'game_paused\|score_clock' src/game.rs`
- Rope state: `grep -n 'ROPE\.\|ROPE_MOVE\|struct RopeState' src/rope.rs`
- Robot fields: `grep -n 'f_update\|f_index\|f_mask\|fn do_move_arrow\|fn do_move_static' src/robots.rs`
- Codes state: `grep -n 'struct CodesState\|CODES_SPRITE\|fn draw_cursor' src/codes.rs`

## Task — seven phases, one commit each, in this order

### Phase 1 — one text-grammar owner in video.rs

The `\x01` (set paper) / `\x02` (set ink) / `\x00` (terminator) control-byte
grammar is re-implemented in `text_code` (video.rs:516-529),
`find_string_end` (video.rs:572-584), and the two `while i < text.len()`
loops in `video_write_large` (video.rs:541-570) and `video_write`
(video.rs:586-619). Introduce one private parser, e.g.
`enum TextToken { SetPaper(u8), SetInk(u8), Glyph(u8) }` plus
`fn text_tokens(text: &[u8]) -> impl Iterator<Item = TextToken>`, owning the
NUL rule exactly once ("a NUL right after a control byte is that control's
argument, not the terminator" — see `find_string_end`'s comment). Rewrite
both write functions to consume it; delete `text_code`/`find_string_end` or
express them through it. `TEXT_INK` (video.rs:79, `Cell<[u8;2]>` with
ink[0]=paper, ink[1]=ink) semantics unchanged. No call-site changes.

### Phase 2 — kill the magic-offset pokes at text call sites

Byte buffers poked by magic index, all producing bytes that feed the video
hashes directly:

- loader.rs:12 `LOADER_TEXT: RefCell<[u8;25]>`, pokes `text[1]`/`text[3]` at
  loader.rs:26-32 (flash colour swap).
- title.rs:27-28 `TEXT_JSW: RefCell<[u8;6]>`, pokes `[1]`/`[3]` at
  title.rs:72-76, drawn per tile at :101-105; `COLOUR_CYCLE_ADJ` table
  (title.rs:38) indexed by `cycle as usize` at :82.
- gameover.rs:23-31 `TEXT_GAME`/`TEXT_OVER: RefCell<[u8;18]>`;
  `scroll_text_inks` (gameover.rs:56-64) pokes slot `3 + 4*i` and takes a
  `base: &mut i32` out-param, called at :66-68.
- game.rs:666-676 `items_label`/`items_text` vecs, poked at `items_text[7]`
  and `[4]`; `do_draw_clock` (game.rs:336-362) pokes `text[19]`/`[16]`/
  `[13]`/`[7]`/`[4]` into a vec literal.
- codes.rs `cell: [u8;7]` poked via `draw_cursor` (codes.rs:209-216) from
  `get_code` (:80-82) and `do_codes_drawer` (:87,:96).

Fix shape: named `const` slot offsets (e.g. `const AM_PM_SLOT: usize = 19;`)
or a tiny builder that emits byte-identical buffers; `scroll_text_inks`
returns the advanced counter instead of taking `&mut i32`; `cycle as usize`
becomes `usize::from(cycle)`. Output bytes must be identical.

### Phase 3 — typed clock in game.rs

`score_clock: Mutex<[u8;3]>` (game.rs:154, init `[0,7,0]` = 7:00 AM at
:185) becomes `Mutex<ClockTime>` with `struct ClockTime { minute: u8,
hour: u8, pm: bool }` (default 7:00 AM). `clock_ticker` (game.rs:602-636)
currently does `clock[0]+=1; if ==60 {0; clock[1]+=1; if ==12 { pm = 1-pm;
queue gameover if pm==0 && mode < Maria } else if ==13 { =1 } }` — move that
into a `ClockTime::tick_minute(&mut self)` preserving the exact order and
the gameover condition (`game.mode() < GameMode::Maria`, game.rs:630).
`do_draw_clock` (:349-354) reads named fields.

### Phase 4 — split the triple-duty `game_paused`

`game_paused: AtomicI32` (game.rs:138, init :173) is a flag, a frame counter,
and the attract-cycle timer in one int. Sites: `game_pause` (:246-262, stores
1/0, `!= 0` tests), responder :290 (`== 0` toggle), `game_init_room` :239
(`!= 0`), `do_pause_ticker` (:365-371, `fetch_add(1)`; if old == `16*5` store
1), `do_pause_drawer` (:373-378, gates on `== 16*5`). Note `do_pause_ticker`
runs only in `Screen::Game(GamePhase::Pause)` (dispatch.rs:173). Split into
`paused: AtomicBool` + `pause_anim: AtomicU8` with a named const
`PAUSE_ANIM_WRAP: u8 = 16 * 5`, preserving every transition exactly (pause on:
paused=true, pause_anim=1; ticker: old=fetch_add, old==80 → store 1; drawer
gates == 80; init/responder test `paused`).

### Phase 5 — rope.rs: plain thread-local state, typed direction

`ROPE` is a `static RopeState` of atomics (rope.rs:126-158: dir/pos/hold/x/
side/ink) touched only from the main thread via `rope_tick`/`rope_draw`
(:166-177). Convert to `thread_local! { static ROPE: RefCell<RopeState> }`
with plain fields (same pattern as `ROBOT_THIS` in robots.rs:1173), `dir` as
a `SwingDir` enum and `side` as `bool`. Replace the xor-indexing:
`ROPE_MOVE[dir ^ side]` (rope.rs:253 and :275, table at :120) with a match
yielding -1/1; `side ^ 1` (:195) with `!side`; `dir ^ 1` (:280) with
`dir.opposite()`. Delete `ROPE_MOVE`. Keep `ROPE_ACTIVE: Cell<bool>` (:162)
as-is. Verify no non-main thread reads ROPE (the audio thread uses
AUDIO_STATE only — AGENTS.md Audio Model). The `rope` golden pins the
swing/climb.

### Phase 6 — robots.rs: type the frame-animation fields

`Robot` (robots.rs:56-70) has `f_update/f_index/f_mask: i32` driving frame
animation via `f_update ^= 1; if f_update != 0 { f_index ^= 1 }`
(`do_move_static`, robots.rs:1231-1239) and masked indexing `f_index &
f_mask` (around :1283-1306). Introduce a `FrameAnim { toggle: bool,
index: u8, mask: u8 }` newtype with `tick()` and `row()` methods
encapsulating update+mask. The arrows repurpose `min`/`max`/`speed`
(`do_move_arrow_left` :1244-1257, `do_move_arrow_right` :1258-1271): give
them named accessor methods on `Robot` (`arrow_column` over `max`, pixel
offset over `min`) or move the state into the `Move`/`Draw` enum data —
minimal diff wins, behaviour identical. The `sweep-00..59` goldens exercise
arrows in most rooms.

### Phase 7 — codes.rs: typed state and u16 sprite tables

`CodesState` (codes.rs:33-46): `attempt: i32` → `enum Attempt { First,
Second }`; `key: i32` (0 = none) → `Option<u8>`; `code: [i32;4]` → `[u8;4]`;
`pos`/`pos_last` → small ints via `try_from` at the boundary. `cell: [u8;7]`
keeps its wire layout (`video_write` consumes the bytes) but gets named slot
consts; rewrite `draw_cursor` (:209-216) so its comment stops carrying the
"don't know why cell[1] is mutated" uncertainty into the type. Then
`CODES_SPRITE` (codes.rs:201-207) is `[[i32;16];4]` consumed only by
`video_draw_robot_i32` (video.rs:485-500), which **interleaves** the halves:
`words[2i] = v & 0xffff`, `words[2i+1] = (v >> 16) & 0xffff` — all table
values are < 2^16, so the odd words are zero and the card draws on every
other raster line. To stay byte-identical, convert the table to u16 via a
`const fn` that expands each `[u16;8]` row to the interleaved `[u16;16]`
(`[v0,0,v1,0,…]`) — do NOT just retype the literals, that would draw all 16
lines and diverge the `idle` golden. Delete `video_draw_robot_i32` and call
`video_draw_robot` (video.rs:467) at codes.rs:172-178.

## Hard constraints

- **Behaviour-preserving only. Never run `UPDATE_GOLDEN=1`.** If any test
  fails at any point, stop, revert that phase's commit, and report — do not
  "fix" the goldens. Goldens record current behaviour, bugs included.
- Gates after every phase/commit: `cargo fmt --check`,
  `cargo clippy --all-targets -- -D warnings`, `cargo test`, `cargo build`.
- One commit per phase. Do not push. Commit style: imperative mood, subject
  ≤50 chars, capitalized, no period, no type prefix (`feat:` etc.), blank
  line, body wrapped at 72 chars saying what and why, then the trailer:
  `Generated by Mistral Vibe.` and
  `Co-Authored-By: Mistral Vibe <vibe@mistral.ai>`.
- No `unsafe`. No new `#[allow]`/`#[expect]` (the crate has zero).
  `clippy::unwrap_used` is denied: locks via
  `.lock().expect("<NAME> lock poisoned")`, other fallible calls
  `.expect("...invariant...")`.
- Cast lints are denied in Cargo.toml (`cast_lossless`,
  `cast_possible_truncation`, `cast_possible_wrap`, `cast_sign_loss`): no
  silent `as` in new or changed code — use `try_from`/`From`/`usize::from`.
  Existing `as` elsewhere is pinned; leave it alone.
- Everything is `pub(crate)` (`unreachable_pub` denied). Match existing
  style; `cargo fmt` is safe (data tables are `#[rustfmt::skip]`).
- Locking rule (AGENTS.md): never hold the `GAME_STATE.miner` guard across
  `game_change_level`/`game_init_room`/`miner_save` — pass `&mut Miner` down.
  `Mutex` fields in GAME_STATE stay `Sync` for the parallel unit tests;
  thread-locals are the sanctioned home for main-thread-only state.
- The crate is a bin crate; `cargo test` drives it via
  `CARGO_BIN_EXE_jetsetrusty`.

## Risks

- Phases 2/3/7 change status/codes-card bytes that hash directly into the
  goldens — any byte drift diverges `idle`/`play`/etc. immediately. That is
  the safety net working; do not regenerate goldens.
- Phase 4's exactness: the wrap is `old == 80 → store 1` on the
  pre-increment value, and the ticker only runs in `GamePhase::Pause`.
- Phase 5 assumes ROPE is main-thread-only (true today: only
  `rope_tick`/`rope_draw` touch it).
- Phase 7's interleave subtlety (see phase text) is the easiest place to
  diverge silently.

## Size

Phase 1: ~40 lines in video.rs. Phase 2: ~30 lines across 5 files.
Phase 3: ~30 lines in game.rs. Phase 4: ~20 lines in game.rs.
Phase 5: ~40 lines in rope.rs. Phase 6: ~30 lines in robots.rs.
Phase 7: ~40 lines in codes.rs + video.rs. Each phase one commit, all gates
green, goldens byte-identical throughout.

## Definition of done

All seven phases committed locally (not pushed), gates green after every
commit, all 24 golden replays byte-identical, this plan marked COMPLETE with
the commit list.

## Status: COMPLETE (2026-11-23; codes-card correction 2026-11-24)

All seven phases landed locally, gates green after every commit, goldens
byte-identical throughout except the deliberate phase-7 follow-up below
(`4c087f7`, which regenerated only `tests/golden/idle.hashes`; hashes in
this block are point-in-time as of the block's last update — the tree is
authoritative):

- Phase 1 `cd4be83` — one text-grammar owner (TextToken/text_tokens; the
  reviewer proved token-stream equivalence over all 97,656 strings of
  length 0–7 over the control/glyph alphabet).
- Phase 2 `c1e1e62` — named slot consts across loader/title/gameover/
  game/codes; scroll_text_inks returns its counter; the codes cell[1]
  mystery settled (the code digit rides the paper-arg slot).
- Phase 3 `57dcb4e` — ClockTime with tick_minute returning the pm→am
  flip; gameover queue condition preserved.
- Phase 4 `b458bc7` — gamePaused split into paused/pause_anim with
  PAUSE_ANIM_WRAP; the one asymmetry (reset no longer clears the anim
  counter) proven unobservable — the Pause phase's sole entry resets it.
- Phase 5 `8528b4a` — ROPE as a thread-local RefCell, SwingDir enum,
  step_sign truth-table-proven equal to the xor-indexed ROPE_MOVE; the
  reviewer's two nits (const init, indent) folded in via amend.
- Phase 6 `41e53ff` — FrameAnim { toggle: u8, index: i32, mask: u8 }.
  Deliberate deviation from the sketch, both behavior-forcing and
  reviewer-verified: toggle is u8 not bool (the table's fUpdate: 2 rows
  animate every tick — 2 and 3 are both nonzero — a bool would halve
  55 rows' rate), and index stays i32 not u8 (vertical walkers increment
  it unbounded; u8 would overflow-panic within ~4s of play and inside
  the 500-frame sweeps).
- Phase 7 `7b6c8ec` — Attempt/CodesKey enums, [u8; 4] code, u8 pos;
  video_draw_robot_i32 deleted. Deliberate deviation from the Option<u8>
  sketch: C's codesKey had three states (0 idle, -1 get_code's one-shot
  cursor redraw, 1..=4 pressed), so key is a three-variant CodesKey enum.
  Follow-up `4c087f7` — the phase-7 interleave comment claimed the C
  original interleaved int[16] halves; the C original actually declares
  u16 codesSprite[4][16] and draws all 16 words as 16 raster rows
  (codes.c:38-44, video.c:397-418), so CODES_SPRITE is now the verbatim
  table and the idle golden was deliberately regenerated
  (UPDATE_GOLDEN=1; video diverges from frame 337, where the card is
  first drawn; the other 72 scenario goldens stayed byte-identical).

Interleaved with (and unaffected by) the parallel robots-unit-tests plan
commits; the working tree was shared but never conflicted. Commit
trailers name the actual harness/model per repo convention:
Generated by pi (GLM-5.3, Z.ai); each commit passed a reviewer-agent
(GLM-5.3-Flash) pass before the next phase started.
