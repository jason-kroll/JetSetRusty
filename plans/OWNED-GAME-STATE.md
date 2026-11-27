# PLAN: replace the GAME_STATE static with an owned `Game`

> **COMPLETE (Phases 1-8).** `GAME_STATE` was deleted in Phase 5, and Part 2 (Phases 7-8) folded every per-module thread-local and the video buffer into the owned `Game`. Commit list in *Status* at the bottom.

Task: replace `static GAME_STATE: LazyLock<GameState>` (game.rs:222), a
process-global of 17 atomics and 4 mutexes, with a plain
`struct Game` that `run()` and `replay::run()` own and pass down as
`&mut Game`. Part 1 (Phases 1-6) retires `GAME_STATE` completely.
Part 2 (Phases 7-8), required by TARGET-ARCHITECTURE.md principle 1,
folded in the per-module thread-locals and the video buffer (see
*Part 2*).

**Phase 1 stands alone, and there is a checkpoint after it.** Phase 1
needs no `Game` and is an improvement on its own terms. After it lands,
decide whether to continue with Phases 2-6 (see *Checkpoint after
Phase 1*). Don't treat Part 1 as a committed sequence.

Rules:

- **Pure behaviour-preserving refactor.** All golden replays stay
  byte-identical. Never run `UPDATE_GOLDEN=1`.
- **If any gate fails, revert that commit and report.** Don't debug
  forward; see *Gates*.
- One commit per sub-phase.
- Don't push.
- Commit messages follow AGENTS.md: imperative mood, ≤50-char subject,
  72-column body, and `Assisted-by:` trailers per its provenance rules.
- Spawn the `reviewer` subagent after each phase (AGENTS.md
  *Independent review*). Apply only what its verdict proves.

Line numbers below were measured at `195c4cc`. Re-grep before editing,
since earlier phases shift them.

---

## Why do this at all

Short version: this is a readability and honesty refactor. It turns
C-with-atomics into plain Rust. It does not fix a bug, and the code
does not *need* it. Whether that is worth roughly 100 signature changes
depends on what the project wants (see *Checkpoint after Phase 1*).

**Didn't we just build `GAME_STATE`?** Yes. It began on 2026-05-28
(`084cb84`) as a shadow of the C globals during the C/Rust coexistence
era. It became authoritative as those globals were dissolved, and
CONSOLIDATE-THREAD-LOCALS moved `flash`, `input`, `audio_pan_x` and
`rng` into it on 2026-11-24. Phase 1 below immediately dissolves two of
those moves (`input`, `audio_pan_x`). That work wasn't wasted:
consolidating everything into one struct is what made it visible that
those two were never state, and one struct is one thing to convert.
Phases 2-6 build on the consolidation; they don't reverse it.

**1. Readability: the synchronisation is noise.** Game logic pays for
the atomics and mutexes in every line:

- `game.lives.fetch_sub(1, Ordering::Relaxed)` instead of
  `game.lives -= 1`
- 57 `Ordering::` in game.rs alone
- about 15 `.lock().expect("GAME_STATE.miner lock poisoned")`

**2. The types claim sharing that doesn't happen.** `GameState` is
`Sync`: atomics plus `Mutex`es. But every reader and writer runs on the
main thread. The audio thread uses only `AUDIO_STATE` (see the
audio.rs:253-256 comment). AGENTS.md's *Locking rule* gives the one
reason for the synchronisation: `cargo test` runs unit tests on
parallel threads against the single static, so its fields must be
`Sync`.

**3. A small extra safety gain over the lock choreography.** The miner
mutex is non-reentrant, and re-locking it while a guard is held freezes
the game silently. ATOMIC-MIRRORS-AND-LOCK-CHOREOGRAPHY already made
the "one lock at the top of each pass" rule structural for the
existing call paths, so this is mostly solved. What remains is that
*new* code calling `GAME_STATE.miner.lock()` a second time still
compiles. With `&mut Game` there is no lock, and the same mistake
(holding `&mut game.miner` across a call that also needs `game`) is
compile error E0499. Real, but small.

**4. Data flow becomes visible.** A function that touches the world
says so in its signature. Phase 1 is an example of what that surfaces:
two current "state" fields turn out to be function arguments routed
through a global.

**5. Test isolation (minor, despite first appearances).** There is one
`GAME_STATE` per process, but very few tests touch it, and the
interactions that exist are harmless:

- game.rs:802 (`mode_accessors_round_trip_every_variant`) writes
  `mode`.
