# Jet Set Willy Room List with Transport Codes

copied and updated for this codebase from

[https://skoolkit.ca/disassemblies/jet_set_willy/tables/rooms.html](https://skoolkit.ca/disassemblies/jet_set_willy/tables/rooms.html)

To transport around the maison (careful where you land):

* Go to the floor of First Landing, type `writetyper`, and a half-blue Maria
will show up to indicate that transportation mode has been activated.

* After that, press the teleport code and enter (at the same time, two keys or
possibly three if you're using shift), and you will transport.

* Once activated, half-blue Maria will be with you until you exit the game, so
you don't have to keep running to the first landing every time you want to test
something.

## Numbering (verified against the code)

The `No.` column is the **0-based level index used everywhere in this
codebase**: the `// Level N:` comments and room `title`s in
[src/levels.rs](/src/levels.rs), `Game.level` (a `RoomId` since `900257f`), the replay `set level N`
directive, and the `sweep-NN` scenarios. All 60 numbered rows below were
checked against `src/levels.rs` and match its room order and titles exactly.

The upstream skoolkit table this was copied from numbers rooms differently;
that is what the old "a bit off-by-one in the beginning" caveat here referred
to. It does **not** apply to this table, so the caveat is gone.

Two things to know when reading it:

* The unnumbered `[` row between 46 and 47 is inherited from that source and
  is **not a room**: `levels.rs` goes straight from 46 (Tree Root) to 47
  (Nomen Luni). Skip it when counting.
* Room 22's in-game title is drawn as two columns ("To the Kitchens" / "Main
  Stairway"); the table's "To the Kitchens / Main Stairway" is the same room.

Worked examples, as the tests actually use them:

| Index | Room | Constant | Used by |
|:---:|:---|:---|:---|
| 18 | On the Roof | `ONTHEROOF` | `tests/scenarios/rope.txt` (`set level 18`) |
| 28 | First Landing | `FIRSTLANDING` | `cheat.txt`, `death.txt`, `harm.txt`, `pause-level.txt`; the only room where `writetyper` activates |
| 33 | The Bathroom | `THEBATHROOM` | the game's start room (`src/title.rs` stores it on a new game), so `conveyors.txt` needs no `set level`; `cheat.txt` uses it as the wrong-room case |

The constants live in `src/game.rs`.

| No. | Name                             | Teleport |
|:---:|:---------------------------------|:--------:|
|  0  | The Off Licence                  |    1     |
|  1  | The Bridge                       |    2     |
|  2  | Under the MegaTree               |    3     |
|  3  | At the Foot of the MegaTree      |    4     |
|  4  | The Drive                        |    5     |
|  5  | The Security Guard               |    6     |
|  6  | Entrance to Hades                |    7     |
|  7  | Cuckoo's Nest                    |    8     |
|  8  | Inside the MegaTrunk             |    9     |
|  9  | On a Branch Over the Drive       |    0     |
| 10  | The Front Door                   |    a     |
| 11  | The Hall                         |    b     |
| 12  | Tree Top                         |    c     |
| 13  | Out on a limb                    |    d     |
| 14  | Rescue Esmerelda                 |    e     |
| 15  | I'm sure I've seen this before.. |    f     |
| 16  | We must perform a Quirkafleeg    |    g     |
| 17  | Up on the Battlements            |    h     |
| 18  | On the Roof                      |    i     |
| 19  | The Forgotten Abbey              |    j     |
| 20  | Ballroom East                    |    k     |
| 21  | Ballroom West                    |    l     |
| 22  | To the Kitchens / Main Stairway  |    m     |
| 23  | The Kitchen                      |    n     |
| 24  | West of Kitchen                  |    o     |
| 25  | Cold Store                       |    p     |
| 26  | East Wall Base                   |    q     |
| 27  | The Chapel                       |    r     |
| 28  | First Landing                    |    s     |
| 29  | The Nightmare Room               |    t     |
| 30  | The Banyan Tree                  |    !     |
| 31  | Swimming Pool                    |    @     |
| 32  | Halfway up the East Wall         |    #     |
| 33  | The Bathroom                     |    $     |
| 34  | Top Landing                      |    %     |
| 35  | Master Bedroom                   |    ^     |
| 36  | A bit of tree                    |    &     |
| 37  | Orangery                         |    \*    |
| 38  | Priests' Hole                    |    (     |
| 39  | Emergency Generator              |    )     |
| 40  | Dr Jones will never believe this |    A     |
| 41  | The Attic                        |    B     |
| 42  | Under the Roof                   |    C     |
| 43  | Conservatory Roof                |    D     |
| 44  | On top of the house              |    E     |
| 45  | Under the Drive                  |    F     |
| 46  | Tree Root                        |    G     |
| --  | [                                |   ???    |
| 47  | Nomen Luni                       |    H     |
| 48  | The Wine Cellar                  |    I     |
| 49  | Watch Tower                      |    J     |
| 50  | Tool Shed                        |    K     |
| 51  | Back Stairway                    |    L     |
| 52  | Back Door                        |    M     |
| 53  | West Wing                        |    N     |
| 54  | West Bedroom                     |    O     |
| 55  | West Wing Roof                   |    P     |
| 56  | Above the West Bedroom           |    Q     |
| 57  | The Beach                        |    R     |
| 58  | The Yacht                        |    S     |
| 59  | The Bow                          |    T     |
