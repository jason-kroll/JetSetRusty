use crate::common::{HEIGHT, Key, TICKRATE, WIDTH};
use crate::game::Game;
use crate::misc::{
    Timer, Viewport, colour_rgb, timer_set, timer_update, video_viewport, windowed_size,
};
use crate::platform::{
    FrameInput, Joy, JoyEvent, Platform, SDL_SCANCODES, keycode_i32, map_joy_event, map_keycode,
};
use crate::video::Video;
use sdl3::audio::{AudioCallback, AudioFormat, AudioSpec, AudioStream, AudioStreamWithCallback};
use sdl3::event::Event as SdlEvent;
use sdl3::joystick::{Joystick, JoystickId};
use sdl3::keyboard::{Keycode, Scancode};
use sdl3::pixels::{Color, PixelFormat};
use sdl3::rect::Rect;
use sdl3::render::{BlendMode, ScaleMode, Texture, WindowCanvas};
use sdl3::{AudioSubsystem, EventPump, JoystickSubsystem, Sdl, VideoSubsystem};
use std::process::ExitCode;

use crate::audio::{SAMPLERATE, audio_init, audio_output};

// libc rand/srand are vendored in safe Rust in src/rng.rs (glibc's TYPE_3
// generator, pinned to libc's exact sequence by tests there), so no libc FFI
// remains in the crate.

// ---- Private SDL helpers ----------------------------------------------------

// SDL calls this on its audio thread whenever the output stream needs more
// data. The sample buffer belongs to the callback and is reused; audio_output
// fills it under one mixer lock before we hand it to the stream. The sdl3
// crate generates the required `unsafe extern "C"` trampoline internally, so
// this callback itself is safe.
struct SdlAudioCallback {
    buffer: Vec<i16>,
}

impl SdlAudioCallback {
    const fn new() -> Self {
        Self { buffer: Vec::new() }
    }
}

impl AudioCallback<i16> for SdlAudioCallback {
    fn callback(&mut self, stream: &mut AudioStream, requested: i32) {
        // `requested` is the number of interleaved i16 samples SDL wants
        // (SDL3's additional_amount is in bytes; the crate divides by the
        // sample size). resize allocates only when SDL asks for a larger
        // buffer than any previous request.
        let samples = usize::try_from(requested.max(0)).expect("clamped >= 0");
        self.buffer.resize(samples, 0);
        audio_output(&mut self.buffer);
        let _ = stream.put_data_i16(&self.buffer);
    }
}

// Copy the palette-index framebuffer into the streaming texture as RGB. Only
// the B, G, R bytes are written; the alpha byte is left untouched, as the
// original per-pixel writes did. ARGB8888 is 4 bytes/pixel, laid out B,G,R,A
// in memory on little-endian.
fn present_frame(video: &Video, texture: &mut Texture) {
    texture
        .with_lock(None, |buf: &mut [u8], pitch: usize| {
            video.with_framebuffer(|fb| {
                for (pos, &index) in fb.iter().enumerate() {
                    let offset = (pos / WIDTH as usize) * pitch + (pos & 255) * 4;
                    let [r, g, b] = colour_rgb(usize::from(index));
                    buf[offset] = b;
                    buf[offset + 1] = g;
                    buf[offset + 2] = r;
                }
            });
        })
        .expect("lock streaming texture");
}

// ---- The SDL platform -------------------------------------------------------

// Everything SDL owns for live play, in one struct, so the main loop is just
// pacer + poll_frame + Game::frame + present. Field order is drop order: the
// textures drop before the canvas (renderer), the subsystems and the Sdl
// handle drop last.
struct SdlPlatform {
    joystick: Option<Joystick>,
    joy_subsystem: Option<JoystickSubsystem>,
    joy: Joy,
    event_pump: EventPump,
    _audio_stream: AudioStreamWithCallback<SdlAudioCallback>,
    target: Texture,
    texture: Texture,
    canvas: WindowCanvas,
    multiply: i32,
    running: bool,
    _video: VideoSubsystem,
    _audio: AudioSubsystem,
    _sdl: Sdl,
}

