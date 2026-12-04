# JetSetRusty

*Some rando on the internet ported fawtytoo's C version of JetSetWilly into
Rust. This is that port.*

A Rust port of **Jet Set Willy**, the 1984 ZX Spectrum game by Matthew Smith
(Software Projects). It is ported from
[fawtytoo/JetSetWilly](https://github.com/fawtytoo/JetSetWilly), Steve Clark's
C/SDL2 reimplementation. The game is now 100% Rust, with no C compiled, and
gameplay is meant to be identical to the C version.

The reference implementation in C lives in the
[reference/c-original/](reference/c-original/) directory, synced to upstream
fawtytoo/JetSetWilly @ `783d7c1` (the Rust port tracks that snapshot; see
"Upstream parity" in [AGENTS.md](AGENTS.md)).

**Note** the zlib [`LICENCE`](LICENCE) (clause 2) requires altered versions to
be *plainly marked as such*. So, this is a **modified port**, not the original
software (see *Licence* below), although the C original in included for
reference (in a directory by that very name).

You can see the original README.md [here](reference/c-original/README.md)

![JetSet Willy loading screen](images/JetSetWilly.gif)

## What carries over from the C version

These are all features of fawtytoo's version, preserved in the port:

- **Gameplay identical to the original**, minus a few original bugs that were
  fixed, such as landing at the end of a jump into a solid wall.
- **Per-pixel colouring**, so there is no colour clash, with a 16-colour palette.
- Two replacement character-set fonts, one small and one large.
- **Polyphonic** title and in-game music, plus approximate original sound
  effects with **stereo panning**. All sound comes from a square-wave synth
  for that retro "beepy" sound.

## Known Differences

So far we have deviated a touch from the C original. Due to how timing was
calculated, if you tabbed away from JSW while playing and then came back, it
would run fast for a bit. This seems undesireable so we changed it. (Actually in
the latest upstream original, syncing is now done as per 90b5421 "Rely on VSYNC
alone" which is fast all the time on my laptop, so I don't think we want to copy
that.)

Also, the 1984 original has this nice room called \[ that we can't get to. I
haven't decided what to do about that yet, but it really should be reachable.

## Deliberate Differences

So, now that we're fully ported from C to Rust, and I'm not going to make
changes that would be merged back into fawtytoo's upstream original, I used a
GitHub feature to remove this repo from the fork map. It's now kinda its own
thing. Why not add some flags to play around with the implementation?

### --items N

In order to test the victory sequence, you can start up JSW and tell it that you
only need to find N items (where a sensible N might be 1 for example) like so:

```sh
cargo run -- --items 1
```

NOTE: JSW has 82 items, so this really is a faster way to test the victory
sequence than to play your way through the whole game. Possibly we should have
an infinite lives cheat, but that doesn't work well because Willy so often gets
stuck in a death loop.

### --windowed

If you'd like to play JSW in a window instead of fullscreen, use this flag
```sh
cargo run -- --windowed
```

### Super (GUI) Key Exempted from Unpausing

If you are in fullscreen mode and you pause the game with <TAB> and then you try
to jump to another window or workspace using the Super/GUI key, you don't want
that key unpausing your paused game, so we're exempting GUI operations from
unpausing.

![JetSet Willy title screen](images/JetSetWilly-Title.gif)

## Controls

| Key | Action |
|-----|--------|
| ← / → | Walk |
| Space | Jump |
| Tab or Pause | Pause |
| Alt | Music on/off |
| Esc | Quit to title |

A joystick/gamepad also works (as in the C original): stick left/right walks,
any button jumps or starts the game from the title screen.

### Cheat mode

Type the cheat code just like in the original. Once it's active, hold a level
key and press Enter: `1`–`0` select levels 1–10, `A`–`T` select levels 11–30,
and holding Shift moves those to 31–60. See [`ROOMS.md`](ROOMS.md) for the
full room list.

The cheat mode is persistent once enabled, so if you die (as likely you will...)
you can start again in The Bathroom and transport again wherever. You can tell
it's enabled because a white and blue Maria shows up in the game status display.

### Copy protection

The original shipped with a "code card" you had to consult after loading. To
skip entering codes, press any key during the "JetSet Willy Loading" sequence.

![JetSet Willy codes](images/JetSetWilly-Codes.gif)

## Building

You need a Rust toolchain (edition 2024), a C compiler, and cmake. SDL3 is
built from source by the `sdl3` crate and linked statically, so no system SDL
package is required:

```sh
sudo apt install build-essential cmake   # Debian/Ubuntu
cargo run --release    # the first build compiles SDL3 itself; takes a few minutes
```

Only Linux is tested at the moment.

Fresh clones need `git config core.hooksPath .githooks` once to enable the
repo's hooks — `pre-commit` runs `cargo build` and blocks the commit if the
build fails.

![JetSet Willy level 1](images/JetSetWilly-Level1.png)

## Development

Originally this project began as a fun way to revisit C and get some porting
experience into Rust. Quickly this got tedious, because there were so very many
functions and the "strangler fig" pattern is a bit of "busy work". So I started
using LLMs to translate one function at a time, which of course I'd have to
tinker with and "push back on" and all the rest of it. Eventually the LLMs got
good enough to do more than one function at a time; then they could do a whole
file at the time. Etc. But I still think they're kind of spinning and not
necessarily accomplishing anything of value.

At this point, I think that while LLMs did speed up the porting initially, they
made a mess of the codebase, especially once the porting part was complete, so
now I'm cleaning it up manually. I'm sorry about that. It was a learning
experience. You don't necessarily have to go one function at a time, but...

What I was doing, which is maybe interesting, was using git workspaces:

Suppose I'm experimenting with two different harnesses, Pi and Vibe:
- Set up three git workspaces (from a clean main branch):
  - ```sh
    git switch -c human
    git worktree add ../JetSetRusty-pi -b pi main
    git worktree add ../JetSetRusty-vibe -b vibe main
    ```

This way you get three separate directories for the agents (and the human!) to
work in without stepping on each other's toes:
  * ~/<dir>/JetSetRusty        human
  * ~/<dir>/JetSetRusty-pi     pi
  * ~/<dir>/JetSetRusty-vibe   vibe

Then you can look at the different changes from the agents like so:
```sh
git diff main...pi
git diff main...vibe
```

You can pull in change from the LLM branches:
```sh
git merge pi
git merge vibe
```

And so on... and all the rest of it.

However, I think I went way overboard with the LLM business and now have to do
quite a lot of cleaning.

## The original C

The C implementation this was ported from is kept, buildable, in
[`reference/c-original/`](reference/c-original/). It includes upstream's
original [README](reference/c-original/README.md), and
[`PROVENANCE.md`](reference/c-original/PROVENANCE.md) explains where it came
from. Cargo does not compile it.

## Licence

zlib licence; see [`LICENCE`](LICENCE). Copyright © 2021–2026 Steve Clark and ©
1984 Matthew Smith (Software Projects). In keeping with the licence, this is an
**altered version**: a Rust port with additional changes, not the original
software.
