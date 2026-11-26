// Typed screen state machine — the replacement for the C-era fn-pointer
// dispatcher (the EVENT globals). The whole dispatch state is one Copy
// `Dispatch` owned by `Game` (game.dispatch): main-thread only (the SDL
// audio callback never touches it), and `Screen` is Copy, so each `run_*`
// reads a fresh copy of the screen and writes go through the two methods.
//
// Timing contract (pinned by the tests below and by the golden replays):
// `pending` is consumed once, at the top of a frame (game_frame's step 1);
// `screen` writes are visible to the next handler read, which may be later
// in the same frame — a write made from a responder is seen by the same
// frame's ticker/drawer, while a queued pending only fires on the next frame.

use crate::common::Key;
use crate::game::Game;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LoaderPhase {
    /// drawer1 runs once, then Bar
    Enter,
    /// drawer2 draws the loading bar until the loader music stops, then Ready
    Bar,
    /// responder, ticker and drawer3 installed
    Ready,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TitlePhase {
    /// do_title_init runs once (draws the screen), then Scroll
    Init,
    Scroll,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GamePhase {
    /// game_init_room runs once as the ticker, then Play (or PausedDrawOnce
    /// when paused)
    Init,
    Play,
    /// uncheated pause: pause ticker and drawer
    Pause,
    /// cheated pause (or after PausedDrawOnce has fired): no ticker, no drawer
    PauseCheat,
    /// game_init_room ran while paused: the game drawer runs once, then
    /// PauseCheat
    PausedDrawOnce,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DiePhase {
    /// die_init runs once, then Anim
    Init,
    Anim,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GameOverPhase {
    /// gameover_init runs once, then Run
    Init,
    Run,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Screen {
    Loader(LoaderPhase),
    Codes,
    Title(TitlePhase),
    Game(GamePhase),
    Die(DiePhase),
    GameOver(GameOverPhase),
}

/// A one-shot command queued for the start of the next frame — the old
/// ACTION slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pending {
    /// Install the screen at its initial phase and run its enter work.
    Enter(Screen),
    /// Title's game_start: reset the game, then install Game(Init).
    StartGame,
    /// game_init_room one-shot (cheat level select).
    ReinitRoom,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Dispatch {
    pub(crate) screen: Screen,
    pub(crate) pending: Option<Pending>,
}

impl Dispatch {
    /// The initial dispatch state: the loader screen with its enter queued
    /// (that pending is what boots the game).
    pub(crate) fn new() -> Self {
        Self {
            screen: Screen::Loader(LoaderPhase::Enter),
            pending: Some(Pending::Enter(Screen::Loader(LoaderPhase::Enter))),
        }
    }

    /// Queue a one-shot command for the start of the next frame (the C-era
    /// ACTION slot).
    pub(crate) fn queue_pending(&mut self, p: Pending) {
        self.pending = Some(p);
    }

    /// Install a screen/phase now; visible to the next handler read, which may
    /// be later in the same frame (the C-era TICKER/DRAWER/RESPONDER writes).
    pub(crate) fn set_screen(&mut self, s: Screen) {
        self.screen = s;
    }
}

/// Consume and run the queued pending command, if any (game_frame step 1).
pub(crate) fn run_pending(game: &mut Game) {
    let p = game.dispatch.pending.take();
    let Some(p) = p else { return };
    match p {
        Pending::Enter(s) => {
            game.dispatch.set_screen(s);
            if let Screen::Codes = s {
                crate::codes::codes_enter(game);
            }
        }
        Pending::StartGame => crate::title::game_start(game),
        Pending::ReinitRoom => {
            let mut miner = crate::game::GAME_STATE
                .miner
                .lock()
                .expect("GAME_STATE.miner lock poisoned");
            crate::game::game_init_room(game, &mut miner);
        }
    }
}

/// Run the current screen's responder (game_frame step 2, once per input
/// key). The key is passed in, not stored: no ticker or drawer reads it.
pub(crate) fn run_responder(game: &mut Game, key: Key) {
    let screen = game.dispatch.screen;
    match screen {
        Screen::Loader(LoaderPhase::Ready) => crate::loader::do_loader_responder(game),
        Screen::Codes => crate::codes::do_codes_responder(game, key),
        Screen::Title(_) => crate::title::do_title_responder(game, key),
        Screen::Game(_) => crate::game::do_game_responder(game, key),
        Screen::Loader(LoaderPhase::Enter | LoaderPhase::Bar)
        | Screen::Die(_)
        | Screen::GameOver(_) => {}
    }
}

/// Run the current screen's ticker (game_frame step 4).
pub(crate) fn run_ticker(game: &mut Game) {
    let screen = game.dispatch.screen;
    match screen {
        Screen::Loader(LoaderPhase::Ready) => crate::loader::do_loader_ticker(game),
        Screen::Codes => crate::codes::do_codes_ticker(),
        Screen::Title(TitlePhase::Init) => crate::title::do_title_init(game),
        Screen::Title(TitlePhase::Scroll) => crate::title::do_title_ticker(game),
        Screen::Game(GamePhase::Init) => {
            let mut miner = crate::game::GAME_STATE
                .miner
                .lock()
                .expect("GAME_STATE.miner lock poisoned");
            crate::game::game_init_room(game, &mut miner);
        }
        Screen::Game(GamePhase::Play) => crate::game::do_game_ticker(game),
        Screen::Game(GamePhase::Pause) => crate::game::do_pause_ticker(),
        Screen::Die(DiePhase::Init) => crate::die::die_init(game),
        Screen::Die(DiePhase::Anim) => crate::die::die_ticker(game),
        Screen::GameOver(GameOverPhase::Init) => crate::gameover::gameover_init(game),
        Screen::GameOver(GameOverPhase::Run) => crate::gameover::gameover_ticker(game),
        Screen::Loader(LoaderPhase::Enter | LoaderPhase::Bar)
        | Screen::Game(GamePhase::PauseCheat | GamePhase::PausedDrawOnce) => {}
    }
}

/// Run the current screen's drawer (game_frame step 5).
pub(crate) fn run_drawer(game: &mut Game) {
    let screen = game.dispatch.screen;
    match screen {
        Screen::Loader(LoaderPhase::Enter) => crate::loader::do_loader_drawer1(game),
        Screen::Loader(LoaderPhase::Bar) => crate::loader::do_loader_drawer2(game),
        Screen::Loader(LoaderPhase::Ready) => crate::loader::do_loader_drawer3(),
        Screen::Codes => crate::codes::do_codes_drawer(),
        Screen::Title(_) => crate::title::do_title_drawer(),
        Screen::Game(GamePhase::Init | GamePhase::Play) => crate::game::do_game_drawer(game),
        Screen::Game(GamePhase::Pause) => crate::game::do_pause_drawer(),
        Screen::Game(GamePhase::PausedDrawOnce) => crate::game::do_draw_once(game),
        Screen::Die(_) => crate::die::die_drawer(),
        Screen::GameOver(_) => crate::gameover::gameover_drawer(),
        Screen::Game(GamePhase::PauseCheat) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Each test builds its own Game, so every test starts from the same
    // initial dispatch state (the queued loader enter).

    #[test]
    fn initial_state_queues_the_loader_enter() {
        let game = Game::new(0);
        assert_eq!(
            game.dispatch.pending,
            Some(Pending::Enter(Screen::Loader(LoaderPhase::Enter)))
        );
        assert_eq!(game.dispatch.screen, Screen::Loader(LoaderPhase::Enter));
    }

    #[test]
    fn pending_is_consumed_once_at_run_pending() {
        let mut game = Game::new(0);
        game.dispatch.screen = Screen::Codes;
        game.dispatch.pending = None;
        game.dispatch
            .queue_pending(Pending::Enter(Screen::Die(DiePhase::Init)));
        // Queued, but not yet visible as the screen: pending fires at the
        // next frame's step 1, not at queue time.
        assert_eq!(game.dispatch.screen, Screen::Codes);
        run_pending(&mut game);
        assert_eq!(game.dispatch.screen, Screen::Die(DiePhase::Init));
        assert_eq!(game.dispatch.pending, None);
        // Consumed: a second run_pending does not re-fire the enter.
        run_pending(&mut game);
        assert_eq!(game.dispatch.screen, Screen::Die(DiePhase::Init));
        assert_eq!(game.dispatch.pending, None);
    }

    #[test]
    fn set_screen_is_visible_to_the_next_handler_read_in_the_same_frame() {
        let mut game = Game::new(0);
        game.dispatch.screen = Screen::Game(GamePhase::Play);
        game.dispatch.pending = None;
        // A responder-phase write (game_pause does this) must be seen by the
        // same frame's ticker/drawer reads: each run_* reads a fresh copy of
        // the screen at its entry.
        game.dispatch.set_screen(Screen::Game(GamePhase::Pause));
        assert_eq!(game.dispatch.screen, Screen::Game(GamePhase::Pause));
    }

    #[test]
    fn paused_draw_once_drawer_fires_once_then_clears_to_pause_cheat() {
        // The draw body writes the shared video buffer, which parallel test
        // threads may also be drawing into — clear the frame flag so
        // do_game_drawer early-returns and this test isolates just the
        // once-gate (the real draw path is covered by the pause-level
        // golden scenario).
        crate::game::GAME_STATE
            .frame
            .store(false, std::sync::atomic::Ordering::Relaxed);
        let mut game = Game::new(0);
        game.dispatch.screen = Screen::Game(GamePhase::PausedDrawOnce);
        game.dispatch.pending = None;
        run_drawer(&mut game);
        assert_eq!(game.dispatch.screen, Screen::Game(GamePhase::PauseCheat));
        // The one-shot is consumed: the next drawer read is a no-op phase.
        run_drawer(&mut game);
        assert_eq!(game.dispatch.screen, Screen::Game(GamePhase::PauseCheat));
    }
}
