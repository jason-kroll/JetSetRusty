# Jet Set Willy!

Right! So, this is an awfully complicated codebase for a ZX Spectrum game
from the 1980s. It takes some effort to get one's head around it. Documenting
everything inside the source files would make them too big, so we'll put things
in this directory.

## ZX Spectrum Color Management

Remember that this is a Rust port of a C implementation of a ZX Spectrum game. I
happen to think this is the most brilliant game ever made, but I don't have the
bandwidth to die on that hill in a README file that possibly no one is ever
going to read. Anyway.

The ZX Spectrum had a resolution of 256x192 pixels. Yeah, that isn't much. For
comparison, Commodore 64 had 320 x 200 so you could do 40 x 25 text with
8x8-pixel glyphs, whereas ZX Spectrum did 32x24 8x8 text cells. So not even 40
columns!

And, colors were implemented in a memory-efficient way: each byte was 8 pixels,
on or off. If on, then ink-colored; if off, then paper-colored. So, at memory
address 0x4000 through 0x57ff, you just had bytes of pixels. Then at 0x5800
suddenly you had the "attribute bytes" laid out like so:
- Bits 0..2 -> ink color
- Bits 3..5 -> paper color
- Bit  6    -> bright flag (vs normal)
- Bit  7    -> flash

 ```text
Attribute byte        Pixels whose ink/paper/bright/flash it controls
0x5800                x =   0..7,   y = 0..7
0x5801                x =   8..15,  y = 0..7
0x5802                x =  16..23,  y = 0..7
...
0x581f                x = 248..255, y = 0..7
0x5820                x =   0..7,   y = 8..15
 ```

 ```text
1 attribute byte   -> one 8×8 cell
8 attribute bytes  -> eight cells side by side  ==  64×8 pixels
32 attribute bytes -> one complete row of cells == 256×8 pixels
 ```

 The attribute table runs left to right like normal (X, Y) coordinates:
 ```text
   cell (0,0), cell (1,0), ... cell (31,0),
   cell (0,1), cell (1,1), ... cell (31,1),
   ...
 ```

 The pixel bitmap is different, naturally:
 - One bitmap byte represents eight horizontal pixels on one scanline.
 - Eight bitmap bytes represent the eight scanlines of one 8×8 cell.
 - But those eight bitmap bytes are not at eight consecutive addresses on the Spectrum.

 For the top-left cell, they are at:
 ```text
0x4000, 0x4100, 0x4200, 0x4300,
0x4400, 0x4500, 0x4600, 0x4700
 ```

And their shared attribute is stored separately at 0x5800.

The relationship looks like this:
 ```text
8 bitmap bytes, at non-consecutive addresses      -> one 8×8 cell's pixels
1 attribute byte, in the separate attribute table -> that cell's colours
 ```

So! One complication that falls out of this is that if you're moving a little
Willy across cells to one where the ink color is different, either Willy has to
accept the new ink color or the square has got to accept Willy's color.

This doesn't affect us directly because the C port moved away from the Spectrum
model anyway--modern per-pixel SDL is the order of the day--but gosh it's
interesting how Spectrum did graphics. You know, I remember when SDL first came
out and they ported Civilization to Linux if I recall. It was a big deal.

Our Video struct actually contains two pixel representations: a vector of pixels
and the framebuffer itself (a bunch o' bytes):

 ```rust
pub(crate) struct Video {
    pixels: Vec<Pixel>,
    text_ink: [u8; 2],
    framebuffer: [u8; WIDTH * HEIGHT],
    border: usize,
}
 ```

Our output framebuffer is one byte per pixel, with each byte containing an index
into our 16-entry `VIDEO_COLOUR` palette, so we're not even in Amiga land yet.

So we're just a port of the C code to Rust (with an awful lot of LLM-generated
slop and churn, sorry about that it was a learning experience and maybe that's
how "AI" ends the world by drowning us in slop), and the C port retains the
Spectrum-era core from the original game *except* for the shared 8x8 color
attributes and the unusual screen-memory layout of the Spectrum.

Most everything else is the same:
- 256×192 internal resolution
- 8×8 tiles
- 16×16 character sprites
- Bitmap glyph and sprite data
- Ink/paper terminology
- Palette-index colours
- Border colour
- Software pixel drawing
- Gameplay and collision behaviour

Some additions though:
- Per-pixel coloring (no more color clashing, authentic though it might have been)
- Stereo sound
- Polyphonic music

There was an Acorn version of Jet Set Willy that was fancier and more colorful,
maybe some day I'll look into that one too. I also don't mind JSW 2, I know
people have it in for that one and it's not truly Matthew Smith etc etc but I
think it's a fine sequel and the rooms are really funny. Anyway.

## State Management

Now, off the bat or out of the gate or stepping out of that crashed little
airplane in Nomen Luni (a fool from years ago perhaps), let's note that the
gameplay core is a finite state machine. Replay makes it deterministic by fixing
the seed, input, and audio timing. It's a surprising lot of state, though. And
we've got to represent it somehow. [`game.rs`](../src/game.rs) is how. The
[`Game` struct](../src/game.rs) keeps track of everything, or at least owns
everything that does.