impl SdlPlatform {
    fn new(flags: &DevFlags) -> Self {
        let sdl = sdl3::init().expect("SDL init");
        sdl3::hint::set("SDL_VIDEO_MINIMIZE_ON_FOCUS_LOSS", "0");

        let video = sdl.video().expect("SDL video subsystem");
        let mode = video.displays().expect("list displays")[0]
            .get_mode()
            .expect("desktop display mode");

        // The letterboxed viewport is recomputed every frame in present() from
        // the window's current drawable size: the multiply is the integer upscale
        // of the game texture into the target texture. Initialised from the
        // desktop mode; in `--windowed` mode the first present() recomputes it
        // from the actual window size before anything is drawn.
        let (_, multiply) = video_viewport(mode.w, mode.h);

        // SDL3 dropped SDL_WINDOW_FULLSCREEN_DESKTOP: plain fullscreen is
        // borderless at the desktop resolution, which is what we want.
        // `--windowed` instead opens a resizable window at an integer scale of
        // the full 272x208 screen (game area + border); the per-frame letterbox
        // in present() keeps the game at 4:3 inside whatever shape the window
        // manager gives the window, with the border colour filling the bars.
        let window = if flags.windowed {
            let (ww, wh) = windowed_size(mode.w, mode.h);
            video
                .window(
                    "Jet-Set Willy",
                    u32::try_from(ww).expect("window width fits u32"),
                    u32::try_from(wh).expect("window height fits u32"),
                )
                .position_centered()
                .resizable()
                .build()
                .expect("create window")
        } else {
            video
                .window("Jet-Set Willy", 0, 0)
                .position_centered()
                .fullscreen()
                .build()
                .expect("create window")
        };
        // SDL3 dropped the renderer flags: create_renderer picks an accelerated
        // vsync renderer by default where supported. Pacing is wall-clock (see
        // the main loop), so vsync is only for tear-free output, never timing.
        let canvas = sdl3::render::create_renderer(window, None).expect("create renderer");

        let texture_creator = canvas.texture_creator();
        let mut target = texture_creator
            .create_texture_target(
                PixelFormat::ARGB8888,
                u32::try_from(WIDTH * multiply).expect("texture width fits u32"),
                u32::try_from(HEIGHT * multiply).expect("texture height fits u32"),
            )
            .expect("create target texture");
        let mut texture = texture_creator
            .create_texture_streaming(PixelFormat::ARGB8888, WIDTH as u32, HEIGHT as u32)
            .expect("create streaming texture");
        // Two SDL3 behavior changes vs SDL2, restored explicitly here:
        // - alpha-format textures default to BLENDMODE_BLEND (SDL2: NONE), but
        //   present_frame leaves the alpha byte untouched (zero), so blending
        //   would erase the game image.
        // - new textures inherit the renderer's scale mode, which defaults to
        //   LINEAR in SDL3; the SDL_RENDER_SCALE_QUALITY hint the C original used
        //   is deprecated and ignored. NEAREST keeps the upscale pixel-crisp.
        target.set_blend_mode(BlendMode::None);
        texture.set_blend_mode(BlendMode::None);
        target.set_scale_mode(ScaleMode::Nearest);
        texture.set_scale_mode(ScaleMode::Nearest);

        sdl.mouse().show_cursor(false);

        // 22050 Hz stereo S16, pull-based via the AudioCallback above. SDL3
        // dropped the fixed sample-buffer size from the spec; the callback is
        // asked for whatever the stream needs.
        let audio = sdl.audio().expect("SDL audio subsystem");
        let spec = AudioSpec::new(Some(SAMPLERATE), Some(2), Some(AudioFormat::s16_sys()));
        let audio_stream = audio
            .open_playback_stream::<SdlAudioCallback, i16>(&spec, SdlAudioCallback::new())
            .expect("open audio stream");
        audio_stream.resume().expect("resume audio stream");

        let event_pump = sdl.event_pump().expect("SDL event pump");

        // Joystick: event state enabled, then open the first joystick if one
        // is already connected. Devices plugged in later arrive as
        // JoyDeviceAdded and are opened there.
        let (joystick, joy_subsystem) = match sdl.joystick() {
            Ok(joy) => {
                joy.set_joystick_events_enabled(true);
                let first = joy
                    .joysticks()
                    .ok()
                    .and_then(|ids| ids.first().copied())
                    .and_then(|id| joy.open(id).ok());
                (first, Some(joy))
            }
            Err(_) => (None, None),
        };

        Self {
            joystick,
            joy_subsystem,
            joy: Joy::new(),
            event_pump,
            _audio_stream: audio_stream,
            target,
            texture,
            canvas,
            multiply,
            running: true,
            _video: video,
            _audio: audio,
            _sdl: sdl,
        }
    }

