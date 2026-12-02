# Scripts!

When porting a project with a bit of data that's been hardcoded, sometimes you
want scripts to translate that data for you from one language's representation
into another's. Asking an LLM to deal with data directly tends not to end well,
but asking it to write a script to deal with the data can work, or so I have
found.

In any event, this directory contains scripts that were used for porting from C
to Rust. But, perhaps more interestingly, in order to make the code readable,
we're using a DSL to represent JSW levels instead of just one long row of 512
ints, which comes from 32 columns x 16 rows. Each character grid is 8x8--which
is a typical programming convention on the Spectrum because of the attribute
bytes, see [../docs/README.md](../docs/README.md) for more details--so the game
screen is 256 x 128 pixels, out of a 32x16-cell screen.

So, to convert the levels from [../src/levels.rs](../src/levels.rs) we've got a
script, and you can run it like so:

```sh
# Check which rooms can be converted
python3 scripts/convert_level_dsl.py --scan

# Preview the DSL for one room without modifying files
python3 scripts/convert_level_dsl.py 28

# Convert that room in place in src/levels.rs
python3 scripts/convert_level_dsl.py --write 28

# Format and verify that behavior is unchanged
cargo fmt
cargo test
```

Or if you want to do all of them at once (maybe not the safest thing to do but
it's easy enough to reset if anything goes awry) here's how:

```sh
# Skip rooms 33 and 34 which have already been converted to prove the DSL works
for level in {0..32} {35..59}; do
    python3 scripts/convert_level_dsl.py --write "$level" || break
done

cargo fmt
cargo test
```

[ed: LLM-generated docs below]

## scripts/

One-off generators/transcribers used to produce committed artifacts in `src/`
and `tests/`. None are invoked by CI, `build.rs`, or the test suite; the
committed output is what the build and tests use. The robot transcribers are
kept for provenance and expect the initial port's as-transcribed
`src/robots.c`, not the current upstream C tables. Where a runnable script is
deterministic, re-running it must reproduce the committed file byte-for-byte.


| Script | Used for | Commit |
|---|---|---|
| `convert_levels.py` | First hop of the level-data provenance chain: transcribed `levelData[60]` from `reference/c-original/src/levels.c` into the flattened `LevelData` literals in `src/levels.rs`. Usage: `python3 convert_levels.py levels.c > level_data.rs`. | initial port |
| `convert_level_dsl.py` | Second hop: converts one flattened room literal to a `level!` DSL block. `python3 scripts/convert_level_dsl.py --scan` reports all 60 rooms' readiness, `<level>` prints the block, `--write <level>` splices it in. Verifies in layers: shape-asserts the literal, re-parses its own emitted block and diffs it field-by-field, cross-checks every field against the C original (asserting the Rust padding is exactly C's zero-fill), and after `--write` re-reads the file to confirm. Used for The Bathroom. | `7df1205`, `8eada91` |
| `convert_top_landing.py` | The one-off that actually converted room 34 (Top Landing) to the DSL. Kept for the record: its output for room 34 is byte-identical to `convert_level_dsl.py 34`, so the general tool is the one to use for the remaining rooms. | `0de7e6b` |
| `gen_robotgfx.py` | Transcribed `robotGfx[45][8][16]` from the initial port's as-transcribed `src/robots.c` into the `ROBOT_GFX` static in `src/robots.rs`, padding C's implicit trailing zero frames; re-parses its own output and asserts every C-provided frame survived byte-for-byte. Kept for provenance. | `048afb7` |
| `gen_robotstart.py` | Transcribed `robotStart[][8]` from the initial port's as-transcribed `src/robots.c` into `ROBOT_START` in `src/robots.rs` (depth-aware split, since fields contain commas inside `POS(...)`/`robotGfx[...]`), with the same re-parse-and-verify step. Kept for provenance. | `048afb7` |
| `gen_sweep.py` | Generated `tests/scenarios/sweep-NN.txt` (one seeded fuzz replay per room, 0–59) that the golden test suite runs. Fixed seed, so re-running is byte-identical. | `e1865a4` |

### Level-data provenance chain

`levels.c` (C original) → `convert_levels.py` → flattened literals in
`src/levels.rs` → `convert_level_dsl.py` → `level!` DSL blocks. Each hop
verifies against its input, and the golden replay tests (`cargo test`) pin
the final behavior: converting a room must leave every golden hash
unchanged (e.g. `sweep-34` covers Top Landing).
