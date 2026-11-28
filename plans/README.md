# plans/ - index and status

Every document here is either **history** (delivered, kept for the trail)
or the **one open decision**. Each file carries a status banner under its
title and a `## Status` section at the bottom with the commit list, so a
plan opened directly cannot be mistaken for queued work.

`TARGET-ARCHITECTURE.md` is the destination these plans step toward; it
defines "idiomatic" concretely enough to measure a refactor against.
Read it first when judging whether a proposed change is worth making.

## Open

None. New work (for example deeper per-room golden coverage beyond the
left-edge sweeps) needs a new plan document, not the reopening of a
COMPLETE one.

## Delivered (history only - do not re-execute)

| Document | What it did |
|---|---|
| [DOMAIN-TYPES.md](DOMAIN-TYPES.md) | Roadmap step 6: `RoomId` newtype (u8, 0..=59) for `Game.level`, the room consts and the 60-entry table indexing, delivered as D1 at `900257f` (seven `level 0..59` expects fell; `.expect(` 110->103, `try_from(` 84->79). D2-D4 (PaletteIndex, Note/Pan, TileSlot) parked at `ae8e248` with rationale; tile-cell/pixel domains stay `i32` by design. |
| [AUDIO-MESSAGE-PASSING.md](AUDIO-MESSAGE-PASSING.md) | Roadmap step 5: pure `Mixer` driven by `AudioCommand`s queued on `Game` (drained at dispatch step boundaries and before back-channel reads), back-channel via `MUSIC_PLAYING`/`MUSIC_CLOCK` atomics; the only `Mutex` left is the mixer's. Phases A1-A2, `a17f852` last, docs in the final commit. |
| [PLATFORM-SEAM.md](PLATFORM-SEAM.md) | Roadmap step 4: `Platform` trait with `SdlPlatform` (game_main.rs) and `ReplayPlatform` (replay.rs); game code reads a per-frame `FrameInput` (platform.rs) instead of `game_main` statics; no `thread_local!` left. Phases P1-P3, `3a8a3ff` last, docs in the final commit. |
| [METHODS.md](METHODS.md) | Roadmap step 3: converted the free fns taking `&mut Game` into methods on the owning types (`impl Game` orchestrators, `impl RobotsState`/`RopeState`/`LevelsFx`/... module methods; dispatch `run_*` stay free per Rule C), phases M1-M6, `bdff85a` last, docs in the final commit. |
| [ATOMIC-MIRRORS-AND-LOCK-CHOREOGRAPHY.md](ATOMIC-MIRRORS-AND-LOCK-CHOREOGRAPHY.md) | Removed the `miner_air`/`miner_jump` atomic mirrors and the drop-guard-before-sync choreography; one miner lock per pass, passed down as `&mut Miner`. |
| [CONSOLIDATE-THREAD-LOCALS.md](CONSOLIDATE-THREAD-LOCALS.md) | Collapsed 30 per-field thread-locals into one struct per module; moved `flash`, `rng` and friends into `GAME_STATE`. |
| [ENUMS-AS-INTEGERS.md](ENUMS-AS-INTEGERS.md) | Replaced the C-era "enums are ints" casts with typed enums (~100 sites). |
| [FN-POINTER-DISPATCH.md](FN-POINTER-DISPATCH.md) | Replaced the C `EVENT` fn-pointer slots with `dispatch.rs`'s typed `Screen` state machine. |
| [LOCK-EXPECT-MESSAGES.md](LOCK-EXPECT-MESSAGES.md) | Named every lock in its `.expect(...)`; ratcheted `unwrap_used = "deny"`. |
| [MINER-FACING-TYPES.md](MINER-FACING-TYPES.md) | Typed Willy's movement state (`Facing`, moving, `Conveyor`), the deferred item from ENUMS-AS-INTEGERS. |
| [NARROW-TYPES-AT-BOUNDARIES.md](NARROW-TYPES-AT-BOUNDARIES.md) | Narrowed storage/IO types (`usize` indices, `u8` palette) with checked conversions at each boundary. Superseded by the residual plan below. |
| [NARROW-TYPES-RESIDUAL.md](NARROW-TYPES-RESIDUAL.md) | Cast-lint ratchet (four clippy cast lints denied) plus the `PixelFlags` newtype; records the deliberate lint-invisible `as` stays. |
| [OWNED-GAME-STATE.md](OWNED-GAME-STATE.md) | Replaced the `GAME_STATE` static with an owned `Game` passed down as `&mut Game` (Part 1, Phases 1-6), then folded every per-module thread-local and the video buffer into it (Part 2, Phases 7-8, `eb6f789`). No mutable game statics remain outside the platform shell and the audio mutex. |
| [PHYSICS-UNIT-TESTS.md](PHYSICS-UNIT-TESTS.md) | Extracted pure cores from the miner physics and pinned them with unit tests. |
| [PIXEL-FLAG-ACCESSOR.md](PIXEL-FLAG-ACCESSOR.md) | Un-duplicated `B_WILLY` behind `video_pixel_has_willy`. |
| [PUB-VISIBILITY-SWEEP.md](PUB-VISIBILITY-SWEEP.md) | Swept `pub` to `pub(crate)` and denied `unreachable_pub`. |
| [REMAINING-GOLDEN-GAPS.md](REMAINING-GOLDEN-GAPS.md) | Added the `harm`, `transitions` and `fuzz` golden scenarios. |
| [REMAINING-UNIT-TEST.md](REMAINING-UNIT-TEST.md) | Unit-pinned the `game_change_level(Above)` guard the goldens cannot reach. |
| [ROBOTS-UNIT-TESTS.md](ROBOTS-UNIT-TESTS.md) | Extracted pure cores from the guardians and unit-tested movement/init. |
| [ROOM-SWEEP-GOLDENS.md](ROOM-SWEEP-GOLDENS.md) | One seeded fuzz golden per room (`sweep-00..59`). |
| [SMALL-IDIOMS.md](SMALL-IDIOMS.md) | Flash flag to `bool`, joystick state to a struct, replay exit code. |
| [STORAGE-AND-DOCS-HYGIENE.md](STORAGE-AND-DOCS-HYGIENE.md) | Storage/doc hygiene pass over the tree at `294295b`. |
| [THREAD-LOCAL-ACCESSORS.md](THREAD-LOCAL-ACCESSORS.md) | Deleted the paired thread-local accessor boilerplate in favour of direct `.with(...)`. |
| [TYPED-TEXT-AND-STATE.md](TYPED-TEXT-AND-STATE.md) | Typed the C-shaped text grammar (`TextToken`) and state slots. |
