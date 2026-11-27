// Port of miner.c — Willy (the miner): input handling, jump/fall/walk physics,
// conveyor & ramp handling, collision, item pickup, and sprite rendering.
//
// This is a faithful, behaviour-preserving port. The miner state lives in
// Game.miner (Phase 5: a plain field, no lock); the minerWillyRope field is
// Game.miner_willy_rope. The ticker/drawer paths take `&mut Game` and touch
// game.miner directly; only the pure physics leaves (solid_check, jump_step,
// ground_check, fall_step, decide_movement) take &Miner/&mut Miner, and
// is_solid additionally takes &LevelsFx for the tile lookup. die.rs and
// cheat.rs read miner state through game as well.

use crate::audio::audio_willy_sfx;
use crate::common::Key;
use crate::dispatch::{DiePhase, Pending, Screen};
use crate::game::{
    Direction, Facing, Game, GameMode, Miner, NIGHTMAREROOM, game_change_level, game_got_item,
};
use crate::game_main::{
    system_is_joy_fire, system_is_joy_left, system_is_joy_right, system_is_key,
};
use crate::levels::{
    LevelsFx, TileType, level_erase_item, level_get_tile_ramp, level_get_tile_type,
};
use crate::misc::{Timer, timer_set, timer_update};
use crate::video::Video;

// Conveyor direction (game.h C_NONE/C_LEFT/C_RIGHT).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Conveyor {
    None,
    Left,
    Right,
}

#[derive(Clone, Copy)]
struct Jump {
    jump: i32,
    tile: i32,
    align: i32,
    // sfx
    length: i32,
    pitch: i32,
}

const fn jmp(jump: i32, tile: i32, align: i32, length: i32, pitch: i32) -> Jump {
    Jump {
        jump,
        tile,
        align,
        length,
        pitch,
    }
}

#[rustfmt::skip]
static MINER_SPRITE: [[u16; 16]; 16] = [
    [15360, 15360, 32256, 13312, 15872, 15360, 6144, 15360, 32256, 32256, 63232, 64256, 15360, 30208, 28160, 30464],
    [3840, 3840, 8064, 3328, 3968, 3840, 1536, 3840, 7040, 7040, 7040, 7552, 3840, 1536, 1536, 1792],
    [960, 960, 2016, 832, 992, 960, 384, 960, 2016, 2016, 3952, 4016, 960, 1888, 1760, 1904],
    [240, 240, 504, 208, 248, 240, 96, 240, 504, 1020, 2046, 1782, 248, 474, 782, 908],
    [3840, 3840, 8064, 2816, 7936, 3840, 1536, 3840, 8064, 16320, 32736, 28512, 7936, 23424, 28864, 12736],
    [960, 960, 2016, 704, 1984, 960, 384, 960, 2016, 2016, 3824, 3568, 960, 1760, 1888, 3808],
    [240, 240, 504, 176, 496, 240, 96, 240, 472, 472, 472, 440, 240, 96, 96, 224],
    [60, 60, 126, 44, 124, 60, 24, 60, 126, 126, 239, 223, 60, 110, 118, 238],
    [32768, 20480, 43008, 20480, 43008, 54528, 27136, 55040, 43648, 55232, 65472, 32256, 17408, 17408, 0, 0],
    [0, 0, 0, 0, 0, 11328, 7808, 16320, 10912, 22000, 11248, 24448, 4352, 8320, 0, 0],
    [0, 0, 0, 0, 0, 2832, 1952, 4080, 3432, 2748, 5500, 2784, 5440, 10816, 5120, 10240],
    [0, 0, 0, 0, 0, 712, 488, 1020, 682, 1375, 703, 1528, 272, 160, 0, 0],
    [0, 0, 0, 0, 0, 4928, 6016, 16320, 21824, 64160, 64832, 8096, 2176, 1280, 0, 0],
    [0, 0, 0, 0, 0, 2256, 1504, 4080, 5808, 15696, 16040, 1872, 680, 596, 40, 20],
    [0, 0, 0, 0, 0, 564, 376, 1020, 1364, 4010, 4052, 506, 136, 260, 0, 0],
    [3, 10, 21, 10, 21, 171, 86, 235, 341, 1003, 1023, 126, 34, 34, 0, 0],
];