    // Poll and map one SDL event to a game input: Some(key) per event
    // (Key::None when it is not game input), None when the queue is empty.
    // A quit event clears `running`; joystick events update `joy` and yield
    // their one-shot input.
    fn next_input(&mut self) -> Option<Key> {
        match self.event_pump.poll_event() {
            None => None,
            Some(SdlEvent::Quit { .. }) => {
                self.running = false;
                Some(Key::None)
            }
            Some(SdlEvent::KeyDown {
                keycode: Some(keycode),
                repeat: false,
                ..
            }) => {
                let sym = keycode_i32(keycode);
                // Swallow the window key and GUI chords before they become
                // game input (see swallow_keydown).
                let state = self.event_pump.keyboard_state();
                let gui_held = state.is_scancode_pressed(Scancode::LGui)
                    || state.is_scancode_pressed(Scancode::RGui);
                Some(if swallow_keydown(sym, gui_held) {
                    Key::None
                } else {
                    map_keycode(sym)
                })
            }
            Some(SdlEvent::JoyButtonDown { .. }) => {
                Some(self.apply_joy_event(JoyEvent::ButtonDown))
            }
            Some(SdlEvent::JoyButtonUp { .. }) => Some(self.apply_joy_event(JoyEvent::ButtonUp)),
            Some(SdlEvent::JoyAxisMotion {
                axis_idx: 0, value, ..
            }) => Some(self.apply_joy_event(JoyEvent::Axis0(value))),
            Some(SdlEvent::JoyDeviceAdded { which, .. }) => {
                self.open_joystick(which);
                Some(Key::None)
            }
            Some(_) => Some(Key::None),
        }
    }

    // Update the joystick state and return the one-shot input the event makes
    // (Key::Else for a button press, Key::None otherwise).
    fn apply_joy_event(&mut self, ev: JoyEvent) -> Key {
        let (state, input) = map_joy_event(self.joy, ev);
        self.joy = state;
        input
    }

    // Open a joystick if none is open yet (startup + hotplug).
    fn open_joystick(&mut self, id: JoystickId) {
        if self.joystick.is_some() {
            return;
        }
        if let Some(sub) = self.joy_subsystem.as_ref()
            && let Ok(j) = sub.open(id)
        {
            self.joystick = Some(j);
        }
    }
}

impl Platform for SdlPlatform {
    // Snapshot one frame's input: drain the whole event queue into one-shot
    // events, then read the held keys and joystick state. Reading held keys
    // after the drain means a key pressed this frame already counts as held.
    fn poll_frame(&mut self) -> FrameInput {
        let mut events = Vec::new();
        while let Some(key) = self.next_input() {
            events.push(key);
        }
        let state = self.event_pump.keyboard_state();
        let mut held = [false; 36];
        for (slot, &scancode) in SDL_SCANCODES.iter().enumerate() {
            held[slot] = state.is_scancode_pressed(scancode);
        }
        FrameInput::new(events, held, self.joy)
    }

    fn running(&self) -> bool {
        self.running
    }