### What Game Does Not Own

Let's just call out the exceptions first:

   | | State outside `Game` | Purpose |
   |:---|:---|:---|
   | **Platform implementations** | `SdlPlatform`, including SDL, the window, renderer, input devices, and audio stream; `ReplayPlatform`, including the replay script and current frame | Provide live or scripted input, present the finished frame or skip presentation during replay, and indicate whether the game should keep running. |
   | **Entry-point timing** | Live wall-clock pacing state (`frame_time` and `timer_frame`); the shared flash timer (`timer_flash`) | Wall-clock pacing decides when live frames run. The flash timer advances once per game frame and periodically toggles `game.flash`, identically in live play and replay. |
   | **Audio-thread state** | `Mixer`, `MUSIC_PLAYING`, and `MUSIC_CLOCK` | Generate music and sound effects independently of the frame loop. The mixer receives queued `AudioCommand`s from `Game` and publishes selected music state back to game code. |

And so to game.

### The Game Struct

The C version we're porting from tended to use mutable global variables, which
we've since collected into a single game state struct, which we locked and
unlocked and mutexed willy nilly. This was not elegant. So, we've gone and made
a single owned struct instance (or value) that we pass in / inject.

 ```rust
let mut game = Game::new(seed, version, debug_item_count);
 ```

That's the game state. See `run()` in [`game_main.rs`](../src/game_main.rs) to
watch it get initialized.

#### Named State Components

Here is a table of the 15 named state components in `Game`:

| Field | Type | Responsibility |
|:---|:---|:---|
| `rng` | `GlibcRand` | The pseudo-random generator's internal state, used for the copy-protection code. |
| `dispatch` | `Dispatch` | The current `Screen` and an optional `Pending` transition. |
| `score_clock` | `ClockTime` | The in-game clock: hour, minute, and AM/PM. |
| `timer` | `Timer` | The fractional timer controlling gameplay update cadence. |
| `miner` | `Miner` | Willy's position, tile, alignment, animation frame, facing, movement, jumping, and falling state. |
| `loader_fx` | `LoaderFx` | Loading-screen tick count and flashing text. |
| `codes` | `CodesState` | Copy-protection attempts, required code, entered digits, and cursor state. |
| `title_fx` | `TitleFx` | Title ticker position, animation frame, colour cycling, and changing text. |
| `gameover_fx` | `GameOverFx` | Boot-animation counter and the animated GAME OVER text. |
| `miner_fx` | `MinerFx` | Willy's animation sequence and the saved position used when respawning. |
| `robots` | `RobotsState` | The eight guardian slots for the current room. |
| `rope` | `RopeState` | Rope position, direction, attachment state, side, colour, and room activity. |
| `levels` | `Box<LevelsFx>` | Mutable copies of all 60 rooms, item state, conveyor animation, and prepared tile-drawing data. |
| `video` | `Video` | The pixel buffer, palette-index framebuffer, border colour, and current text colours. |
| `input` | `FrameInput` | The current frame's input events, event-consumption cursor, held keys, and joystick state. |

#### Other Fields

| Field | Type | Responsibility |
|:---|:---|:---|
| `level` | `RoomId` | Current room index, constrained to `0..=59`. |
| `mode` | `GameMode` | Normal play, Maria, running Willy, or toilet victory sequence. |
| `lives` | `u8` | Lives remaining. |
| `item_count` | `i32` | Items remaining to collect. |
| `cheat_enabled` | `bool` | Whether the writetyper cheat has been activated. |
| `music` | `bool` | The player's music on/off preference. |
| `paused` | `bool` | Whether gameplay is paused. |
| `pause_anim` | `u8` | Counter for the pause colour animation. |
| `inactivity_timer` | `i32` | Counts inactivity while music is off, eventually triggering pause. |
| `frame` | `bool` | Whether the current gameplay update should tick and draw. |
| `flash` | `bool` | Shared flashing state used by screens such as the loader and code entry. |
| `score_items` | `u8` | Number of items collected, displayed in the status bar. |
| `clock_ticks` | `i32` | Sub-minute clock counter, also reused by some game sequences. |
| `miner_willy_rope` | `i32` | Willy's attached rope segment, including negative release states. |
| `miner_attr_split` | `i32` | Controls Willy's colour split, including the underwater colour change. |
| `clock_redraw` | `bool` | Dirty flag indicating that the status-bar clock needs redrawing. |
| `die_level` | `u8` | Death-animation colour countdown. |
| `cheat_pos` | `usize` | Progress through the writetyper sequence, preserved across games. |
| `quit_requested` | `bool` | Asks the outer platform loop to exit. |
| `version` | `&'static str` | Version text shown by the loader. |
| `debug_item_count` | `i32` | The `--items` override, with a negative value meaning unset. |
| `audio_cmds` | `Vec<AudioCommand>` | Commands queued for the mixer during the current frame. |

## How One Frame Works

TBD