- game.rs:824 (`change_level_above_guard`) writes `level` and `miner`.
  On its successful transitions it reaches `game_init_room`, which
  sets `frame = true` (game.rs:299), runs `robots_init` (which reads
  `mode`, robots.rs:1388, so 802's writes are visible to it) and draws
  into the shared video buffer.
- dispatch.rs:250-256 clears `frame` so its drawer test early-returns,
  because "parallel test threads may also be drawing" into the video
  buffer. 824's `frame = true` can undo that.

Nothing asserts on any of these overlaps. The dispatch tests are
already isolated by the `DISPATCH` thread-local (dispatch.rs:204-205),
the golden replays are separate processes, and the one workaround
comment (dispatch.rs:250-256) is about `VIDEO_PIXEL`, which only
Phase 8 moves. So Part 1 alone buys little isolation. It does make the
remaining tests build their own world instead of sharing one.

**6. Multiple worlds become possible.** Examples: replaying every
scenario in one process, or running a world in lockstep with a future
hash-emitting build of `reference/c-original` for differential
testing. This plan doesn't aim for either, but it gets them for free.

**What it costs:**

- Roughly 100 functions gain a `game` parameter.
- Code that today can call `set_screen(..)` or read `GAME_STATE.level`
  from anywhere must have the context passed to it.
- Each Rust function drifts a little further in *shape* from its C
  counterpart, since C uses globals. Bodies keep their C-matching logic
  and C-citing comments, and the goldens guard parity.

**Performance is not a motivation.** `Relaxed` atomic loads and stores
on x86-64 compile to plain `mov`s, and an uncontended `Mutex` is a
couple of atomic ops. Expect no measurable change either way.

## Alternatives considered

- **Do only Phase 1.** Cheap, needs no `Game`, removes two fields that
  were never state plus their accessor and encoding code. This is the
  plan's first step either way, and stopping there is a legitimate
  outcome.
- **Make `GAME_STATE` a `thread_local!`.** Same fields, one commit, no
  signature changes, and every test thread gets its own world. Not
  chosen, because isolation is the weakest benefit (see above), and
  the readability benefit mostly doesn't arrive:
  - Atomics would become `Cell`s, so `.load(Ordering::Relaxed)` turns
    into `GAME_STATE.with(|g| g.level.get())`. That's different noise,
    not less.
  - `Mutex<Miner>` would become `RefCell<Miner>`, so a reentrancy
    mistake turns from a silent freeze into a runtime panic. That's
    better, but still not the compile error that `&mut Game` gives.
  - The types would still hide the data flow (benefit 4).
- **Serialise the two or three tests that touch `GAME_STATE`** behind a
  test-only `Mutex`. This is the minimal fix for the isolation point,
  but it does nothing for benefits 1-4, and the overlaps it would fix
  are harmless anyway.

## Answering the earlier rejection

CONSOLIDATE-THREAD-LOCALS.md (*Design*, "Considered and kept as TLS")
rejected two things:

- threading a context through `run_pending`/`run_responder`/
  `run_ticker`/`run_drawer` ("a much wider change for no behavior
  gain")
- a central "Locals" god-object ("would break module privacy and
  re-centralize what Phase 1 decentralizes")

Both objections were right for that plan's goal, which was grouping
statics. Here:

- **Threading the context is the deliverable.** It is what removes the
  synchronisation (and, as a side effect, the shared test world). Once
  it exists for Part 1,
  folding the thread-locals in (Part 2) is cheap, which reverses that
  plan's cost estimate.
- **`Game` centralises ownership, not access.** Each module keeps its
  state type with private fields. For example, `RobotsState`'s fields
  stay private to robots.rs, and `Game` just holds an instance. A
  module can still only touch another module's state through that
  module's `pub(crate)` fns, exactly as today. Ownership and lifetime
  are *already* centralised today, in process statics. They're just
  invisible.

---

## Inventory (measured at 195c4cc)

`GAME_STATE` references per file: game.rs 36, miner.rs 18, rope.rs 10,
replay.rs 10, title.rs 11, die.rs 9, game_main.rs 9, cheat.rs 8,
dispatch.rs 5, audio.rs 5, rng.rs 5, levels.rs 4, robots.rs 7, codes.rs
3, common.rs 3 (comments), loader.rs 2.

| field | type today | refs outside game.rs's own fns | notes |
|---|---|---|---|
| `miner` | `Mutex<Miner>` | 16 lock sites | Phase 5 |
| `miner_willy_rope` | `AtomicI32` | 12 (rope.rs, miner.rs) | Phase 4c; **not** into `Miner`, see Phase 5 |
| `level` | `AtomicI32` | 9 + game.rs | widest reach: levels, robots, rope, miner, cheat, title, replay |
| `input` | private `AtomicU8` + `input()`/`set_input()` | 14 | Phase 1a: dissolves into a parameter |
| `audio_pan_x` | `AtomicI32` | 8 | Phase 1b: dissolves into a parameter |
| `mode` | private `AtomicU8` + `mode()`/`set_mode()` | 11 | becomes a plain `GameMode` |
| `flash` | `AtomicBool` | 5 | toggled by `fetch_xor` in `game_frame` |
| `lives`, `item_count`, `cheat_enabled`, `paused`, `pause_anim`, `clock_ticks`, `inactivity_timer`, `frame`, `music`, `score_items`, `miner_attr_split` | atomics | few each | Phase 4 |
| `score_clock`, `timer` | `Mutex<_>` | game.rs only | Phase 4b |
| `rng` | `Mutex<GlibcRand>` | rng.rs's free `srand`/`rand` | Phase 2; sole consumer codes.rs:82 |

Read-modify-write sites (**the main correctness trap**, see Phase 4):
game.rs:449, 597, 627, 670, 676, 696; die.rs:59; rope.rs:264;
game_main.rs:369.

Other mutable world state (Part 2):

- thread-locals: `MINER_FX` (miner.rs:108), `TITLE_FX` (title.rs:34),
  `GAMEOVER_FX` (gameover.rs:28), `LOADER_FX` (loader.rs:18),
  `LEVELS_FX` (levels.rs:4942), `ROBOTS` (robots.rs:1214), `ROPE`
  (rope.rs:170), `CODES_STATE` (codes.rs:13), `DIE_LEVEL` (die.rs:15),
  `CLOCK_REDRAW` (game.rs:51), `DISPATCH` (dispatch.rs:89; moved early,
  in Phase 3), `TEXT_INK` (video.rs:78)
- the fn-local `static CHEAT_POS: AtomicUsize` (cheat.rs:111)
- `VIDEO_PIXEL` (video.rs:68)
- `FRAMEBUFFER` / `BORDER_INDEX` (game_main.rs:159, 170)

Out of scope entirely: audio and platform statics (see the end).

---

## Design

### The type

```rust
// game.rs: replaces GameState and the GAME_STATE static
pub(crate) struct Game {
    pub(crate) miner: Miner,
    pub(crate) level: i32,
    pub(crate) lives: i32,
    pub(crate) mode: GameMode,
    pub(crate) item_count: i32,
    // ...one plain field per remaining GameState field...
    pub(crate) timer: Timer,
    pub(crate) score_clock: ClockTime,
    pub(crate) rng: GlibcRand,
    pub(crate) dispatch: Dispatch,
}
```

- **Plain types, same widths.** Convert `AtomicI32` to `i32`, `AtomicU8`
  to `u8`, `AtomicBool` to `bool`, and `Mutex<T>` to `T`. Do not narrow
  or retype in this plan. That's the NARROW-TYPES plans' business, and
  keeping widths means every arithmetic expression keeps its exact
  semantics. One commit, one kind of change.
- **`mode` becomes a plain `pub(crate) mode: GameMode`.** The
  private-field-plus-accessor pair (game.rs:250-266) existed only to
  guard the `u8` encoding inside the atomic. Without the atomic there's
  nothing to guard. `GameMode::from_u8` and `Key::to_u8`/`from_u8`
  (common.rs:68-126) die once their last user is gone. rustc's
  `dead_code` under `-D warnings` will tell you when. Delete their
  round-trip and should_panic tests with them, and note the
  test-count drop in the commit.
- **`Game::new(seed: u32)` reproduces game.rs:222-248 field for field.**
  Do **not** `#[derive(Default)]`. `lives: 7`, `miner_attr_split: 6` and
  `music: true` are non-zero and observable before the first
  `game_game_reset` (for example, the title screen starts music because
  `music` is true). Part 2 is the same: each folded thread-local's
  initializer must be copied exactly. `Dispatch`'s initial value queues
  `Pending::Enter(Screen::Loader(LoaderPhase::Enter))` (dispatch.rs:90),
  and that is how the game boots.
- **Construction.**
  - `run()` builds one after SDL init, seeded from the wall clock
    exactly as today (game_main.rs:687-694).
  - `replay::run()` builds one with `script.seed` (replay.rs:212).
  - `game_frame(game: &mut Game, timer_flash, next_input)` takes it
    first.
- **Name the parameter `game`.** About 15 game.rs functions already
  start with `let game = &*GAME_STATE;`. Their bodies then change only
  by dropping `.load(Ordering::Relaxed)` / `.store(..)` noise, which
  keeps the diffs easy to review.

### Signature rule: orchestrators take `&mut Game`, leaves stay narrow

- **Orchestrators take `game: &mut Game`.** These are the handlers
  reached from dispatch: `do_*_ticker/drawer/responder`,
  `game_init_room`, `game_change_level`, `game_pause`, `miner_ticker`,
  `die_init`, etc. They're C-style "touch whatever" functions, and
  pretending otherwise would mean ten-parameter signatures.
- **Already-parameterised helpers stay exactly as they are.** That
  covers the pure physics in miner.rs (`solid_check`, `jump_step`,
  `ground_check`, `fall_step`, `decide_movement`), robots' `do_move_*`
  and levels' `tile_type_for`. They don't touch the world, and their
  unit tests don't change. This is the payoff of the earlier
  PHYSICS-UNIT-TESTS work: those functions are already free of global
  state.
- **For simultaneous borrows, destructure.** When a body needs one
  field mutably and another immutably at the same time, use
  `let Game { miner, rope, .. } = game;`. A typical case is miner
  physics probing tiles: `&mut miner` plus the levels lookup closure.
  Disjoint field borrows are legal on a plain struct. They are *not*
  legal through a `RefMut`, which is exactly why CONSOLIDATE P1d had to
  destructure `LevelsFx`.
- **Prefer `&Game` only when it falls out naturally.** A drawer that
  only reads can take `&Game`, but don't fight for it. In Part 2
  drawers write the video buffer anyway.

### What the borrow checker catches now

This is the direct analogue of the old self-deadlock:

```rust
let miner = &mut game.miner;
// ...
game_change_level(game, dir);   // E0499: `*game` already borrowed mutably
miner.x += 1;                   // ...because `miner` is used after the call
```

Fix it by ending the borrow before the call and re-taking it after
(`let miner = &mut game.miner;` again), or by writing `game.miner.x`
directly.

**Never "fix" it by copying.** `Miner` is `Copy`, so
`let mut miner = game.miner;` (no `&mut`) compiles happily and silently
forks the source of truth: writes to the copy are lost. Treat any new
by-value read of `game.miner` as a bug. The *existing* copies in
`miner_save`/`miner_restore` (miner.rs:149-160, the respawn snapshot)
are deliberate and correct. This is the single most important thing to
watch in Phase 5, and the reviewer should be told to grep for it.

### Dispatch reads

Today `run_ticker` etc. do `match dispatch().screen`, which reads a
`Copy` value. Keep that shape:

```rust
let screen = game.dispatch.screen;
match screen { /* ... */ => crate::game::do_game_ticker(game) }
```

This way no borrow of `game.dispatch` is alive while the handler runs.
The same-frame visibility rule (dispatch.rs:116-121: a `set_screen` in
the responder is seen by that frame's ticker) is unchanged, because
each `run_*` re-reads at entry.

---

## Part 1 — retire GAME_STATE

### Phase 1 — dissolve the two parameters in disguise

**Why first:** this is the smallest possible change and needs no
`Game` and no plumbing. It shrinks the struct before we start moving
it, and it's a cheap test of the "is this state or an argument?"
question. Both fields are written immediately before their only reads.

**P1a — `input` becomes a responder parameter.**

- Writers:
  - game_main.rs:277 (`apply_joy_event`)
  - :356 and :362 (`game_frame`)
  - :410 and :434 (`system_get_event`)
- It's read back at :357 (`game_frame`) and :741 (the live `next_input`
  closure in `run()`).
- Every game-logic reader is on the responder path:
  - title.rs:151/153 (`do_title_responder`)
  - codes.rs:139 (`CodesState::do_codes_responder`)
  - game.rs `do_game_responder` (`match game.input()`)
  - cheat.rs:122 (`cheat_code_entry`, called from `do_game_responder`)
- No ticker or drawer reads it. So the "reset to `Key::None` before the
  ticker" (game_main.rs:361-362) is unobservable and goes away.

Change:

- `run_responder(key: Key)`. Each responder takes `key: Key`, and so
  does `cheat_code_entry(key)`.
- `system_get_event` returns `Option<Key>` instead of writing state:
  `Some(Key::None)` for non-input events, `None` when the queue is
  empty.
- `apply_joy_event` returns its `Key`.
- The live closure at game_main.rs:739-745 becomes just
  `system_get_event`.
- Delete the field, its accessors, and (probably) `Key::to_u8`/
  `from_u8` with their test.

Watch:

- Re-grep for `.input()` before deleting. The list above was complete
  at 195c4cc.
- A joystick button produces a one-shot `Key::Else` (AGENTS.md *SDL3
  port notes*). Make sure it still reaches the responder through the
  same path and in the same order as a keyboard key.

**P1b — `audio_pan_x` becomes an SFX parameter.** All six stores are
immediately followed by the call that consumes the value:

| store | consuming call |
|---|---|
| die.rs:67 | die.rs:69 |
| robots.rs:1308 | robots.rs:1309 |
| robots.rs:1315 | robots.rs:1316 |
| miner.rs:486 | miner.rs:487 |
| miner.rs:545 | miner.rs:546 |
| game.rs:681 | game.rs:683 |

The only other SFX call, gameover.rs:108 (`Sfx::Gameover`), ignores pan
because it uses hard stereo (audio.rs:507-508).

The value is "consumed" in the sense that it's read once at SFX start,
under the `AUDIO_STATE` lock (audio.rs:459, 484), and never per-sample
in `audio_output`. That is what makes the change safe. Confirm it again
before editing.

Change:

- `audio_sfx(sfx, pan: i32)` and `audio_willy_sfx(note, length,
  pan: i32)`.
- gameover passes `0`, with a comment that `Gameover` ignores it.
- Delete the field and the audio.rs:253-256 comment.
- `game_got_item(pan_x)` already takes pan as a parameter, so it now
  just forwards it.

**Done when:**

- `grep -n 'audio_pan_x\|set_input\|\.input()' src/` finds nothing.
- Goldens are byte-identical. Audio is in the goldens (lockstep), so a
  wrong pan shows up as an *audio-only* divergence at the first SFX
  frame.

### Checkpoint after Phase 1

Stop here and decide before starting Phase 2. Phase 1 is complete and
valuable on its own; nothing after it is required. Questions to settle:

- Is the readability gain (benefits 1-4 in *Why*) worth roughly 100
  signature changes and a wide diff, given that this project is also a
  learning exercise and an agent-comparison testbed? (That cuts both
  ways: a multi-phase, golden-gated refactor is a good test of an
  agent, and also a lot of churn.)
- If yes, Part 1 (Phases 2-6) in order. On its own merits Part 2 is
  low value (the reviewer found little beyond Phase 8's removal of one
  test workaround), but TARGET-ARCHITECTURE.md requires it (see
  *Part 2*).
- If no, record the decision in *Status* and stop. `GAME_STATE` minus
  two fields is a fine resting place.

**Decision (2026-11-26): yes, continue.** TARGET-ARCHITECTURE.md's
roadmap makes Part 1 step 1. Part 1 is now fully delivered (Phases 1-6,
see *Status*); Part 2 remains.

### Phase 2 — introduce `Game`, move `rng`

**Why `rng` first:** it has one consumer (`system_rnd`,
game_main.rs:186, used at codes.rs:82) and exactly two seeding sites.
So this commit sets up the scaffolding with almost no plumbing:

- the struct and `Game::new(seed)`
- the two construction sites
- the `game_frame(game, ..)` signature

It also shows the payoff immediately: the seeded generator belongs to
a world instead of to the process.

Change:

- `Game { rng: GlibcRand }`. Make `GlibcRand::srand`/`rand`
  `pub(crate)` (rng.rs:31 is currently private `fn srand`). Delete the
  free `srand()`/`rand()` (rng.rs:83-99) and `system_rnd`/`seed_rng`
  (game_main.rs:186, 400).
- `CodesState`'s code roll (`get_code`, codes.rs:79) takes
  `rng: &mut GlibcRand`.
- Plumb `game` through `game_frame`, then `run_pending`
  (`Pending::Enter(Codes)` calls `codes_enter`) and `run_responder`
  (the codes responder can re-roll).
- The rng.rs unit test pins the generator; the vectors stay as is,
  only the harness calls moved off the free fns onto a local
  `GlibcRand` (done in `31c7977`).

Watch:

- `unused_variables` fires on any fn that receives `game` without using
  or forwarding it. **That's the stop signal:** plumb only as far as a
  moved field is needed. Don't silence the lint with `_game`. The
  plumbing grows phase by phase, and the lint keeps it honest. Note
  that it only fires at the *leaf*: a fn that merely forwards `game`
  counts as using it. So if you over-plumb, the warning appears at the
  end of the chain, not where you went wrong. Walk back from it.
- **Seeding.** `GlibcRand::new()` seeds itself to 1 (glibc's
  rand-before-srand rule, rng.rs:20-29), and today `seed_rng` reseeds
  it at startup. `Game::new(seed)` must end up in the same generator
  state: `new()` then `srand(seed)`, with `run()` and `replay::run()`
  passing the same seeds they pass today.
- **Two worlds in between.** From here until Phase 6, some state lives
  in `Game` and the rest still in `GAME_STATE`. That's expected, and
  each phase is still a correct program. Tests that touch both (notably
  game.rs:824 during Phases 4-5, which needs `level` from `Game` and
  `miner` from `GAME_STATE`) must set up both.

### Phase 3 — fold `Dispatch` into `Game` (the plumbing commit)

**Why now, and why separately:** `set_screen`/`queue_pending` are
called from deep inside the handler tree. There are 29 call sites
outside dispatch.rs, including `game_init_room`, `game_pause`,
`clock_ticker`, title, die, gameover, loader, codes, cheat and replay.
Moving the dispatch state forces `game` into nearly every handler, so
after this commit the remaining field moves in Phases 4-5 are local
edits.

Doing it as its own commit, with no semantic change, keeps the diff
reviewable. It should contain only:

- "add `game` param"
- "forward `game`"
- `set_screen(x)` → `game.dispatch.set_screen(x)`

`DISPATCH` is a thread-local, not a `GAME_STATE` field. It moves in
Part 1 because it's the vehicle that carries the context everywhere.

Change:

- The thread-local (dispatch.rs:89-93) becomes `game.dispatch:
  Dispatch`.
- `set_screen`/`queue_pending` become methods on `Dispatch`, keeping
  the names so the semantics and docs carry over.
- `dispatch()`/`with_dispatch` go.
- `run_*` take `game`.
- The four dispatch.rs tests build `let mut game = Game::new(0);`. Keep
  their assertions verbatim, since they pin queue-vs-set timing.
- The dispatch.rs:250-256 `frame` workaround stays for now. The video
  buffer is still shared until Phase 8.

### Phase 4 — move the scalar fields

Split into three commits so each is reviewable on its own:

- **4a, game flow:** `level`, `mode`, `lives`, `item_count`,
  `cheat_enabled`, `music`, `paused`, `pause_anim`,
  `inactivity_timer`, `frame`, `flash`, `score_items`
- **4b, clocks:** `clock_ticks`, plus `score_clock` and `timer`
  (`Mutex` to plain)
- **4c, Willy-adjacent:** `miner_willy_rope`, `miner_attr_split`

`level` has the widest reach (levels.rs:4984, robots.rs:1387,
rope.rs:316, miner.rs:159, cheat.rs, title.rs, replay.rs). Expect 4a
to touch the most files. The replay `set` directives (replay.rs:231-260)
become direct field writes on replay's own `Game`, which is nicer than
poking a global.

**Leaves in levels.rs.** The signature rule (orchestrators take
`game`, leaves stay narrow) has to be applied deliberately here, or
`game` spreads into every tile lookup:

- `game_level()` (levels.rs:4983) reads `level` for the tile and room
  lookups, and `do_flash` (levels.rs:5026-5028) reads `flash`.
- Prefer passing `level: i32` / `flash: bool` into those leaves from
  their orchestrator (`level_init`, `level_ticker`, `level_drawer`),
  and delete `game_level()`, rather than handing them `&Game`.
- The same applies to loader.rs:39 (`flash`).

**The trap: read-modify-write.** `fetch_add`/`fetch_sub` return the
**old** value. Every comparison on the result is a comparison against
the pre-increment value. Translate each site literally:

| site | today | plain equivalent |
|---|---|---|
| game.rs:449 `pause_anim` | `let old = fetch_add(1); if old == WRAP` | `let old = game.pause_anim; game.pause_anim += 1; if old == WRAP` |
| game.rs:597 `inactivity_timer` | `old == 256 * 5` | same pattern |
| game.rs:627 `clock_ticks` (toilet) | `old_ticks == 256` | same pattern |
| game.rs:696 `clock_ticker` | `fetch_add(1) < 256` | `let old = ..; .. += 1; if old < 256 { return; }`. Keep the comment at game.rs:694. The fire-on-257th-call off-by-one is **intentional** C parity (`gameClockTicks++ < 256`), so don't "fix" it. |
| game.rs:676 `item_count` | `fetch_sub(1) == 1` | `game.item_count -= 1; if game.item_count == 0`. This matches the C comment at :675, `--itemCount == 0`, literally. |
| game.rs:670 `score_items` | result unused | `+= 1` |
| die.rs:59 `lives` | result unused | `-= 1`. Lives legitimately reach -1, and die.rs:36 tests `< 0`. |
| rope.rs:264 `miner_willy_rope` | result unused | `+= 1` |
| game_main.rs:369 `flash` | `fetch_xor(b)` | `game.flash ^= b` |

**Overflow semantics change.** Atomic RMW wraps silently, while plain
`+=` panics on overflow in debug builds, and tests run debug. I checked
every site:

Note the types: `pause_anim` and `score_items` are **`u8`**
(game.rs:143, :162), so plain `+=` panics at 255, not at i32 range.

- `score_items` is bounded by the item count (< 255) and reset per game
  (game.rs:468).
- `pause_anim` wraps at 80 (`PAUSE_ANIM_WRAP`, game.rs:314).
- `inactivity_timer` keeps counting while music is off in Running mode,
  but i32 overflow is a year of continuous play at 60 Hz.
- the rest are reset per room or game.

None can overflow in reachable play, and if one did, it would be a
loud panic in a golden run, not a silent divergence. Don't reach for
`wrapping_add`, since that would hide exactly that.

### Phase 5 — move the miner (retire the locking rule)

**Why last among the GAME_STATE fields:** it's the one with real
borrow interactions. `do_game_ticker` holds the miner across
`robots_ticker`, `miner_ticker` and `rope_tick` (game.rs:621-660), and
`miner_ticker` reaches `game_change_level` and then `game_init_room`.
With everything else already plain, every error you see in this commit
is about the miner, and nothing else.

Change:

- `miner: Mutex<Miner>` becomes `miner: Miner`. The ~15 lock sites go
  away:
  - dispatch.rs:136, 166
  - game.rs:397, 622
  - die.rs:49, 63
  - cheat.rs:113
  - miner.rs:612
  - replay.rs:239, 254
  - the game.rs tests
- Boundary fns that take `miner: &mut Miner` from "the pass lock"
  (`game_init_room`, `game_change_level`, `miner_save`/`miner_restore`,
  `miner_ticker`/`miner_drawer`, `robots_ticker`, `rope_draw`):
  - If they also need `game`, they collapse to just `game`. You can't
    pass `&mut game.miner` and `game` together.
  - If they only need Willy, they keep `&Miner`/`&mut Miner`. Let the
    compiler errors guide which is which.
- The game.rs:824 test becomes `let mut game = Game::new(0);` with
  direct field setup. That removes its five lock-and-expect blocks, and
  it no longer shares `mode` with game.rs:802 (read via `robots_init`).

Watch:

- The `Copy` trap (see *Design*).
- **Don't fold `miner_willy_rope`/`miner_attr_split` into `Miner`**,
  tempting as it is. That's a data-model change, not an ownership
  move, so it doesn't belong in this plan. It would probably be
  unobservable:
  - `miner_restore` (`*miner = fx.store`, miner.rs:149-153) has one
    caller, the respawn path (die.rs:48).
  - Respawn then queues `Game(Init)` (die.rs:55), and `game_init_room`
    resets `miner_attr_split` (game.rs:288-291) and `miner_willy_rope`
    (game.rs:301) before anything reads them.

  One subtlety if someone does it later: `game_init_room` calls
  `miner_save` (game.rs:285) *before* those resets, so the snapshot
  would hold the previous room's values. That's harmless today only
  because the resets always follow a restore. (An earlier draft of
  this plan claimed folding would change respawn behaviour; review
  showed that was wrong.)

### Phase 6 — delete GAME_STATE, update docs

- Delete `GameState`, `GAME_STATE`, and the now-dead `LazyLock`/atomic/
  `Mutex` imports in game.rs.
- Reword comments that still say `GAME_STATE` (common.rs:68-126,
  miner.rs:5-7, robots.rs:7, audio.rs) to say `Game`.
- Update AGENTS.md:
  - Rewrite "GAME_STATE — the single source of truth" as
    "`Game` — the world".
  - Replace the *Locking rule* paragraph with the borrow-checker note
    and the `Copy` trap from *Design*.
  - Fix the module-table rows that mention `GAME_STATE` (game.rs,
    miner.rs, robots.rs, rng.rs, cheat.rs, dispatch.rs, audio.rs).
  - Update the Architecture intro paragraph.
- Mark Part 1 complete below, with the commit list.

**Stop point A.** The static is gone. Part 2 (Phases 7-8) is required
under TARGET-ARCHITECTURE.md principle 1, not optional (see *Part 2*);
each phase after this is still independently valuable.

---

## Part 2 — finish the job

Judged on this plan's own terms, Part 2 is lower value than Part 1:
the plan review found little to justify it beyond Phase 8 deleting one
test workaround. **TARGET-ARCHITECTURE.md changes that.** Its
principle 1 (one owner per piece of mutable state, no mutable statics
or `thread_local!`s for game state) makes Part 2 a *required* step
toward the target, not an optional extra.

### Phase 7 — fold the module thread-locals into `Game`

**Why:** with `game` threaded everywhere, the cost argument from
CONSOLIDATE-THREAD-LOCALS no longer holds, and these are the same kind
of thing: per-world state hidden in process statics. Folding them in
also:

- turns `RefCell` borrow panics (the P1d nested-borrow hazard) into
  compile errors
- gives these modules per-world test isolation, instead of relying on
  "each test runs on its own thread" (the dispatch.rs:204-205 comment)

Change, one commit per module or per small group:

- `MinerFx`, `TitleFx`, `GameOverFx`, `LoaderFx`, `LevelsFx`,
  `RobotsState`, `RopeState`, `CodesState`, `DIE_LEVEL`,
  `CLOCK_REDRAW`, `TEXT_INK` (or leave that one for Phase 8), and the
  fn-local `CHEAT_POS` (cheat.rs:111).
- `CHEAT_POS` is easy to miss: it's world state hiding inside a
  function body. It must live in `Game`, not be reset per game (C's
  cheatPos is process-lifetime). Note the `cheat` golden pins
  cheat_enabled's cross-game persistence, not cheat_pos's: it never
  re-reads cheat_pos once the code word completes.
- Each type stays in its module with private fields. `Game` gets
  `pub(crate) robots: RobotsState`, etc.

Watch:

- **Initial values.** `Game::new` must reproduce every initializer.
  `LEVELS_FX` (levels.rs:4943) is not `const`: it copies all of
  `LEVEL_DATA`.
- **Stack size.** `LevelsFx` holds a full copy of all 60 rooms
  (`active: [LevelData; 60]`) and is likely the largest member. `Box`
  it in `Game::new` unconditionally rather than measuring first.
  libtest threads default to a 2 MiB stack, and a large by-value
  `Game` on the stack in every test is a needless risk.
- **Multi-field sites.** Three bodies touch two modules' state at once:
  `robots_ticker` (robots.rs:1350) steps each robot with
  `&game.miner` while iterating the robots array; `do_rope_drawer`
  (rope.rs:206) holds the rope state while writing `game.miner` /
  `game.miner_willy_rope` and locking `VIDEO_PIXEL` (rope.rs:221);
  `Robot::draw` (Phase 8) iterates the robots while drawing into
  `game.video`. Once the thread-locals are plain fields these stay
  legal as disjoint field borrows; reach for
  `let Game { a, b, .. } = game;` only if a whole-`game` call is
  added inside (see *Design*).
- **dispatch.rs is not settled after Phase 3.** The game-less
  tickers/drawers (`do_title_drawer`, `do_codes_drawer`,
  `robots_drawer`, `rope_tick`, `die_drawer`, `gameover_drawer`, ...)
  gain `&mut Game`, so the `run_ticker`/`run_drawer` arms change in
  every Phase 7 commit.

### Phase 8 — move video into `Game`

Move `VIDEO_PIXEL` (video.rs:68, `LazyLock<Mutex<Vec<Pixel>>>`),
`TEXT_INK` (video.rs:78), `FRAMEBUFFER` (game_main.rs:159) and
`BORDER_INDEX` (game_main.rs:170) into `game.video: Video`.
`do_rope_drawer` (rope.rs:206) is the one caller outside video.rs
that locks `VIDEO_PIXEL` directly (rope.rs:221, alongside
`video_pixel_has_willy`); its body touches `rope`, `miner`,
`miner_willy_rope` and the video buffer at once, so watch the field
borrows there (disjoint fields are fine; see Phase 7).

Change:

- The `video_*` free fns become `Video` methods
  (`game.video.write_large(..)`).
- `system_set_pixel`/`system_border` become `Video` internals.
- `present_frame`, `with_framebuffer` and `border_index` take `&Video`.
- There are 83 call sites outside video.rs. This is the biggest
  mechanical phase, but each edit is just `video_x(args)` →
  `game.video.x(args)`.

**Why:** it's the last shared mutable state the game logic writes, and
it's the one the tests actually tiptoe around. It also draws a clean
boundary: game logic produces a framebuffer, and platform code
presents it.

**Done when:** the dispatch.rs:250-256 workaround is deleted. That test
now draws into its own world.

Watch:

- `Robot::draw` iterates `game.robots` while drawing into
  `game.video`. Those are disjoint fields, so plain
  `game.robots`/`game.video` borrows compile; destructure
  (`let Game { robots, video, .. } = game;`) only if a whole-`game`
  call is added inside (see Phase 7's rule).

---

## Out of scope, and why

- **Audio** (`AUDIO_STATE`, `AUDIO_MUSIC_PLAYING`, audio.rs:258/292).
  This really is shared with SDL's audio thread, so a `Mutex`/atomic is
  the right type. A follow-up could make it an `Arc` owned by `Game`,
  with a clone handed to the callback, which would give per-world audio
  in tests. That deserves its own plan.
- **Platform input** (`EVENT_PUMP`, `REPLAY_HELD`, `JOY_*`,
  game_main.rs:158-167). `system_is_key` is polled mid-frame from both
  the responder path (cheat.rs:68-83) and the ticker
  (miner.rs:426-437). Turning that into data needs an input-snapshot
  design whose timing matches SDL's keyboard state in live play. That
  is a separate plan, and it's the natural next one after this.
- **Process flags** `GAME_RUNNING`, `REPLAY_MODE`, `DEBUG_ITEM_COUNT`
  (game_main.rs:171-176). These are trivially movable (a quit flag and
  config fields), so they're a fine tail commit after Phase 8, but not
  needed for the goal.
- **Type narrowing, renames, and C-shape changes.** Every commit's diff
  should be about ownership only.

## Gates and verification (every commit)

- `cargo fmt --check`
- `cargo clippy --all-targets -- -D warnings`
- `cargo test`: 69 unit + 24 replay at 195c4cc. The unit count drops
  only where a phase deletes accessor tests, and the commit should say
  which ones.
- `cargo build`
- **Goldens byte-identical.** A divergence means a semantic change
  slipped into what should be a pure ownership move. Revert and redo
  the commit smaller rather than debugging forward. The replay test
  names the first divergent frame and whether video, audio or both
  changed. That usually points straight at the culprit: audio-only
  points at pan (P1b), and a frame-257 clock difference points at an
  RMW translation (Phase 4).
- **Grep end states:**
  - after P1: `grep -n 'audio_pan_x\|set_input\|\.input()' src/`
    finds nothing
  - after P6: `grep -n 'GAME_STATE' src/` finds nothing, comments
    included; `grep -c 'Ordering::' src/game.rs` is 0; `grep -n
    'Mutex' src/` matches only audio.rs and video.rs
  - after P5 and later: `grep -nE 'let (mut )?[a-z_]+ = game\.miner;'
    src/` finds nothing (the `Copy` trap). This grep only catches the
    simplest form. By-value passing (`f(game.miner)` into a `Miner`
    parameter) and `*miner_ref` copies also compile silently, so the
    reviewer should read every new `Miner`-typed binding and parameter
    in the Phase 5 diff, not just run the grep.
  - after P8: `grep -n 'thread_local!' src/` matches only game_main.rs
    platform state
- **Reviewer subagent** after each phase. Pass it the phase diff, the
  phase's "Done when"/"Watch" claims, and the `Copy`-trap grep.
- **Optional extra:** a `cargo mutants` run on game.rs before Phase 4
  and after Phase 6, with results in the gitignored `.cache/`. The
  catch rate should not drop. A drop means some test lost its grip
  during conversion, for example a test that now builds its own `Game`
  but no longer reaches the state it used to exercise.

## Size estimate

| phase | files | sites (approx.) | risk |
|---|---|---|---|
| P1a input | 6 | 15 | low; ordering of joystick one-shots |
| P1b pan | 6 | 14 | low; audio-only divergence if wrong |
| P2 Game + rng | 5 | 10 | low |
| P3 dispatch | ~13 | 29 calls + ~40 signatures | low semantically, wide |
| P4a-c scalars | ~12 | ~80 | **medium: RMW translations** |
| P5 miner | ~9 | ~40 | **medium: borrow restructuring, Copy trap** |
| P6 docs | 2 | — | — |
| P7 thread-locals | ~11 | ~120 | low-medium; initializers, Game size |
| P8 video | ~14 | ~100 | low semantically, wide |

## Review log

**Plan review at `6986d80`** (fresh Claude subagent on Sonnet, given
`~/.pi/agent/agents/reviewer.md`'s prompt, since the pi/Vibe
`reviewer` can't be launched from Claude Code). Verdict: do Phase 1,
then reassess; Phases 2-6 defensible but optional; little to justify
Part 2. It confirmed the code-level claims (Phase 1a readers, Phase 1b
store/consume pairs, the complete RMW table and its translations, the
`Game::new` initializers, the `Copy` trap). Applied:

- *Why* rewritten: the test-isolation argument was overstated (802
  writes only `mode`; the real overlaps are harmless and unasserted),
  so it's demoted, and readability leads.
- Phase 5: the claim that folding rope state into `Miner` would change
  respawn behaviour was wrong; corrected with the reset ordering.
- Added *Alternatives considered* (`thread_local!`, test
  serialisation, Phase-1-only), the *Checkpoint after Phase 1*, the
  two-worlds note, the levels.rs leaf rule, the u8 overflow note, the
  forwarding caveat on the lint, the seeding note, the `Copy`-grep
  limitation, and unconditional boxing of `LevelsFx`.

Not applied: the reviewer counted 38 `set_screen`/`queue_pending`
sites against the plan's 29. Its count included `use` lines;
excluding `use` and comment lines gives exactly 29 calls, so 29
stands. It also missed that 802's `mode` writes are read by 824's path
(`robots_init`, robots.rs:1388); that is now in *Why*, and its
conclusion (harmless) stands.

## Status: COMPLETE (Phases 1-8)

Gates green after each commit (`cargo fmt --check`, `cargo clippy
--all-targets --locked -- -D warnings`, `cargo test --locked`,
`cargo build --locked`); goldens byte-identical throughout, never
`UPDATE_GOLDEN=1`:

- `64511b7` P1a: input key passed to responders (`run_responder(key)`);
  `system_get_event` returns `Option<Key>`; `GameState.input`, its
  accessors and `Key::to_u8`/`from_u8` deleted. Unit tests 69 -> 68
  (the round-trip test went with the accessors).
- `e55b480` P1b: `audio_sfx(sfx, pan)` / `audio_willy_sfx(note, length,
  pan)`; `GameState.audio_pan_x` deleted. Checked against the C
  original: every `audioPanX` store there also directly precedes its
  SFX call.
- `31c7977` P2: introduce `Game`, move `rng` into it. `Game { rng }`
  with `Game::new(seed)` = `GlibcRand::new()` + `srand(seed)` (srand
  fully reinitializes the generator, so a seed lands in the same
  state as the old lazy `Mutex` + `seed_rng`); free `rng::srand`/
  `rand`, `system_rnd` and `seed_rng` deleted; `game_frame(game, ..)`
  plumbs `&mut Game` only through `run_pending`/`run_responder`, the
  two steps that reach the rng (`codes_enter` and the codes responder
  re-roll). Unit tests stay at 68 (the rng test's vectors are
  unchanged; only its calls moved onto a local `GlibcRand`).
- `e754746` P3: fold `Dispatch` into `Game` (the plumbing commit).
  `game.dispatch: Dispatch` with `Dispatch::new()` reproducing the old
  thread-local's boot value (loader screen + queued loader enter);
  `set_screen`/`queue_pending` are methods on `Dispatch`;
  `dispatch()`/`with_dispatch`/the `DISPATCH` thread-local deleted.
  All four `run_*` take `&mut Game` and read a fresh
  `game.dispatch.screen` copy at entry, so the same-frame visibility
  rule is unchanged. Handlers that reach a dispatch write take `game`
  (game.rs: game_init_room, game_pause, do_game_responder,
  game_cheat_enabled, game_change_level, do_draw_once, do_game_drawer,
  do_game_ticker, clock_ticker; miner.rs: do_miner_ticker,
  miner_ticker, miner_drawer, move_left_right; cheat.rs,
  title.rs, loader.rs, die.rs, gameover.rs handlers); the rest stay
  game-less per the unused_variables stop signal. game.rs's
  `let game = &*GAME_STATE` locals renamed to `state`.
- `d6ad51b` P4a: move the scalar game-flow fields into `Game` as plain
  fields (same widths): level, mode, lives, item_count, cheat_enabled,
  music, paused, pause_anim (u8), inactivity_timer, frame, flash,
  score_items (u8). `Game::new` reproduces the old initializer field
  for field (lives 7, music true, mode Normal). `GameMode::from_u8`
  and the `mode()`/`set_mode()` accessors die with the mode byte (unit
  tests 68 -> 66). RMW sites translated literally (fetch_* returned
  the old value): pause_anim/inactivity/clock-tick reads-old-then-
  increments, item_count `-= 1; if == 0`, flash `^=`. Leaves take
  narrow params (level_dir(level, dir), level_init(level),
  level_erase_item(level, tile), level_drawer(flash), robots_init
  takes &Game, rope_init(level), miner_save(level, miner),
  miner_init(level)); `game_level()` deleted. Replay `set` directives
  are direct writes on replay's own `Game`.
- `41d4504` P4b: clocks into `Game` — clock_ticks: i32,
  score_clock: ClockTime, timer: Timer (Mutex wrappers dropped).
  robots_ticker takes clock_ticks: i32 (one load per tick, as
  before); do_draw_clock takes &Game. The intentional
  fire-on-257th-call clock off-by-one is preserved with its comment.
- `3072402` P4c: miner_willy_rope and miner_attr_split into `Game` as
  i32 (init 0 and 6). GAME_STATE is now just Mutex<Miner>.
  rope_draw/do_rope_drawer take &mut Game.
- `fcc9a34`: drop `Copy` from `Miner` (keep `Clone`) so a by-value
  `game.miner` read is a compile error instead of a silent fork; the
  two deliberate respawn-snapshot copies (miner_save/miner_restore)
  became explicit `.clone()` — the compiler found exactly those two.
- `5b905dd` P5: `miner: Miner` moves into `Game`; `GameState` and
  `GAME_STATE` are deleted outright (an empty shell would trip
  dead_code, so Phase 6 is docs-only). All ~15 miner lock sites go
  away; boundary fns that took `&mut Miner` from the pass lock
  collapse to just `game` (game_init_room, game_change_level,
  miner_ticker, miner_drawer, move_left_right, update_dir,
  do_miner_ticker, robots_ticker, rope_draw, miner_save,
  miner_restore, miner_init); pure physics leaves keep
  `&Miner`/`&mut Miner`. Replay set directives write game.miner
  directly. The change_level_above_guard test uses one Game world.
- `d369e20` Phase 6 (docs only; `GAME_STATE` itself was deleted in
  `5b905dd`, an empty shell would trip dead_code): AGENTS.md's `Game`
  section, borrow rule and module-table rows; plan banners and
  statuses; replay.rs comment wording.
- `19c78e0` docs hygiene after Part 1: stale AGENTS.md/plans
  references fixed, and the where-are-we review's findings recorded
  (the Phase 7-8 hazard list, the AUDIO-MESSAGE-PASSING audit result,
  the PEDANTIC decision).
- `84a6bb1` Phase 7a: CLOCK_REDRAW, DIE_LEVEL and the fn-local CHEAT_POS
  into `Game` as plain fields (clock_redraw/die_level/cheat_pos).
- `de61fb4` Phase 7b: LoaderFx, CodesState, TitleFx, GameOverFx into
  `Game`; the game-less drawers gained a game param.
- `1dc6b41` Phase 7c: MinerFx, RobotsState, RopeState into `Game`.
- `79a105f` Phase 7d: LevelsFx into `Game` as `Box<LevelsFx>`; the
  level fns take `&LevelsFx`/`&mut LevelsFx`.
- `eb6f789` Phase 8: the `Video` struct (pixels, text_ink, framebuffer,
  border) into `Game` as `game.video`; VIDEO_PIXEL/TEXT_INK/
  FRAMEBUFFER/BORDER_INDEX deleted; the stateful `video_*` free fns
  became `Video` methods; the dispatch.rs PausedDrawOnce workaround is
  deleted. End-state greps: `thread_local!` only in game_main.rs
  (platform), `Mutex` only AUDIO_STATE (audio thread).

Phase 2 review (reviewer-p2 subagent, reviewer.toml profile): verdict
ACCEPT, no critical findings, no warnings. It verified seeding
equivalence edge cases (srand reinitializes every field, so state is
a pure function of seed; seed 0 maps to 1), that no reader of the old
global rng path remains, that the codes.rs wrapper borrows are sound
(RefCell on CODES_STATE, &mut game.rng on disjoint data, no
re-entrant CODES_STATE access), that run_ticker/run_drawer correctly
stay game-less, and that the rng.rs/dispatch.rs test rewrites are
equivalent. Nothing applied except its wording fix to the Phase 2
bullet above. Its one coverage note: the Attempt::Second re-roll in
codes.rs is golden-uncovered (recorded in the commit message).

Phase 4 review (reviewer-p4 subagent, reviewer.toml profile): verdict
ACCEPT-WITH-CHANGES, zero behavioural defects. It verified all 9 RMW
translations preserve the old-value semantics against the C original,
both u8 overflow bounds (pause_anim wraps at 80; score_items bounded
by the game-wide item total, 82 < 255), Game::new vs the old
initializer field by field, GameMode PartialOrd order, the narrow
leaf params in levels.rs, robots_ticker's one-load-per-tick, replay
set-directive placement, and that no read moved across a write in the
frame. Applied its one finding: an em-dash in the new Game::new
comment (fixed in the 4a commit via rebase).

Phase 5 review (reviewer-p5 subagent, reviewer.toml profile): verdict
ACCEPT-WITH-CHANGES, no behavioural defects. It verified every
game.miner use is a field access, borrow, or one of exactly two
explicit .clone() calls; the two-phase borrow sites
(is_solid(game.miner.tile + .., &mut game.miner)) alias nothing
(left-to-right evaluation); all game_change_level call sites mutate
game.miner; re-entrancy is inexpressible with GAME_STATE gone; the
respawn clone semantics match the old Copy assignment; replay set
writes land at the same frame point. Applied its four comment fixes
(miner.rs header, robots_ticker doc, tests/replay.rs rationale) in
the Phase 6 docs commit, and added tests/replay.rs to the Phase 6
list.

Phase 3 review (reviewer-p3 subagent, reviewer.toml profile): verdict
ACCEPT-WITH-CHANGES, no behavioural defect. It verified the timing
contract is exactly the old Cell semantics (every dispatch read is at
the same entry point as the old `Cell::get`; writes as immediate as
the old copy-in), that `Dispatch::new()` is field-identical to the
removed initializer, that all 29 external set_screen/queue_pending
sites map 1:1 onto game.dispatch methods, that no fn got an unused
`game` param, and that no miner re-lock is reachable under the held
guard. Applied: the stale game_main.rs comment about the dispatch
thread-local, and one em-dash in the new impl block.

Phase 1 review (fresh Sonnet subagent, reviewer.md prompt): no critical
findings, no warnings. It verified responder-only reads of `input`, a
one-to-one mapping of every live `system_get_event` arm (the one path
the goldens don't cover), and every pan call site's value and
ordering. Nothing applied: its one optional suggestion (document the
`Some(Key::None)` contract) is already in `game_frame`'s comment.

Part 2 reviews (reviewer-p7a..p8 subagents, reviewer.toml profile), all
verdict ACCEPT with no behavioural defect: p7a verified the scalar
initializers, the &mut widenings and cheat_pos semantics, and required
one comment fix (the `cheat` golden pins cheat_enabled's persistence,
not cheat_pos's - applied in the amended commit); p7b verified all four
per-screen initializers and RMW orders; p7c verified the MinerFx/
RobotsState/RopeState constructors, the do_rope_drawer early-return
equivalence and the clone snapshots; p7d verified LevelsFx::new, the
boxed field and all call-site borrows, and suggested the ConveyR
"do not symmetrise" comment (applied); p8 verified Video::new, the
set_pixel pixel+framebuffer pairing, the text_ink write-back, the
output path and the end-state greps - its only finding was the stale
banner/Status this docs commit fixes.