#[rustfmt::skip]
static JUMP_INFO: [Jump; 18] = [
    jmp(-4, -32, 6, 5, 72),
    jmp(-4, 0, 4, 5, 74),
    jmp(-3, -32, 6, 4, 76),
    jmp(-3, 0, 6, 4, 78),
    jmp(-2, 0, 4, 3, 80),
    jmp(-2, -32, 6, 3, 82),
    jmp(-1, 0, 6, 2, 84),
    jmp(-1, 0, 6, 2, 86),
    jmp(0, 0, 6, 1, 88),
    jmp(0, 0, 6, 1, 88),
    jmp(1, 0, 6, 2, 86),
    jmp(1, 0, 6, 2, 84),
    jmp(2, 32, 4, 3, 82),
    jmp(2, 0, 6, 3, 80),
    jmp(3, 0, 6, 4, 78),
    jmp(3, 32, 4, 4, 76),
    jmp(4, 0, 6, 5, 74),
    jmp(4, 32, 4, 5, 72),
];

static MINER_SEQUENCE: [usize; 8] = [0, 1, 2, 3, 7, 6, 5, 4];

// File-local miner animation/save state (private fields; held by Game
// since OWNED-GAME-STATE Phase 7c).
pub(crate) struct MinerFx {
    // base row into MINER_SPRITE (0 or 8)
    frame: usize,
    seq_index: u8,
    timer: Timer,
    // save/restore copy of the miner across room transitions
    store: Miner,
}

impl MinerFx {
    pub(crate) fn new() -> Self {
        Self {
            frame: 0,
            seq_index: 0,
            timer: Timer {
                rate: 0,
                acc: 0,
                remainder: 0,
                divisor: 0,
            },
            store: Miner::default(),
        }
    }
}

// YALIGN macro from video.h.
const fn yalign(y: i32) -> i32 {
    4 | ((y & 4) >> 1) | (y & 2) | ((y & 1) << 1)
}

pub(crate) fn miner_set_seq(game: &mut Game, index: i32, speed: i32) {
    let fx = &mut game.miner_fx;
    timer_set(&mut fx.timer, 1, speed);
    fx.seq_index = u8::try_from(index).expect("seq index 0..=7");
}

pub(crate) fn miner_inc_seq(game: &mut Game) {
    let fx = &mut game.miner_fx;
    let next = u8::try_from(timer_update(&mut fx.timer)).expect("timer delta fits u8");
    fx.seq_index = fx.seq_index.wrapping_add(next) & 7;
}

// Upstream Miner_DrawSprite: minerSequence[index & 7].
pub(crate) fn miner_draw_sprite(video: &mut Video, pos: i32, paper: u8, ink: u8, index: i32) {
    let row = MINER_SEQUENCE[usize::try_from(index & 7).expect("3-bit mask")];
    video.draw_sprite(pos, &MINER_SPRITE[row], paper, ink);
}

pub(crate) fn miner_restore(game: &mut Game) {
    // Deliberate copy: the respawn snapshot. Explicit clone because
    // Miner is Clone but not Copy (Phase 5 hardening).
    game.miner = game.miner_fx.store.clone();
}

