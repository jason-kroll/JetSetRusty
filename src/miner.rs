// Port of miner.c — Willy (the miner): input handling, jump/fall/walk physics,
// conveyor & ramp handling, collision, item pickup, and sprite rendering.
//
// This is a faithful, behaviour-preserving port. The miner state lives in
// Game.miner (Phase 5: a plain field, no lock); the minerWillyRope field is
// Game.miner_willy_rope. The miner orchestrators (move_left_right,
// update_dir, do_miner_ticker, miner_ticker, miner_drawer, miner_init) are
// impl Game methods (METHODS M2) taking &mut self and touching self.miner
// directly; the pure physics leaves (solid_check, jump_step, ground_check,
// fall_step, decide_movement) take &Miner/&mut Miner, is_solid additionally
// takes &LevelsFx for the tile lookup, and MinerFx::save/restore take the
// miner for the respawn snapshot. die.rs and cheat.rs read miner state
// through game as well.

use crate::audio::AudioCommand;
use crate::common::{Key, RoomId};
use crate::dispatch::{DiePhase, Pending, Screen};
use crate::game::{Direction, Facing, Game, GameMode, Miner, NIGHTMAREROOM};
use crate::levels::{LevelsFx, TileType, level_dir};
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

// Upstream Miner_DrawSprite: minerSequence[index & 7].
pub(crate) fn miner_draw_sprite(video: &mut Video, pos: i32, paper: u8, ink: u8, index: i32) {
    let row = MINER_SEQUENCE[usize::try_from(index & 7).expect("3-bit mask")];
    video.draw_sprite(pos, &MINER_SPRITE[row], paper, ink);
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
    // C: Miner_SetSeq
    pub(crate) fn set_seq(&mut self, index: i32, speed: i32) {
        timer_set(&mut self.timer, 1, speed);
        self.seq_index = u8::try_from(index).expect("seq index 0..=7");
    }

    // C: Miner_IncSeq
    pub(crate) fn inc_seq(&mut self) {
        let next = u8::try_from(timer_update(&mut self.timer)).expect("timer delta fits u8");
        self.seq_index = self.seq_index.wrapping_add(next) & 7;
    }

    pub(crate) fn restore(&self, miner: &mut Miner) {
        // Deliberate copy: the respawn snapshot. Explicit clone because
        // Miner is Clone but not Copy (Phase 5 hardening).
        *miner = self.store.clone();
    }

    pub(crate) fn save(&mut self, miner: &Miner, level: RoomId) {
        // Deliberate copy: the respawn snapshot (explicit clone, see above).
        self.store = miner.clone();
        self.frame = if level == NIGHTMAREROOM { 8 } else { 0 };
    }
}