    fn present(&mut self, video: &Video) {
        present_frame(video, &mut self.texture);

        // Re-letterbox for the window's current size. output_size is the
        // renderer's drawable size in pixels, so HiDPI scaling is handled;
        // fall back to the window's screen-coordinate size on error. In
        // fullscreen the size never changes; in `--windowed` mode a reshaped
        // window is re-fit every frame.
        let (win_w, win_h) = self
            .canvas
            .output_size()
            .unwrap_or_else(|_| self.canvas.window().size());
        let (fit, new_multiply) = video_viewport(
            i32::try_from(win_w).expect("window width < 2^31"),
            i32::try_from(win_h).expect("window height < 2^31"),
        );
        let Viewport {
            x: vx,
            y: vy,
            w: vw,
            h: vh,
        } = fit;
        if new_multiply != self.multiply {
            // The window crossed an integer-scale threshold: recreate the
            // upscale target at the new multiply (same SDL3 modes as in new()).
            self.multiply = new_multiply;
            let mut target = self
                .canvas
                .texture_creator()
                .create_texture_target(
                    PixelFormat::ARGB8888,
                    u32::try_from(WIDTH * self.multiply).expect("texture width fits u32"),
                    u32::try_from(HEIGHT * self.multiply).expect("texture height fits u32"),
                )
                .expect("create target texture");
            target.set_blend_mode(BlendMode::None);
            target.set_scale_mode(ScaleMode::Nearest);
            self.target = target;
        }

        let [r, g, b] = colour_rgb(video.border_index());
        self.canvas.set_draw_color(Color::RGB(r, g, b));
        self.canvas.clear();
        self.canvas
            .with_texture_canvas(&mut self.target, |c| {
                c.copy(&self.texture, None, None)
                    .expect("copy game texture to target");
            })
            .expect("render target support");
        if vw > 0 && vh > 0 {
            let viewport = Rect::new(
                vx,
                vy,
                u32::try_from(vw).expect("viewport width fits u32"),
                u32::try_from(vh).expect("viewport height fits u32"),
            );
            self.canvas
                .copy(&self.target, None, viewport)
                .expect("copy target to window");
        }
        self.canvas.present();
    }
}

// The window-manager ("Super"/GUI) keys. The game has no binding for them
// (map_keycode maps them to Key::Else).
fn is_gui_keycode(sym: i32) -> bool {
    sym == keycode_i32(Keycode::LGui) || sym == keycode_i32(Keycode::RGui)
}

// A keydown is swallowed when it is itself a GUI key, or when any GUI key is
// currently held (the chord case — e.g. Super+Tab reaching us because the WM
// let it through). Deliberate deviation from upstream, which lets every key
// reach the responder: there, any unrecognised input while paused calls
// Game_Pause(0) via Cheat_Disabled, so a stray Super press would unpause the
// game (and Super+Tab would toggle pause).
fn swallow_keydown(sym: i32, gui_held: bool) -> bool {
    gui_held || is_gui_keycode(sym)
}

// ---- Command-line dev flags -------------------------------------------------

// `jetsetrusty [--windowed] [--items N]` (`--replay` is handled separately in
// run() before SDL init). Parsed as a pure function so the flag combinations
// are unit-testable.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct DevFlags {
    // Open a resizable window instead of fullscreen; the game is letterboxed
    // to 4:3 inside whatever size the window manager gives the window.
    pub(crate) windowed: bool,
    // `--items N`: debug override for the remaining-item count at game start
    // (None = unset).
    pub(crate) items: Option<i32>,
}

pub(crate) fn parse_flags(args: &[String]) -> DevFlags {
    let mut flags = DevFlags::default();
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        if arg == "--windowed" {
            flags.windowed = true;
        } else if arg == "--items" {
            // A missing or unparseable value still consumes the slot.
            if let Some(v) = args.next().and_then(|s| s.parse::<i32>().ok()) {
                flags.items = Some(v);
            }
        }
    }
    flags
}

// ---- Entry point ------------------------------------------------------------

// Wall-clock pacer arithmetic as pure functions, so unit tests can pin the
// cadence and the no-catch-up behavior (see the main loop in run()). Both
// work on the "milliseconds * TICKRATE" scale: frame_time > now * TICKRATE
// means a frame is still owed.
fn pacer_should_wait(frame_time: u64, now_ms: u64) -> bool {
    frame_time > now_ms * TICKRATE as u64
}

// Schedule the next frame 1000 (ms*TICKRATE) after now. Restarting from the
// current wall clock — rather than accumulating like the C original's
// System_StartFrame — drops any backlog after a stall.
fn next_frame_time(now_ms: u64) -> u64 {
    now_ms * TICKRATE as u64 + 1000
}