pub(crate) fn miner_save(game: &mut Game) {
    // Deliberate copy: the respawn snapshot (explicit clone, see above).
    game.miner_fx.store = game.miner.clone();
    game.miner_fx.frame = if game.level == NIGHTMAREROOM { 8 } else { 0 };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SolidOutcome {
    Solid,
    Clear,
    // Solid two rows down mid-descent (air == 1, jump > 9): the jump
    // arc ends here; the wrapper applies the air = 0 reset.
    Land,
}

fn solid_check(tile: i32, lookup: &dyn Fn(i32) -> TileType, miner: &Miner) -> SolidOutcome {
    if tile < 0 || tile == 512 {
        return SolidOutcome::Clear;
    }

    if lookup(tile) == TileType::Solid {
        return SolidOutcome::Solid;
    }

    if lookup(tile + 32) == TileType::Solid {
        return SolidOutcome::Solid;
    }

    if tile + 64 > 511 {
        return SolidOutcome::Clear;
    }

    if lookup(tile + 64) != TileType::Solid {
        return SolidOutcome::Clear;
    }

    if miner.align == 6 {
        return SolidOutcome::Solid;
    }

    if miner.air == 1 && miner.jump > 9 {
        return SolidOutcome::Land;
    }

    SolidOutcome::Clear
}

fn is_solid(levels: &LevelsFx, tile: i32, miner: &mut Miner) -> bool {
    // Copy the fields the lookup needs: the closure and the &mut miner must
    // not borrow the same place.
    let (air, jump) = (miner.air, miner.jump);
    match solid_check(tile, &|t| level_get_tile_type(levels, t, air, jump), miner) {
        SolidOutcome::Solid => true,
        SolidOutcome::Clear => false,
        SolidOutcome::Land => {
            // the original C mutates air inside the probe
            miner.air = 0;
            false
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum JumpOutcome {
    Above,
    BumpHead {
        y: i32,
        tile: i32,
    },
    Rise {
        y: i32,
        tile: i32,
        align: i32,
        pitch: i32,
        length: i32,
        apex: bool,
    },
}

// Pure core of the air == 1 (jumping) branch of do_miner_ticker.
fn jump_step(jump_idx: usize, y: i32, tile: i32, lookup: &dyn Fn(i32) -> TileType) -> JumpOutcome {
    let j = JUMP_INFO[jump_idx];
    let ny = y + j.jump;
    if ny < 0 {
        return JumpOutcome::Above;
    }
    let nt = tile + j.tile;
    if lookup(nt) == TileType::Solid || lookup(nt + 1) == TileType::Solid {
        return JumpOutcome::BumpHead {
            y: (ny + 8) & 120,
            tile: nt + 32,
        };
    }
    JumpOutcome::Rise {
        y: ny,
        tile: nt,
        align: j.align,
        pitch: j.pitch,
        length: j.length,
        apex: jump_idx + 1 == 18,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GroundOutcome {
    Below,
    HarmPass,
    Die,
    Land { convey_dir: Conveyor },
    Fall,
}

// Pure core of the align == 4 (feet on tile boundary) branch of
// do_miner_ticker: what is below Willy, and what happens this tick.
fn ground_check(tile_base: i32, air: i32, lookup: &dyn Fn(i32) -> TileType) -> GroundOutcome {
    let tile = tile_base + 64;
    if tile & 512 != 0 {
        return GroundOutcome::Below;
    }
    let t0 = lookup(tile);
    let t1 = lookup(tile + 1);
    if t0 == TileType::Harm || t1 == TileType::Harm {
        if air == 1 && (t0 <= TileType::Space || t1 <= TileType::Space) {
            return GroundOutcome::HarmPass;
        }
        return GroundOutcome::Die;
    }
    if t0 > TileType::Space || t1 > TileType::Space {
        if air >= 12 {
            return GroundOutcome::Die;
        }
        let convey_dir = if t0 == TileType::ConveyL || t1 == TileType::ConveyL {
            Conveyor::Left
        } else if t0 == TileType::ConveyR || t1 == TileType::ConveyR {
            Conveyor::Right
        } else {
            Conveyor::None
        };
        return GroundOutcome::Land { convey_dir };
    }
    GroundOutcome::Fall
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FallStep {
    air: i32,
    y: i32,
    align: i32,
    tile_add: i32,
    pitch: i32,
}

// Pure core of the falling tail of do_miner_ticker.
fn fall_step(air: i32, y: i32) -> FallStep {
    let mut air = air + 1;
    if air == 16 {
        // this affects the falling sound effect
        air = 12;
    }
    let y = y + 4;
    let (align, tile_add) = if y & 7 != 0 { (6, 0) } else { (4, 32) };
    FallStep {
        air,
        y,
        align,
        tile_add,
        pitch: 78 - air,
    }
}

fn move_left_right(game: &mut Game) {
    let mut y = 0;
    let mut offset = 0;

    if !game.miner.moving {
        return;
    }

    if game.miner_willy_rope > 0 {
        return;
    }

    if game.miner.dir == Facing::Right {
        if game.miner.frame < 3 {
            game.miner.frame += 1;
            return;
        }

        if game.miner.air == 0 {
            if level_get_tile_ramp(&game.levels, game.miner.tile + 64) == TileType::RampL {
                y = 8;
                offset = 32;
            } else if level_get_tile_ramp(&game.levels, game.miner.tile + 34) == TileType::RampR {
                y = -8;
                offset = -32;
            }
        }

        if game.miner.x == 30 * 8 {
            game_change_level(game, Direction::Right);
            return;
        }

        if is_solid(&game.levels, game.miner.tile + offset + 2, &mut game.miner) {
            return;
        }

        game.miner.x += 8;
        game.miner.tile += 1;
        game.miner.frame = 0;
    } else if game.mode != GameMode::Running {
        if game.miner.frame > 0 {
            game.miner.frame -= 1;
            return;
        }

        if game.miner.air == 0 {
            if level_get_tile_ramp(&game.levels, game.miner.tile + 31) == TileType::RampL {
                y = -8;
                offset = -32;
            } else if level_get_tile_ramp(&game.levels, game.miner.tile + 65) == TileType::RampR {
                y = 8;
                offset = 32;
            }
        }

        if game.miner.x == 0 {
            game_change_level(game, Direction::Left);
            return;
        }

        if is_solid(&game.levels, game.miner.tile + offset - 1, &mut game.miner) {
            return;
        }

        game.miner.x -= 8;
        game.miner.tile -= 1;
        game.miner.frame = 3;
    }

    // Apply vertical movement from ramps. Upstream 941841d: no early
    // change-level here when y + y would go negative — Miner_Ticker's
    // `y < 0` check catches it on the next pass, as in the original.
    game.miner.y += y;
    game.miner.tile += offset;
}

// Pure decision core of update_dir: given the left/right input flags,
// Willy's facing, and whether he was moving, returns the new
// (facing, moving). C's UpdateDir accumulates the flags into an int and
// its if-chain has no arm for both-pressed, so (true, true) leaves both
// fields unchanged.
fn decide_movement(left: bool, right: bool, dir: Facing, moving: bool) -> (Facing, bool) {
    match (left, right) {
        (false, false) => (dir, false),
        (true, false) if dir == Facing::Right => (Facing::Left, false),
        (true, false) => (dir, true),
        (false, true) if dir == Facing::Left => (Facing::Right, false),
        (false, true) => (dir, true),
        (true, true) => (dir, moving),
    }
}

fn update_dir(game: &mut Game, convey_dir: Conveyor) {
    // Upstream 69070b9: joystick left/right/fire feed the same inputs as the keys.
    let left = (system_is_key(Key::Left) || system_is_joy_left() || convey_dir == Conveyor::Left)
        && game.mode < GameMode::Running;
    let right = system_is_key(Key::Right)
        || system_is_joy_right()
        || convey_dir == Conveyor::Right
        || game.mode == GameMode::Running;

    let (dir, moving) = decide_movement(left, right, game.miner.dir, game.miner.moving);
    game.miner.dir = dir;
    game.miner.moving = moving;

    if (system_is_key(Key::Jump) || system_is_joy_fire()) && game.mode < GameMode::Running {
        game.miner.air = 1;
        game.miner.jump = 0;
        if game.miner_willy_rope > 0 {
            game.miner_willy_rope = -16;
            game.miner.y &= 120;
            game.miner.align = 4;
            game.miner.moving = true;
        }
    }
}

fn do_miner_ticker(game: &mut Game) {
    let convey_dir = Conveyor::None;

    if game.miner_willy_rope > 0 {
        update_dir(game, convey_dir);
        return;
    }

    if game.miner.air == 1 {
        let (air, jump) = (game.miner.air, game.miner.jump);
        match jump_step(
            usize::try_from(jump).expect("jump row >= 0"),
            game.miner.y,
            game.miner.tile,
            &|t| level_get_tile_type(&game.levels, t, air, jump),
        ) {
            JumpOutcome::Above => {
                game_change_level(game, Direction::Above);
                return;
            }
            JumpOutcome::BumpHead { y, tile } => {
                // we need to re-align Willy
                game.miner.y = y;
                game.miner.tile = tile;
                game.miner.align = 4;
                game.miner.air = 2;
                game.miner.moving = false;
                return;
            }
            JumpOutcome::Rise {
                y,
                tile,
                align,
                pitch,
                length,
                apex,
            } => {
                audio_willy_sfx(pitch, length, game.miner.x);

                game.miner.y = y;
                game.miner.tile = tile;
                game.miner.align = align;
                game.miner.jump += 1;

                if apex {
                    game.miner.air = 6;
                    return;
                }

                if game.miner.jump != 13 && game.miner.jump != 16 {
                    move_left_right(game);
                    return;
                }
            }
        }
    }

    if game.miner.align == 4 {
        let (air, jump) = (game.miner.air, game.miner.jump);
        match ground_check(game.miner.tile, air, &|t| {
            level_get_tile_type(&game.levels, t, air, jump)
        }) {
            GroundOutcome::Below => {
                game_change_level(game, Direction::Below);
                return;
            }
            GroundOutcome::HarmPass => {
                move_left_right(game);
                return;
            }
            GroundOutcome::Die => {
                game.dispatch
                    .queue_pending(Pending::Enter(Screen::Die(DiePhase::Init)));
                return;
            }
            GroundOutcome::Land { convey_dir } => {
                game.miner.air = 0;
                update_dir(game, convey_dir);
                move_left_right(game);
                return;
            }
            GroundOutcome::Fall => {}
        }
    }

    if game.miner.air == 1 {
        move_left_right(game);
        return;
    }

    game.miner.moving = false;
    if game.miner.air == 0 {
        game.miner.air = 2;
        return;
    }

    let step = fall_step(game.miner.air, game.miner.y);
    game.miner.air = step.air;
    audio_willy_sfx(step.pitch, 4, game.miner.x);
    game.miner.y = step.y;
    game.miner.align = step.align;
    game.miner.tile += step.tile_add;
}

pub(crate) fn miner_ticker(game: &mut Game) {
    do_miner_ticker(game);

    if game.miner.y < 0 {
        game_change_level(game, Direction::Above);
    }
}

pub(crate) fn miner_drawer(game: &mut Game) {
    let (air, jump) = (game.miner.air, game.miner.jump);
    let mut offset = 0;
    let mut align = game.miner.align;

    if game.miner.air == 0 {
        if level_get_tile_ramp(&game.levels, game.miner.tile + 64) == TileType::RampL {
            offset = game.miner.frame << 1;
            align = yalign(offset);
        } else if level_get_tile_ramp(&game.levels, game.miner.tile + 65) == TileType::RampR {
            offset = 6 - (game.miner.frame << 1);
            align = yalign(offset);
        }
    }

    let row = game.miner_fx.frame
        + game
            .miner
            .dir
            .sprite_row(usize::try_from(game.miner.frame).expect("frame 0..=3"));
    if game.video.draw_miner(
        ((game.miner.y + offset) << 8) | game.miner.x,
        &MINER_SPRITE[row],
        game.miner_attr_split,
    ) {
        game.dispatch
            .queue_pending(Pending::Enter(Screen::Die(DiePhase::Init)));
        return;
    }

    let mut tile = game.miner.tile;
    let mut adj = 1;
    for _ in 0..align {
        if level_get_tile_type(&game.levels, tile, air, jump) == TileType::Harm {
            game.dispatch
                .queue_pending(Pending::Enter(Screen::Die(DiePhase::Init)));
            return;
        }
        tile += adj;
        adj ^= 30;
    }

    let mut tile = game.miner.tile;
    let mut adj = 1;
    for _ in 0..align {
        if level_get_tile_type(&game.levels, tile, air, jump) == TileType::Item {
            level_erase_item(&mut game.levels, game.level, tile);
            game_got_item(game, game.miner.x);
        }
        tile += adj;
        adj ^= 30;
    }
}

pub(crate) fn miner_init(game: &mut Game) {
    game.miner.x = 20 * 8;
    game.miner.y = 13 * 8;
    game.miner.tile = 13 * 32 + 20;
    game.miner.align = 4;
    game.miner.moving = false;
    game.miner.air = 0;
    miner_save(game);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decide_movement_matches_the_c_flag_chain() {
        use Facing::{Left, Right};
        // no input: stop, facing unchanged
        assert_eq!(decide_movement(false, false, Right, true), (Right, false));
        // left only: turn and stop when facing right, else keep moving
        assert_eq!(decide_movement(true, false, Right, true), (Left, false));
        assert_eq!(decide_movement(true, false, Left, false), (Left, true));
        // right only: mirror image
        assert_eq!(decide_movement(false, true, Left, true), (Right, false));
        assert_eq!(decide_movement(false, true, Right, false), (Right, true));
        // both pressed: C's if-chain has no arm for the combined flag
        assert_eq!(decide_movement(true, true, Left, true), (Left, true));
        assert_eq!(decide_movement(true, true, Right, false), (Right, false));
    }

    // Stub for the real level_get_tile_type: all Space, with the same
    // out-of-domain -> Space behaviour (negative tiles included).
    fn lookup_of(tiles: &[TileType; 512]) -> impl Fn(i32) -> TileType + '_ {
        move |i| {
            if !(0..512).contains(&i) {
                TileType::Space
            } else {
                tiles[usize::try_from(i).expect("guarded to 0..512")]
            }
        }
    }

    fn miner_with(align: i32, air: i32, jump: i32) -> Miner {
        Miner {
            align,
            air,
            jump,
            ..Default::default()
        }
    }

    #[test]
    fn out_of_range_tiles_are_not_solid() {
        let tiles = [TileType::Space; 512];
        let lookup = lookup_of(&tiles);
        let m = Miner::default();
        assert_eq!(solid_check(-1, &lookup, &m), SolidOutcome::Clear);
        assert_eq!(solid_check(512, &lookup, &m), SolidOutcome::Clear);
    }

    #[test]
    fn solid_at_tile_or_one_row_down_blocks() {
        let mut tiles = [TileType::Space; 512];
        tiles[100] = TileType::Solid;
        let lookup = lookup_of(&tiles);
        let m = miner_with(4, 0, 0);
        assert_eq!(solid_check(100, &lookup, &m), SolidOutcome::Solid);

        let mut tiles = [TileType::Space; 512];
        tiles[132] = TileType::Solid; // tile + 32
        let lookup = lookup_of(&tiles);
        let m = miner_with(4, 0, 0);
        assert_eq!(solid_check(100, &lookup, &m), SolidOutcome::Solid);
    }

    #[test]
    fn past_bottom_edge_is_never_solid() {
        // tile + 64 > 511 returns Clear before the align check
        let tiles = [TileType::Space; 512];
        let lookup = lookup_of(&tiles);
        let m = miner_with(6, 0, 0);
        assert_eq!(solid_check(448, &lookup, &m), SolidOutcome::Clear);

        let mut tiles = [TileType::Space; 512];
        tiles[448] = TileType::Solid;
        let lookup = lookup_of(&tiles);
        let m = miner_with(4, 0, 0);
        assert_eq!(solid_check(448, &lookup, &m), SolidOutcome::Solid);

        let mut tiles = [TileType::Space; 512];
        tiles[480] = TileType::Solid; // tile + 32
        let lookup = lookup_of(&tiles);
        let m = miner_with(4, 0, 0);
        assert_eq!(solid_check(448, &lookup, &m), SolidOutcome::Solid);
    }

    #[test]
    fn solid_two_rows_down_only_blocks_when_aligned_or_landing() {
        let mut tiles = [TileType::Space; 512];
        tiles[164] = TileType::Solid; // tile + 64 for tile = 100
        let lookup = lookup_of(&tiles);

        let m = miner_with(4, 0, 0);
        assert_eq!(solid_check(100, &lookup, &m), SolidOutcome::Clear);

        let m = miner_with(6, 0, 0);
        assert_eq!(solid_check(100, &lookup, &m), SolidOutcome::Solid);

        // mid-jump past jump 9: the jump arc ends here
        let m = miner_with(4, 1, 10);
        assert_eq!(solid_check(100, &lookup, &m), SolidOutcome::Land);

        // jump <= 9 does not trigger it
        let m = miner_with(4, 1, 9);
        assert_eq!(solid_check(100, &lookup, &m), SolidOutcome::Clear);
    }

    #[test]
    fn jump_step_rises_using_jump_table() {
        let tiles = [TileType::Space; 512];
        let lookup = lookup_of(&tiles);
        // JUMP_INFO[0] = jmp(-4, -32, 6, 5, 72)
        assert_eq!(
            jump_step(0, 10, 100, &lookup),
            JumpOutcome::Rise {
                y: 6,
                tile: 68,
                align: 6,
                pitch: 72,
                length: 5,
                apex: false,
            }
        );
    }

    #[test]
    fn jump_step_above_when_y_goes_negative() {
        let tiles = [TileType::Space; 512];
        let lookup = lookup_of(&tiles);
        assert_eq!(jump_step(0, 2, 100, &lookup), JumpOutcome::Above);
    }

    #[test]
    fn jump_step_bumps_head_on_solid() {
        let mut tiles = [TileType::Space; 512];
        tiles[100] = TileType::Solid;
        let lookup = lookup_of(&tiles);
        // JUMP_INFO[1] = jmp(-4, 0, 4, 5, 74): ny = 96, nt = 100
        assert_eq!(
            jump_step(1, 100, 100, &lookup),
            JumpOutcome::BumpHead { y: 104, tile: 132 }
        );

        // solid only at nt + 1 also bumps
        let mut tiles = [TileType::Space; 512];
        tiles[101] = TileType::Solid;
        let lookup = lookup_of(&tiles);
        assert_eq!(
            jump_step(1, 100, 100, &lookup),
            JumpOutcome::BumpHead { y: 104, tile: 132 }
        );
    }

    #[test]
    fn jump_step_apex_on_last_table_entry() {
        let tiles = [TileType::Space; 512];
        let lookup = lookup_of(&tiles);
        // JUMP_INFO[17] = jmp(4, 32, 4, 5, 72)
        assert_eq!(
            jump_step(17, 100, 100, &lookup),
            JumpOutcome::Rise {
                y: 104,
                tile: 132,
                align: 4,
                pitch: 72,
                length: 5,
                apex: true,
            }
        );
    }

    // ground_check with tile_base = 100 inspects tiles 164 and 165.
    #[test]
    fn ground_below_when_tile_row_wraps() {
        let tiles = [TileType::Space; 512];
        let lookup = lookup_of(&tiles);
        assert_eq!(ground_check(448, 0, &lookup), GroundOutcome::Below);
    }

    #[test]
    fn ground_nothing_below_falls() {
        let tiles = [TileType::Space; 512];
        let lookup = lookup_of(&tiles);
        assert_eq!(ground_check(100, 0, &lookup), GroundOutcome::Fall);

        // an item does not stop a fall (Item < Space in the enum order)
        let mut tiles = [TileType::Space; 512];
        tiles[164] = TileType::Item;
        let lookup = lookup_of(&tiles);
        assert_eq!(ground_check(100, 0, &lookup), GroundOutcome::Fall);
    }

    #[test]
    fn ground_harm_kills_except_mid_jump_pass() {
        let mut tiles = [TileType::Space; 512];
        tiles[164] = TileType::Harm;
        let lookup = lookup_of(&tiles);
        assert_eq!(ground_check(100, 0, &lookup), GroundOutcome::Die);
        // air == 1 and the other tile is Space: Willy passes through mid-jump
        assert_eq!(ground_check(100, 1, &lookup), GroundOutcome::HarmPass);

        // the other tile solid-ish: still dies
        let mut tiles = [TileType::Space; 512];
        tiles[164] = TileType::Harm;
        tiles[165] = TileType::Solid;
        let lookup = lookup_of(&tiles);
        assert_eq!(ground_check(100, 1, &lookup), GroundOutcome::Die);

        // harm on the second tile only
        let mut tiles = [TileType::Space; 512];
        tiles[165] = TileType::Harm;
        let lookup = lookup_of(&tiles);
        assert_eq!(ground_check(100, 0, &lookup), GroundOutcome::Die);
    }

    #[test]
    fn ground_landing_detects_fall_death_and_conveyors() {
        let mut tiles = [TileType::Space; 512];
        tiles[164] = TileType::Solid;
        let lookup = lookup_of(&tiles);
        assert_eq!(
            ground_check(100, 11, &lookup),
            GroundOutcome::Land {
                convey_dir: Conveyor::None
            }
        );
        // hard fall (air >= 12) onto something solid-ish kills
        assert_eq!(ground_check(100, 12, &lookup), GroundOutcome::Die);

        let mut tiles = [TileType::Space; 512];
        tiles[164] = TileType::ConveyR;
        let lookup = lookup_of(&tiles);
        assert_eq!(
            ground_check(100, 5, &lookup),
            GroundOutcome::Land {
                convey_dir: Conveyor::Right
            }
        );

        let mut tiles = [TileType::Space; 512];
        tiles[165] = TileType::ConveyL;
        let lookup = lookup_of(&tiles);
        assert_eq!(
            ground_check(100, 5, &lookup),
            GroundOutcome::Land {
                convey_dir: Conveyor::Left
            }
        );
    }

    #[test]
    fn fall_step_moves_down_and_tracks_alignment() {
        // y lands on an 8px boundary: full tile step, align 4
        assert_eq!(
            fall_step(2, 100),
            FallStep {
                air: 3,
                y: 104,
                align: 4,
                tile_add: 32,
                pitch: 75,
            }
        );
        // mid-tile: align 6, no tile advance
        assert_eq!(
            fall_step(11, 96),
            FallStep {
                air: 12,
                y: 100,
                align: 6,
                tile_add: 0,
                pitch: 66,
            }
        );
    }

    #[test]
    fn fall_step_caps_air_at_16_to_12() {
        // air 15 -> 16 would keep rising; the engine clamps to 12 (falling sfx)
        assert_eq!(
            fall_step(15, 103),
            FallStep {
                air: 12,
                y: 107,
                align: 6,
                tile_add: 0,
                pitch: 66,
            }
        );
    }
}