// YALIGN macro from video.h.
const fn yalign(y: i32) -> i32 {
    4 | ((y & 4) >> 1) | (y & 2) | ((y & 1) << 1)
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
    match solid_check(tile, &|t| levels.tile_type(t, air, jump), miner) {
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
    Above {
        y: i32,
        tile: i32,
    },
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
    let nt = tile + j.tile;
    if ny < 0 {
        return JumpOutcome::Above {
            y: (ny + 8) & 120,
            tile: nt + 32,
        };
    }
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

impl Game {
    fn move_left_right(&mut self) {
        let mut y = 0;
        let mut offset = 0;

        if !self.miner.moving {
            return;
        }

        if self.miner_willy_rope > 0 {
            return;
        }

        if self.miner.dir == Facing::Right {
            if self.miner.frame < 3 {
                self.miner.frame += 1;
                return;
            }

            if self.miner.air == 0 {
                if self.levels.tile_ramp(self.miner.tile + 64) == TileType::RampL {
                    y = 8;
                    offset = 32;
                } else if self.levels.tile_ramp(self.miner.tile + 34) == TileType::RampR {
                    y = -8;
                    offset = -32;
                }
            }

            if self.miner.x == 30 * 8 {
                if level_dir(self.level, Direction::Right).is_some() {
                    self.game_change_level(Direction::Right);
                }
                return;
            }

            if is_solid(&self.levels, self.miner.tile + offset + 2, &mut self.miner) {
                return;
            }

            self.miner.x += 8;
            self.miner.tile += 1;
            self.miner.frame = 0;
        } else if self.mode != GameMode::Running {
            if self.miner.frame > 0 {
                self.miner.frame -= 1;
                return;
            }

            if self.miner.air == 0 {
                if self.levels.tile_ramp(self.miner.tile + 31) == TileType::RampL {
                    y = -8;
                    offset = -32;
                } else if self.levels.tile_ramp(self.miner.tile + 65) == TileType::RampR {
                    y = 8;
                    offset = 32;
                }
            }

            if self.miner.x == 0 {
                if level_dir(self.level, Direction::Left).is_some() {
                    self.game_change_level(Direction::Left);
                }
                return;
            }

            if is_solid(&self.levels, self.miner.tile + offset - 1, &mut self.miner) {
                return;
            }

            self.miner.x -= 8;
            self.miner.tile -= 1;
            self.miner.frame = 3;
        }

        // Apply vertical movement from ramps. Upstream 941841d: no early
        // change-level here when y + y would go negative — Miner_Ticker's
        // `y < 0` check catches it on the next pass, as in the original.
        self.miner.y += y;
        self.miner.tile += offset;
    }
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

impl Game {
    fn update_dir(&mut self, convey_dir: Conveyor) {
        // Upstream 69070b9: joystick left/right/fire feed the same inputs as the keys.
        let left = (self.input.is_held(Key::Left)
            || self.input.joy_left()
            || convey_dir == Conveyor::Left)
            && self.mode < GameMode::Running;
        let right = self.input.is_held(Key::Right)
            || self.input.joy_right()
            || convey_dir == Conveyor::Right
            || self.mode == GameMode::Running;

        let (dir, moving) = decide_movement(left, right, self.miner.dir, self.miner.moving);
        self.miner.dir = dir;
        self.miner.moving = moving;

        if (self.input.is_held(Key::Jump) || self.input.joy_fire()) && self.mode < GameMode::Running
        {
            self.miner.air = 1;
            self.miner.jump = 0;
            if self.miner_willy_rope > 0 {
                self.miner_willy_rope = -16;
                self.miner.y &= 120;
                self.miner.align = 4;
                self.miner.moving = true;
            }
        }
    }
}

impl Game {
    fn bump_head(&mut self, y: i32, tile: i32) {
        self.miner.y = y;
        self.miner.tile = tile;
        self.miner.align = 4;
        self.miner.air = 2;
        self.miner.moving = false;
    }

    fn do_miner_ticker(&mut self) {
        let convey_dir = Conveyor::None;

        if self.miner_willy_rope > 0 {
            self.update_dir(convey_dir);
            return;
        }

        if self.miner.air == 1 {
            let (air, jump) = (self.miner.air, self.miner.jump);
            match jump_step(
                usize::try_from(jump).expect("jump row >= 0"),
                self.miner.y,
                self.miner.tile,
                &|t| self.levels.tile_type(t, air, jump),
            ) {
                JumpOutcome::Above { y, tile } => {
                    if level_dir(self.level, Direction::Above).is_some() {
                        self.game_change_level(Direction::Above);
                    } else {
                        self.bump_head(y, tile);
                    }
                    return;
                }
                JumpOutcome::BumpHead { y, tile } => {
                    // we need to re-align Willy
                    self.bump_head(y, tile);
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
                    self.send_audio(AudioCommand::WillySfx {
                        note: pitch,
                        length,
                        pan: self.miner.x,
                    });

                    self.miner.y = y;
                    self.miner.tile = tile;
                    self.miner.align = align;
                    self.miner.jump += 1;

                    if apex {
                        self.miner.air = 6;
                        return;
                    }

                    if self.miner.jump != 13 && self.miner.jump != 16 {
                        self.move_left_right();
                        return;
                    }
                }
            }
        }

        if self.miner.align == 4 {
            let (air, jump) = (self.miner.air, self.miner.jump);
            match ground_check(self.miner.tile, air, &|t| {
                self.levels.tile_type(t, air, jump)
            }) {
                GroundOutcome::Below => {
                    if level_dir(self.level, Direction::Below).is_some() {
                        self.game_change_level(Direction::Below);
                    } else {
                        // A missing exit is an invisible floor, including input.
                        self.miner.air = 0;
                        self.update_dir(Conveyor::None);
                        self.move_left_right();
                    }
                    return;
                }
                GroundOutcome::HarmPass => {
                    self.move_left_right();
                    return;
                }
                GroundOutcome::Die => {
                    self.dispatch
                        .queue_pending(Pending::Enter(Screen::Die(DiePhase::Init)));
                    return;
                }
                GroundOutcome::Land { convey_dir } => {
                    self.miner.air = 0;
                    self.update_dir(convey_dir);
                    self.move_left_right();
                    return;
                }
                GroundOutcome::Fall => {}
            }
        }

        if self.miner.air == 1 {
            self.move_left_right();
            return;
        }

        self.miner.moving = false;
        if self.miner.air == 0 {
            self.miner.air = 2;
            return;
        }

        let step = fall_step(self.miner.air, self.miner.y);
        self.miner.air = step.air;
        self.send_audio(AudioCommand::WillySfx {
            note: step.pitch,
            length: 4,
            pan: self.miner.x,
        });
        self.miner.y = step.y;
        self.miner.align = step.align;
        self.miner.tile += step.tile_add;
    }
}

impl Game {
    pub(crate) fn miner_ticker(&mut self) {
        self.do_miner_ticker();

        if self.miner.y < 0 {
            if level_dir(self.level, Direction::Above).is_some() {
                self.game_change_level(Direction::Above);
            } else {
                self.bump_head((self.miner.y + 8) & 120, self.miner.tile + 32);
            }
        }
    }
}

impl Game {
    pub(crate) fn miner_drawer(&mut self) {
        let (air, jump) = (self.miner.air, self.miner.jump);
        let mut offset = 0;
        let mut align = self.miner.align;

        if self.miner.air == 0 {
            if self.levels.tile_ramp(self.miner.tile + 64) == TileType::RampL {
                offset = self.miner.frame << 1;
                align = yalign(offset);
            } else if self.levels.tile_ramp(self.miner.tile + 65) == TileType::RampR {
                offset = 6 - (self.miner.frame << 1);
                align = yalign(offset);
            }
        }

        let row = self.miner_fx.frame
            + self
                .miner
                .dir
                .sprite_row(usize::try_from(self.miner.frame).expect("frame 0..=3"));
        if self.video.draw_miner(
            ((self.miner.y + offset) << 8) | self.miner.x,
            &MINER_SPRITE[row],
            self.miner_attr_split,
        ) {
            self.dispatch
                .queue_pending(Pending::Enter(Screen::Die(DiePhase::Init)));
            return;
        }

        let mut tile = self.miner.tile;
        let mut adj = 1;
        for _ in 0..align {
            if self.levels.tile_type(tile, air, jump) == TileType::Harm {
                self.dispatch
                    .queue_pending(Pending::Enter(Screen::Die(DiePhase::Init)));
                return;
            }
            tile += adj;
            adj ^= 30;
        }

        let mut tile = self.miner.tile;
        let mut adj = 1;
        for _ in 0..align {
            if self.levels.tile_type(tile, air, jump) == TileType::Item {
                self.levels.erase_item(self.level, tile);
                self.game_got_item(self.miner.x);
            }
            tile += adj;
            adj ^= 30;
        }
    }
}

impl Game {
    pub(crate) fn miner_init(&mut self) {
        self.miner.x = 20 * 8;
        self.miner.y = 13 * 8;
        self.miner.tile = 13 * 32 + 20;
        self.miner.align = 4;
        self.miner.moving = false;
        self.miner.air = 0;
        self.miner_fx.save(&self.miner, self.level);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::{FrameInput, Joy};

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

    fn world_in_room(level: RoomId) -> Game {
        let mut world = Game::new(0, "test", -1);
        world.level = level;
        world.levels.init(&mut world.video, level);
        world
    }

    fn hold_key(world: &mut Game, key: Key) {
        let mut held = [false; 36];
        held[key as usize] = true;
        world.input = FrameInput::new(Vec::new(), held, Joy::new());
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
        assert_eq!(
            jump_step(0, 2, 100, &lookup),
            JumpOutcome::Above { y: 0, tile: 100 }
        );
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

    #[test]
    fn missing_left_exit_blocks_and_allows_moving_away() {
        let room = RoomId::from_index(43); // Conservatory Roof has no left exit.
        let mut world = world_in_room(room);
        world.miner = Miner {
            x: 0,
            y: 104,
            tile: 13 * 32,
            align: 4,
            dir: Facing::Left,
            moving: true,
            ..Default::default()
        };

        world.move_left_right();
        assert_eq!(world.level, room);
        assert_eq!(world.miner.x, 0);
        assert_eq!(world.miner.tile, 13 * 32);

        world.miner.dir = Facing::Right;
        world.miner.frame = 3;
        world.move_left_right();
        assert_eq!(world.level, room);
        assert_eq!(world.miner.x, 8);
        assert_eq!(world.miner.tile, 13 * 32 + 1);
    }

    #[test]
    fn missing_right_exit_blocks_and_allows_moving_away() {
        let room = RoomId::from_index(0); // The Off Licence has no right exit.
        let mut world = world_in_room(room);
        world.miner = Miner {
            x: 30 * 8,
            y: 104,
            tile: 13 * 32 + 30,
            align: 4,
            frame: 3,
            dir: Facing::Right,
            moving: true,
            ..Default::default()
        };

        world.move_left_right();
        assert_eq!(world.level, room);
        assert_eq!(world.miner.x, 30 * 8);
        assert_eq!(world.miner.tile, 13 * 32 + 30);

        world.miner.dir = Facing::Left;
        world.miner.frame = 0;
        world.move_left_right();
        assert_eq!(world.level, room);
        assert_eq!(world.miner.x, 29 * 8);
        assert_eq!(world.miner.tile, 13 * 32 + 29);
    }

    #[test]
    fn missing_above_exit_bumps_head_without_repeating_transition() {
        let room = RoomId::from_index(0); // The Off Licence has no above exit.
        let mut world = world_in_room(room);
        world.miner = Miner {
            x: 16 * 8,
            y: 2,
            tile: 16,
            align: 6,
            air: 1,
            moving: true,
            ..Default::default()
        };

        world.miner_ticker();
        assert_eq!(world.level, room);
        assert_eq!(world.miner.y, 0);
        assert_eq!(world.miner.tile, 16);
        assert_eq!(world.miner.align, 4);
        assert_eq!(world.miner.air, 2);
        assert!(!world.miner.moving);

        world.miner_ticker();
        assert_eq!(world.level, room);
        assert_eq!(world.miner.y, 4);
        assert_eq!(world.miner.air, 3);
    }

    #[test]
    fn missing_above_exit_repairs_negative_ramp_position() {
        let room = RoomId::from_index(0);
        let mut world = world_in_room(room);
        world.miner = Miner {
            x: 16 * 8,
            y: -8,
            tile: -16,
            align: 4,
            moving: true,
            ..Default::default()
        };

        world.miner_ticker();
        assert_eq!(world.level, room);
        assert_eq!(world.miner.y, 0);
        assert_eq!(world.miner.tile, 16);
        assert_eq!(world.miner.align, 4);
        assert_eq!(world.miner.air, 2);
        assert!(!world.miner.moving);
    }

    #[test]
    fn missing_below_exit_lands_and_allows_horizontal_movement() {
        let room = RoomId::from_index(0); // The Off Licence has no below exit.
        let mut world = world_in_room(room);
        world.miner = Miner {
            x: 16 * 8,
            y: 15 * 8,
            tile: 15 * 32 + 16,
            align: 4,
            air: 5,
            dir: Facing::Right,
            ..Default::default()
        };
        hold_key(&mut world, Key::Right);

        world.miner_ticker();
        assert_eq!(world.level, room);
        assert_eq!(world.miner.y, 15 * 8);
        assert_eq!(world.miner.air, 0);

        for _ in 0..3 {
            world.miner_ticker();
        }
        assert_eq!(world.level, room);
        assert_eq!(world.miner.x, 17 * 8);
        assert_eq!(world.miner.tile, 15 * 32 + 17);
        assert_eq!(world.miner.air, 0);
    }

    #[test]
    fn bridge_right_exit_still_enters_room_zero() {
        let mut world = world_in_room(RoomId::from_index(1));
        world.miner = Miner {
            x: 30 * 8,
            y: 15 * 8,
            tile: 15 * 32 + 30,
            align: 4,
            frame: 3,
            dir: Facing::Right,
            moving: true,
            ..Default::default()
        };

        world.move_left_right();
        assert_eq!(world.level, RoomId::from_index(0));
        assert_eq!(world.miner.x, 0);
        assert_eq!(world.miner.tile, 15 * 32);
    }
}
