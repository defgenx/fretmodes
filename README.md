# fretmodes

**Learn the guitar modes on the whole fretboard, with sound.**

Ionian, Dorian, Phrygian, Lydian, Mixolydian, Aeolian, Locrian, and the scales around them: pentatonics, the Egyptian scale, blues, harmonic and melodic minor and all their modes, Phrygian dominant, Ukrainian Dorian, bebop, Japanese and gamelan scales, Neapolitan, Hungarian, Persian, Verdi's enigmatic scale, whole tone, diminished, augmented: 49 scales. All of them on all 24 frets, in six tunings, with recorded guitar sound, lessons and exercises, and a backing band to jam with that hears what you play.

One native binary written in Rust: a graphical app, the same app in the terminal, and command-line tools. No runtime, no internet: the guitars and the bass are recorded instruments from the FluidR3 SoundFont, and the drum kit is one-shots generated once with ElevenLabs, all embedded in the binary.

![The fretboard tab: D Dorian across 24 frets](docs/screenshots/fretboard.png)

| Compare: can Egyptian be played over Phrygian? | Lessons |
| --- | --- |
| ![Compare tab](docs/screenshots/compare.png) | ![Learn tab](docs/screenshots/learn.png) |

![The Jam tab: a funk band plays D Dorian's Dm7 to G7; the chord tones are ringed on the neck](docs/screenshots/jam.png)

It also works in a terminal (`fretmodes tui`) and as a command-line tool:

```
$ fretmodes show mixolydian -r G -f 12
G Mixolydian  Major with attitude: bluesy, rock, Celtic. The b7 never quite resolves.
  degrees  1   2   3   4   5   6   b7
  notes    G   A   B   C   D   E   F
  chord    G7

   0   1   2   3   4   5   6   7   8   9  10  11  12
e  E ║ F │───│ G │───│ A │───│ B │ C │───│ D │───│ E │
B  B ║ C │───│ D │───│ E │ F │───│ G │───│ A │───│ B │
G  G ║───│ A │───│ B │ C │───│ D │───│ E │ F │───│ G │
D  D ║───│ E │ F │───│ G │───│ A │───│ B │ C │───│ D │
A  A ║───│ B │ C │───│ D │───│ E │ F │───│ G │───│ A │
E  E ║ F │───│ G │───│ A │───│ B │ C │───│ D │───│ E │
               •       •       •       •          ••
```

In a terminal the root is red, the colour notes (here the b7, F) are yellow, and the other scale notes are cyan.

## What's inside

| Tab | What you do there |
| --- | --- |
| **1 Learn** | 17 lessons: scale vs key, what a mode is, the brightness ladder, one lesson per mode, pentatonics, the Egyptian scale, "can I play X over Y?", a practice routine. |
| **2 Fretboard** | Any scale on any root across the whole neck. Show note names or degrees, step through the fingering positions (3 notes per string, or 2 for pentatonics), play the scale or the tonic chord, or run a drone on the root. Click a fret to hear it. A circular diagram of the 12 notes shows the scale's interval pattern: modes of the same scale are rotations of the same pattern. |
| **3 Compare** | Pick a melody scale (say *Egyptian*) and see over which scales it fits from the same root: whether it clashes, whether it carries the mode's colour note, which notes to add, and which other starting notes work. The fretboard overlay shows shared notes, clashes and missing notes. |
| **4 Exercises** | Ear training (name the mode over a drone), colour notes, parent keys, naming a formula, and a fretboard hunt ("find the b6 of E Aeolian on the D string"). Three levels, with score and streak. |
| **5 Jam** | A backing band (drums, bass, guitar) plays the progression that makes the mode sound like itself: Dorian's i7–IV7 as funk, Mixolydian's I–bVII–IV as rock, Lydian's I–II as a dreamy ballad, Phrygian's i–bII–bIII–bII in half-time, the 12-bar blues as a shuffle, bebop over a swinging ii–V–I or jazz blues, Ukrainian Dorian as a klezmer bulgar, harmonic major as bossa nova. The neck rings the current chord's tones in time with the beat, so you see where to land. Turn on **Listen to me** and play your guitar into the microphone: each note you play lights up on the neck, with a tuner and a score (notes in the scale, chord tones landed, colour notes), and the app names the scale you are noodling in ("sounds like E Phrygian dominant"). Also: the **mode journey**, a **describe it** box ("sad spanish night, slow, in E"), **licks** with tablature, **call and response**, and **Record**. |

## Jam over a mode

A mode only sounds like a mode over its own harmony: play D Dorian over a C major backing and it sounds like C major. The Jam tab, `j` in the terminal app, and `fretmodes jam` all give each scale its signature chords, computed by stacking thirds on the scale, never typed by hand:

```
$ fretmodes jam mixolydian -r G
G Mixolydian over a rock groove at 116 bpm: G7 | Fmaj7 | Cmaj7 | G7
Press Enter to stop.

  G7     I7        ●···   land on G B D F
```

Pentatonics have no chords of their own, so they borrow those of a mode they fit (Egyptian gets Mixolydian's). `--wav file` renders the backing track instead of playing it, to practise with anywhere; `--mute bass` leaves the bass line to you.

Each feel has its own percussion on top of the kit: claps on the pop backbeat and as flamenco palmas, a shaker in funk and bossa nova, a tambourine in rock, blues and klezmer, a ride cymbal in jazz swing.

More in the Jam tab:

- **Mode journey.** The band walks down the seven modes on one root, brightest to darkest, four bars each over each mode's own vamp. Every step lowers one note ("Mixolydian: 3 becomes b3" into Dorian), and the neck changes with it, so you hear what one note does. `fretmodes jam journey -r D` in the terminal.
- **Describe it.** Type a few words and the band sets itself up: *sad spanish night, slow, in E* gives E Phrygian dominant over a flamenco rumba at 76 bpm. About a hundred words are understood (moods, styles, places, tempos). `fretmodes jam "dark japanese temple"` works too.
- **What am I playing?** While listening, the notes you play are weighed over the last 20 seconds and matched against all 49 scales on all 12 roots: the app tells you which scale you are in, with a button to jam in it. `fretmodes detect E F G# A B C D` does the same from note names.
- **Licks.** Hand-written licks for the main scales plus one built on each scale's colour note, as tablature in the hand position nearest the root, numbered on the neck. *Hear it* plays it on the next bar of the band. `fretmodes licks dorian -r D` prints them.
- **Call and response.** *Your turn*: the app plays a lick or a random phrase, then listens while you play it back and marks each note right or wrong. Random phrases get one note longer each time you get one right.
- **Record.** Saves the band and, when listening, your guitar to a WAV file in `~/Music/fretmodes`. The band is captured exactly as it was played, and the guitar is moved earlier by the latency the sound card reports.

## The questions this answers

**What is the difference between a mode and a key, or a scale in C?**
A scale is *which notes*. A key or mode is *which notes plus which one is home*. C Ionian and D Dorian use the same seven notes, but they sound different because each has a different home note. C Ionian and C Dorian share their root and differ by two notes (b3 and b7). See the *Scale vs key* and *What is a mode?* lessons.

**What is the Egyptian scale?**
The suspended pentatonic, `1 2 4 5 b7` (C D F G Bb in C), is the 2nd mode of the major pentatonic. It has no 3rd, so it is neither major nor minor. The same name is also used for Phrygian dominant and the double harmonic scale, and real Egyptian music uses maqamat with intervals that fall between the frets. The lesson covers all three.

**Can you play Phrygian, Lydian or Mixolydian with an Egyptian scale? With a pentatonic?**
It comes down to two rules: every note must belong to the mode (no clashes), and the scale must contain the mode's colour note to actually *sound* like that mode. `fretmodes fit` computes both for any pair:

```
$ fretmodes fit egyptian
C Egyptian (1 2 4 5 b7) played over...

OVER               SAME ROOT?        ALSO FITS STARTING ON
C Ionian           no: b7            2 (D), 5 (G), 6 (A)
C Dorian           yes, neutral      4 (F), 5 (G)
C Phrygian         no: 2             b3 (Eb), 4 (F), b7 (Bb)
C Lydian           no: 4 b7          2 (D), 3 (E), 6 (A)
C Mixolydian       yes, with colour  2 (D), 5 (G)
C Aeolian          yes, neutral      4 (F), b7 (Bb)
...
```

So you can't play Egyptian from the same root over Phrygian, but over E Phrygian you can play D, G or A Egyptian. The major pentatonic fits Ionian, Lydian and Mixolydian, and the minor pentatonic fits Dorian, Phrygian and Aeolian. None of these tables are typed by hand: they are computed from the scale formulas and covered by tests.

## Install

With a Rust toolchain:

```sh
cargo install --git https://github.com/defgenx/fretmodes
```

Or build from a clone:

```sh
cargo build --release      # binary in target/release/fretmodes
```

On Linux the build needs the ALSA and windowing headers (Debian/Ubuntu: `sudo apt install libasound2-dev libxkbcommon-dev libgl1-mesa-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev`).

Both the window and the sound are Cargo features, on by default:

| Build | Size (macOS, arm64) |
| --- | --- |
| `cargo build --release` (window + terminal + sound) | ~5.0 MB |
| `cargo build --release --no-default-features --features audio` (terminal + sound) | ~1.0 MB |
| `cargo build --release --no-default-features` (terminal, silent; `jam --wav` still works) | ~0.9 MB |

## Usage

```
fretmodes                      open the app in a window
fretmodes tui                  the same app in the terminal
fretmodes show <scale> [opts]  print a scale on the fretboard
fretmodes fit <scale> [opts]   over which scales/modes can <scale> be played?
fretmodes play <scale> [opts]  hear a scale over a drone
fretmodes jam <scale> [opts]   jam over a backing band in that scale
fretmodes jam journey [opts]   the band walks through the seven modes on one root
fretmodes jam "<words>"        a jam to fit a description: "sad spanish, slow"
fretmodes detect <notes...>    which scales hold these notes?
fretmodes licks <scale> [opts] licks in a scale, as tablature
fretmodes list                 list every scale
fretmodes tunings              list tunings
fretmodes lessons [N]          print the lessons

  -r, --root <note>      C, F#, Bb... (default C)
  -t, --tuning <id>      standard, drop-d, eb, dadgad, open-g, seven
  -f, --frets <n>        frets to show (default 24)
  -p, --position <n>     only fingering position n
  -d, --degrees          label by degree (1 b3 5) instead of note name
      --bpm <n>          tempo for play and jam
      --groove <id>      jam feel: pop, funk, rock, halftime, dream, shuffle, swing, bossa, bulgar, rumba
      --wav <file>       jam: write the backing track to a WAV file
      --mute <parts>     jam: leave out drums, bass and/or guitar
```

In the terminal version, press `?` for all keys. The main ones on the fretboard are `r` for root, `s` for scale, `p` for position, `a` to play the scale, `c` for the chord, `d` for the drone, `j` to start the band and `l` to toggle note names and degrees.

The lessons are also available as a document: [docs/THEORY.md](docs/THEORY.md).

## How it works

- `src/theory.rs` derives spelling, chords, parent keys and "does X fit over Y" from each scale's degree formula (`1 2 b3 4 5 6 b7`), so adding a scale is one line.
- `src/audio.rs` plays recorded notes from `assets/instruments`, each one resampled from the nearest recording (a test keeps every note within 5 cents), plus a sine drone, through a small room reverb and [cpal](https://github.com/RustAudio/cpal). It also runs the Jam band: a step sequencer in the audio thread (sample-accurate, swing, a playhead the UI reads to light the chords), drum one-shots from `assets/drums`, and voices that mute each other the way a player's hand would (a new bass note stops the last one, a closed hi-hat chokes an open one).
- `src/jam.rs` turns a scale into a backing track: its signature progression (chords stacked in thirds on the scale's degrees), a groove written as one character per step (`x.x.x.x.` for the hats, `D...D.U.` for the strums), and the bass line walking to the next chord.
- `src/licks.rs` holds the licks, makes random phrases, lays any phrase out as tablature in one hand position, and scores a phrase played back (longest common subsequence of pitch classes, so an octave off still counts).
- `src/record.rs` writes WAV files and lines the recorded guitar up with the band.
- `src/listen.rs` hears the player: YIN pitch detection on the microphone or a guitar interface, from the low B of a 7-string up. A test plays every string through the engine and checks it is heard within 10 cents.
- `src/lessons.rs` holds the lessons in a small Markdown subset. The app renders them, and `fretmodes lessons --markdown` writes `docs/THEORY.md`. A test fails if the two drift apart.
- `src/player.rs` builds the note sequences behind every "play" action, shared by both front ends.
- `src/gui.rs` is the window, built with [egui](https://github.com/emilk/egui); it draws the neck itself (fret spacing between real and even, so fret 24 stays clickable). `src/tui.rs` is the terminal version, built with [ratatui](https://ratatui.rs).

## Contributing

Ideas are welcome: more scales, more tunings, new exercise types, translations. Run `cargo test` before sending a PR.

Debug builds can save a screenshot and quit, which is how `docs/screenshots` is made:
`FRETMODES_TAB=compare FRETMODES_SHOT=out.ppm cargo run` (`FRETMODES_THEME=light`, `FRETMODES_POS=<n>`, `FRETMODES_JAM=1`, which starts the band, `FRETMODES_JOURNEY=1` and `FRETMODES_WORDS="<description>"` are also read). If you change a lesson, regenerate the docs:

```sh
cargo run -- lessons --markdown > docs/THEORY.md
```

The drum kit in `assets/drums` (raw 16-bit mono at 32 kHz: kick, snare, hi-hats, rim, crash, clap, shaker, tambourine, ride) is made by `scripts/drum-kit.py` with the ElevenLabs sound-effects API. To spend few credits, each prompt asks for several spaced hits and every hit is a candidate: the one with a single clean attack and the right decay is kept and its envelope shaped, and another take is generated only if no hit is good enough. Takes are cached, and a run stops before its estimated cost passes `DRUM_KIT_BUDGET` (600 credits by default). It needs `ffmpeg` and `ELEVENLABS_API_KEY`. The clap, shaker, tambourine and ride cost about 400 credits in all.

The guitars and the bass in `assets/instruments` (steel-string, nylon, clean, overdriven and jazz guitar, finger bass; about 6 MB) are extracted by `scripts/instruments.py` from FluidR3_GM, by Frank Wen, found in Debian's `fluid-soundfont-gm` package. Each recorded note is rendered as a one-shot at 24 kHz with its loop unrolled and its envelope applied, and retuned to the pitch it actually sounds at. Each feel picks its guitar: steel for pop and klezmer, clean for funk, dream and shuffle, overdriven for rock and half-time, jazz for swing, nylon for bossa nova and rumba.

## License

MIT. The FluidR3_GM samples in `assets/instruments` are also under the MIT licence: © 2000–2002, 2008 Frank Wen and 2008 Toby Smithe (notice in `assets/instruments/LICENSE`).