pub(crate) fn run() -> ExitCode {
    // `jetsetrusty --replay <script>`: headless, deterministic run for the
    // regression tests (see replay.rs). No SDL is initialised.
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--replay") {
        return crate::replay::main(&args[2..]);
    }
    let flags = parse_flags(&args[1..]);
    if let Some(v) = flags.items {
        eprintln!("jetsetrusty: --items {v} (remaining-item count overridden at game start)");
    }

    let mut platform = SdlPlatform::new(&flags);

    // Seed from the wall clock, like the C original's srand(time(NULL)).
    // srand truncates time_t to unsigned int: keep the low 32 bits exactly.
    // Game::new seeds the world's generator with it.
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let mut game = Game::new(
        u32::try_from(now & 0xffff_ffff).expect("masked to 32 bits"),
        env!("BUILD"),
        flags.items.unwrap_or(-1),
    );

    audio_init();

    let mut timer_frame = Timer::default();
    let mut timer_flash = Timer::default();
    // One game tick per loop iteration; the loop itself is throttled to
    // TICKRATE iterations/second by the wall-clock pacer below. The renderer
    // still requests vsync for tear-free output, but vsync must not be relied
    // on for pacing: several drivers and compositors silently ignore it, which
    // lets the loop spin unthrottled and the game run many times too fast.
    timer_set(&mut timer_frame, TICKRATE, TICKRATE);
    timer_set(&mut timer_flash, 25, TICKRATE * 8);

    // Main loop. Wall-clock pacer: frame_time is set to now+1000 per rendered
    // frame, while now * TICKRATE puts the millisecond clock on the same
    // scale, so the loop runs one iteration per 1000/TICKRATE ms (60 Hz).
    // Restarting frame_time from the current wall clock - rather than
    // accumulating like the C original's System_StartFrame - drops any
    // backlog after a stall: the game resumes at 60 Hz instead of bursting
    // at full speed. Deliberate deviation from the C original.
    let mut frame_time: u64 = 0;
    while platform.running() && !game.quit_requested {
        while pacer_should_wait(frame_time, sdl3::timer::ticks()) {
            sdl3::timer::delay(1);
        }
        frame_time = next_frame_time(sdl3::timer::ticks());

        let frame = timer_update(&mut timer_frame);

        for _ in 0..frame {
            let input = platform.poll_frame();
            game.frame(&mut timer_flash, input);
        }

        platform.present(&game.video);
    }

    // Teardown runs via Drop when the platform (and with it the game) goes
    // out of scope.
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::SDL_KEYS;
    use sdl3::keyboard::Keycode as Kc;

    // Pin the SDL-keycode -> game-input contract that live play and replay
    // share through map_keycode. Written against named Keycode constants, so
    // the assertions keep the same meaning across an SDL2 -> SDL3 migration:
    // the same physical key must produce the same game input.
    #[test]
    fn map_keycode_pins_special_keys() {
        assert_eq!(map_keycode(keycode_i32(Kc::Return)), Key::Enter);
        assert_eq!(map_keycode(keycode_i32(Kc::Escape)), Key::Escape);
        assert_eq!(map_keycode(keycode_i32(Kc::Pause)), Key::Pause);
        assert_eq!(map_keycode(keycode_i32(Kc::Tab)), Key::Pause);
        assert_eq!(map_keycode(keycode_i32(Kc::LAlt)), Key::Mute);
        assert_eq!(map_keycode(keycode_i32(Kc::RAlt)), Key::Mute);
    }

    #[test]
    fn map_keycode_pins_digits() {
        let base = keycode_i32(Kc::_1);
        for (i, expected) in [Key::K1, Key::K2, Key::K3, Key::K4].iter().enumerate() {
            assert_eq!(
                map_keycode(base + i32::try_from(i).expect("digit index fits i32")),
                *expected,
                "digit {i}"
            );
        }
        for kc in [Kc::_0, Kc::_5, Kc::_6, Kc::_7, Kc::_8, Kc::_9] {
            assert_eq!(map_keycode(keycode_i32(kc)), Key::Else);
        }
    }

    #[test]
    fn map_keycode_pins_letters() {
        // Only e i p r t w y produce letter inputs; every other letter is
        // Key::Else.
        let mapped = [4, 8, 15, 17, 19, 22, 24]; // e i p r t w y
        for offset in 0..26 {
            let sym = keycode_i32(Kc::A) + offset;
            let expected = if mapped.contains(&offset) {
                Key::from_letter(b'a' + u8::try_from(offset).expect("letter offset 0..25"))
            } else {
                Key::Else
            };
            assert_eq!(map_keycode(sym), expected, "letter offset {offset}");
        }
    }

    #[test]
    fn map_keycode_pins_movement_keys_to_else() {
        // Held movement keys are polled via FrameInput::is_held, not one-shot input.
        for kc in [Kc::Left, Kc::Right, Kc::Space, Kc::LShift, Kc::RShift] {
            assert_eq!(map_keycode(keycode_i32(kc)), Key::Else);
        }
    }

    // SDL_KEYS must stay coherent with map_keycode for the inputs that
    // is_held polls: Return maps to Enter and digits 1-4 to K1-K4.
    #[test]
    fn sdl_keys_table_matches_map_keycode() {
        assert_eq!(SDL_KEYS.len(), 36);
        for k in [Key::Enter, Key::K1, Key::K2, Key::K3, Key::K4] {
            assert_eq!(map_keycode(SDL_KEYS[k as usize]), k);
        }
    }

    // The window-manager key and any chord containing it must never reach the
    // game: upstream's Cheat_Disabled unpauses on any unrecognised input, so a
    // leaked Super press (or Super+Tab, which maps to Key::Pause) would
    // otherwise pause/unpause the game from under the WM.
    // The joystick event mapping (upstream 69070b9), pinned as pure logic:
    // axis 0 beyond +/-255 is left/right with a deadzone, any button is fire
    // plus a one-shot Key::Else input, and everything else emits no input.
    #[test]
    fn joy_axis_threshold_is_pinned() {
        let s = Joy::default();
        assert_eq!(
            map_joy_event(s, JoyEvent::Axis0(-256)),
            (
                Joy {
                    left: true,
                    right: false,
                    fire: false
                },
                Key::None
            )
        );
        assert_eq!(
            map_joy_event(s, JoyEvent::Axis0(-255)),
            (
                Joy {
                    left: false,
                    right: false,
                    fire: false
                },
                Key::None
            )
        );
        assert_eq!(
            map_joy_event(s, JoyEvent::Axis0(0)),
            (
                Joy {
                    left: false,
                    right: false,
                    fire: false
                },
                Key::None
            )
        );
        assert_eq!(
            map_joy_event(s, JoyEvent::Axis0(255)),
            (
                Joy {
                    left: false,
                    right: false,
                    fire: false
                },
                Key::None
            )
        );
        assert_eq!(
            map_joy_event(s, JoyEvent::Axis0(256)),
            (
                Joy {
                    left: false,
                    right: true,
                    fire: false
                },
                Key::None
            )
        );
        assert_eq!(
            map_joy_event(s, JoyEvent::Axis0(i16::MIN)),
            (
                Joy {
                    left: true,
                    right: false,
                    fire: false
                },
                Key::None
            )
        );
        assert_eq!(
            map_joy_event(s, JoyEvent::Axis0(i16::MAX)),
            (
                Joy {
                    left: false,
                    right: true,
                    fire: false
                },
                Key::None
            )
        );
    }

    #[test]
    fn joy_buttons_and_axis_preserve_the_other_channels() {
        // button down: fire=true and a one-shot Key::Else input, left/right kept
        assert_eq!(
            map_joy_event(
                Joy {
                    left: true,
                    right: false,
                    fire: false
                },
                JoyEvent::ButtonDown
            ),
            (
                Joy {
                    left: true,
                    right: false,
                    fire: true
                },
                Key::Else
            )
        );
        // button up: fire=false, no one-shot input, left/right kept
        assert_eq!(
            map_joy_event(
                Joy {
                    left: false,
                    right: true,
                    fire: true
                },
                JoyEvent::ButtonUp
            ),
            (
                Joy {
                    left: false,
                    right: true,
                    fire: false
                },
                Key::None
            )
        );
        // axis motion: fire preserved, no one-shot input
        assert_eq!(
            map_joy_event(
                Joy {
                    left: false,
                    right: false,
                    fire: true
                },
                JoyEvent::Axis0(300)
            ),
            (
                Joy {
                    left: false,
                    right: true,
                    fire: true
                },
                Key::None
            )
        );
    }

    #[test]
    fn gui_keycodes_and_chords_are_swallowed() {
        let lgui = keycode_i32(Kc::LGui);
        let rgui = keycode_i32(Kc::RGui);
        assert!(is_gui_keycode(lgui));
        assert!(is_gui_keycode(rgui));
        assert!(!is_gui_keycode(keycode_i32(Kc::A)));
        assert!(!is_gui_keycode(keycode_i32(Kc::Tab)));
        // A bare window key is swallowed even with no other GUI key held...
        assert!(swallow_keydown(lgui, false));
        assert!(swallow_keydown(rgui, false));
        // ...and any key is swallowed while a GUI key is held (chords).
        assert!(swallow_keydown(keycode_i32(Kc::Tab), true));
        assert!(swallow_keydown(keycode_i32(Kc::Escape), true));
        assert!(swallow_keydown(keycode_i32(Kc::A), true));
        // Normal keys pass through when no GUI key is held.
        assert!(!swallow_keydown(keycode_i32(Kc::Tab), false));
        assert!(!swallow_keydown(keycode_i32(Kc::A), false));
        assert!(!swallow_keydown(keycode_i32(Kc::Return), false));
    }

    #[test]
    fn parse_flags_handles_windowed_and_items() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(parse_flags(&a(&[])), DevFlags::default());
        assert_eq!(
            parse_flags(&a(&["--windowed"])),
            DevFlags {
                windowed: true,
                items: None
            }
        );
        assert_eq!(
            parse_flags(&a(&["--items", "7", "--windowed"])),
            DevFlags {
                windowed: true,
                items: Some(7)
            }
        );
        assert_eq!(
            parse_flags(&a(&["--windowed", "--items", "-3"])),
            DevFlags {
                windowed: true,
                items: Some(-3)
            }
        );
        // Unknown flags are ignored; a missing or invalid --items value is
        // consumed without setting items (same as the old inline loop).
        assert_eq!(
            parse_flags(&a(&["--bogus", "--items"])),
            DevFlags {
                windowed: false,
                items: None
            }
        );
        assert_eq!(
            parse_flags(&a(&["--items", "x", "--windowed"])),
            DevFlags {
                windowed: true,
                items: None
            }
        );
        // Repeated --items: the last one wins (the old loop overwrote too).
        assert_eq!(
            parse_flags(&a(&["--items", "1", "--items", "2"])),
            DevFlags {
                windowed: false,
                items: Some(2)
            }
        );
    }

    #[test]
    fn pacer_runs_at_60hz() {
        let t0 = 1000u64;
        let ft = next_frame_time(t0); // frame scheduled at t0
        assert!(pacer_should_wait(ft, t0)); // just ran: owed until 1000/60 ms pass
        assert!(pacer_should_wait(ft, t0 + 16)); // 16 ms < 16.67 ms
        assert!(!pacer_should_wait(ft, t0 + 17)); // 17 ms > 16.67 ms: next frame fires
        assert_eq!(next_frame_time(t0 + 17), (t0 + 17) * TICKRATE as u64 + 1000);
    }

    #[test]
    fn pacer_drops_backlog_after_a_stall() {
        // The C original's System_StartFrame accumulates `time += 1000` and
        // fast-forwards to catch up after a stall. We deliberately restart
        // from the wall clock instead: after a long stall exactly one frame
        // runs, and the next frame is scheduled from the new now, never from
        // the backlog.
        let t0 = 1000u64;
        let ft = next_frame_time(t0);
        let stalled = t0 + 5000; // e.g. window unfocused for 5 s
        assert!(!pacer_should_wait(ft, stalled)); // no burst of catch-up frames
        assert_eq!(next_frame_time(stalled), stalled * TICKRATE as u64 + 1000);
    }
}
