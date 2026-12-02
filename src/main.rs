// Without the `audio` feature the synth engine is compiled (and tested) but never driven.
#![cfg_attr(not(feature = "audio"), allow(dead_code))]

mod audio;
mod fretboard;
#[cfg(feature = "gui")]
mod gui;
mod jam;
mod lessons;
// Call and response, and recording, are the window's; the CLI uses the rest.
#[cfg_attr(not(feature = "gui"), allow(dead_code))]
mod licks;
// Only the window listens to the player; the tests run in every build.
#[cfg_attr(not(feature = "gui"), allow(dead_code, unused_imports))]
mod listen;
mod player;
mod quiz;
#[cfg_attr(not(feature = "gui"), allow(dead_code))]
mod record;
mod theory;
mod tui;

use std::io::{IsTerminal, Write};
use std::process::ExitCode;

use fretboard::{Labels, TUNINGS};
use theory::{chord_suffix, fit, scale, Note, SCALES};

const USAGE: &str = "\
fretmodes - learn the guitar modes on the whole fretboard, with sound

USAGE
  fretmodes                      open the app (graphical window)
  fretmodes tui                  the same app in the terminal
  fretmodes show <scale> [opts]  print a scale on the fretboard
  fretmodes fit <scale> [opts]   over which scales/modes can <scale> be played?
  fretmodes play <scale> [opts]  hear a scale
  fretmodes jam <scale> [opts]   jam over a backing band in that scale
  fretmodes jam journey [opts]   the band walks through the seven modes on one root
  fretmodes jam \"<words>\"        a jam to fit a description: \"sad spanish, slow\"
  fretmodes detect <notes...>    which scales hold these notes? (the first is the likely root)
  fretmodes licks <scale> [opts] licks in a scale, as tablature
  fretmodes list                 list every scale
  fretmodes tunings              list tunings
  fretmodes lessons [N] [--markdown]
                                 print the lessons (all, or number N)

OPTIONS
  -r, --root <note>      root note: C, F#, Bb... (default C)
  -t, --tuning <id>      standard, drop-d, eb, dadgad, open-g, seven
  -f, --frets <n>        number of frets to show (default 24)
  -p, --position <n>     show only fingering position n (1-based)
  -d, --degrees          label notes by degree (1 b3 5...) instead of name
      --bpm <n>          tempo for `play` and `jam` (default 110; the groove's own for `jam`)
      --groove <id>      feel for `jam`: pop, funk, rock, halftime, dream, shuffle,
                         swing, bossa, bulgar, rumba
      --wav <file>       `jam`: write the backing track to a WAV file instead of playing it
      --loops <n>        `jam --wav`: times through the progression (default: about a minute)
      --mute <parts>     `jam`: leave out drums, bass and/or guitar (e.g. --mute bass,guitar)
      --no-color         plain output (also honoured: NO_COLOR)

EXAMPLES
  fretmodes show dorian -r D
  fretmodes show minor-pentatonic -r A -p 1 --degrees
  fretmodes fit egyptian -r C
  fretmodes jam mixolydian -r G
  fretmodes jam blues -r A --wav a-blues.wav
  fretmodes jam \"dark japanese temple in E\"
  fretmodes detect E F G# A B C D
  fretmodes licks dorian -r D
";

struct Opts {
    root: Note,
    /// `--root` was given (a description's "in E" does not override it).
    root_set: bool,
    tuning: &'static fretboard::Tuning,
    frets: u8,
    position: Option<usize>,
    labels: Labels,
    bpm: Option<u32>,
    groove: Option<&'static jam::Groove>,
    wav: Option<String>,
    loops: Option<u32>,
    mute: Vec<String>,
    color: bool,
    markdown: bool,
    positional: Vec<String>,
}

fn parse(args: &[String]) -> Result<Opts, String> {
    let mut o = Opts {
        root: Note::parse("C").unwrap(),
        root_set: false,
        tuning: &TUNINGS[0],
        frets: 24,
        position: None,
        labels: Labels::Notes,
        bpm: None,
        groove: None,
        wav: None,
        loops: None,
        mute: Vec::new(),
        color: std::io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none(),
        markdown: false,
        positional: Vec::new(),
    };
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = |name: &str| it.next().cloned().ok_or(format!("{name} needs a value"));
        match a.as_str() {
            "-r" | "--root" => {
                let v = value(a)?;
                o.root = Note::parse(&v).ok_or(format!("unknown note '{v}'"))?;
                o.root_set = true;
            }
            "-t" | "--tuning" => {
                let v = value(a)?;
                o.tuning = fretboard::tuning(&v)
                    .ok_or(format!("unknown tuning '{v}' (see `fretmodes tunings`)"))?;
            }
            "-f" | "--frets" => {
                o.frets = value(a)?
                    .parse()
                    .ok()
                    .filter(|n| (1..=24).contains(n))
                    .ok_or("--frets must be 1-24")?
            }
            "-p" | "--position" => {
                o.position = Some(
                    value(a)?
                        .parse::<usize>()
                        .ok()
                        .filter(|n| *n >= 1)
                        .ok_or("--position must be >= 1")?
                        - 1,
                )
            }
            "--bpm" => {
                o.bpm = Some(
                    value(a)?
                        .parse()
                        .ok()
                        .filter(|n| (30..=300).contains(n))
                        .ok_or("--bpm must be 30-300")?,
                )
            }
            "--groove" => {
                let v = value(a)?;
                o.groove = Some(jam::GROOVES.iter().find(|g| g.id == v).ok_or(format!(
                    "unknown groove '{v}' ({})",
                    jam::GROOVES.iter().map(|g| g.id).collect::<Vec<_>>().join(", ")
                ))?);
            }
            "--wav" => o.wav = Some(value(a)?),
            "--mute" => {
                for part in value(a)?.split(',') {
                    if !["drums", "bass", "guitar"].contains(&part) {
                        return Err(format!("--mute takes drums, bass, guitar (not '{part}')"));
                    }
                    o.mute.push(part.to_string());
                }
            }
            "--loops" => {
                o.loops = Some(
                    value(a)?
                        .parse()
                        .ok()
                        .filter(|n| (1..=100).contains(n))
                        .ok_or("--loops must be 1-100")?,
                )
            }
            "-d" | "--degrees" => o.labels = Labels::Degrees,
            "--no-color" => o.color = false,
            "--markdown" => o.markdown = true,
            s if s.starts_with('-') => return Err(format!("unknown option '{s}'")),
            s => o.positional.push(s.to_string()),
        }
    }
    Ok(o)
}

fn find_scale(o: &Opts) -> Result<&'static theory::Scale, String> {
    let name = o
        .positional
        .get(1)
        .ok_or("which scale? (see `fretmodes list`)")?;
    scale(name).ok_or(format!("unknown scale '{name}' (see `fretmodes list`)"))
}

fn join<T: ToString>(items: &[T]) -> String {
    items
        .iter()
        .map(|i| format!("{:<4}", i.to_string()))
        .collect::<String>()
        .trim_end()
        .to_string()
}

fn show(o: &Opts) -> Result<(), String> {
    let s = find_scale(o)?;
    if let Some(p) = o.position {
        if p >= fretboard::position_count(s) {
            return Err(format!(
                "{} has {} positions",
                s.name,
                fretboard::position_count(s)
            ));
        }
    }
    let bold = |t: &str| {
        if o.color {
            format!("\x1b[1m{t}\x1b[0m")
        } else {
            t.to_string()
        }
    };
    println!("{}  {}", bold(&format!("{} {}", o.root, s.name)), s.mood);
    println!("  degrees  {}", join(&s.degrees()));
    println!("  notes    {}", join(&s.spell(o.root)));
    if let Some(t) = s.tonic_chord() {
        println!("  chord    {}{}", o.root, chord_suffix(&t));
    }
    println!();
    let board = fretboard::build(s, o.root, o.tuning, o.frets, o.labels, o.position);
    print!("{}", fretboard::render_ansi(&board, o.color));
    if o.color {
        println!("\n  \x1b[1;97;41m root \x1b[0m  \x1b[1;30;43m colour note \x1b[0m  \x1b[1;36mscale note\x1b[0m");
    } else {
        println!("\n  * = root");
    }
    Ok(())
}

fn fit_cmd(o: &Opts) -> Result<(), String> {
    let a = find_scale(o)?;
    println!("{} {} ({}) played over...\n", o.root, a.name, a.formula);
    let mut rows = Vec::new();
    for b in SCALES.iter().filter(|b| b.id != a.id) {
        let r = fit(a, b);
        let verdict = match (r.fits, r.has_color) {
            (true, true) => "yes, with colour".to_string(),
            (true, false) => "yes, neutral".to_string(),
            (false, _) => format!(
                "no: {}",
                join(&r.clashes)
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
            ),
        };
        let others: Vec<String> = theory::fitting_offsets(a, b)
            .into_iter()
            .filter(|&off| off != 0)
            .map(|off| {
                format!(
                    "{} ({})",
                    theory::offset_label(b, off),
                    Note::from_root_index((o.root.pc() + off) as usize % 12)
                )
            })
            .collect();
        rows.push([
            format!("{} {}", o.root, b.name),
            verdict,
            if others.is_empty() {
                "-".into()
            } else {
                others.join(", ")
            },
        ]);
    }
    let w0 = rows.iter().map(|r| r[0].len()).max().unwrap_or(0);
    let w1 = rows.iter().map(|r| r[1].len()).max().unwrap_or(0);
    println!(
        "{:<w0$}  {:<w1$}  ALSO FITS STARTING ON",
        "OVER", "SAME ROOT?"
    );
    for r in rows {
        println!("{:<w0$}  {:<w1$}  {}", r[0], r[1], r[2]);
    }
    Ok(())
}

fn play(o: &Opts) -> Result<(), String> {
    let s = find_scale(o)?;
    let a = audio::Audio::new()
        .ok_or("no audio output device (or built without the `audio` feature)")?;
    let base = 48 + o.root.pc();
    let mut m: Vec<u8> = s.semitones().iter().map(|x| base + x).collect();
    m.push(base + 12);
    let mut down = m.clone();
    down.reverse();
    m.extend(down.into_iter().skip(1));
    let step = 60_000 / o.bpm.unwrap_or(110) / 2;
    println!("{} {}: {}", o.root, s.name, join(&s.spell(o.root)));
    a.send(audio::Cmd::Drone(Some(36 + o.root.pc())));
    a.send(audio::Cmd::Notes(audio::sequence(&m, step)));
    std::thread::sleep(std::time::Duration::from_millis(
        (m.len() as u32 * step + 1500) as u64,
    ));
    a.send(audio::Cmd::Drone(None));
    std::thread::sleep(std::time::Duration::from_millis(400));
    Ok(())
}

fn jam_cmd(o: &Opts) -> Result<(), String> {
    let words = o.positional[1..].join(" ");
    if words.is_empty() {
        return Err("jam what? a scale, `journey`, or a few words (see `fretmodes list`)".into());
    }
    let mut root = o.root;
    let mut tempo = 1.0;
    let (title, mut v) = if words == "journey" {
        (
            "the mode journey (brightest to darkest)".to_string(),
            jam::journey(),
        )
    } else if let Some(s) = scale(&words) {
        let v = jam::vamp(s);
        if let Some(h) = v.host {
            println!(
                "({} has no chords of its own: these are {} {}'s.)",
                s.name, root, h.name
            );
        }
        (s.name.to_string(), v)
    } else {
        let r = jam::from_words(&words).ok_or(format!(
            "'{words}' is not a scale, and no word in it suggests one (try: sad, spanish, jazz, dreamy...)"
        ))?;
        println!("{}", r.reasons.join(", "));
        if let (Some(n), false) = (r.root, o.root_set) {
            root = n;
        }
        tempo = r.tempo;
        let mut v = jam::vamp(r.scale);
        if let Some(g) = r.groove {
            v.groove = g;
        }
        (r.scale.name.to_string(), v)
    };
    if let Some(g) = o.groove {
        v.groove = g;
    }
    let bpm = o
        .bpm
        .unwrap_or(((v.groove.bpm as f32 * tempo).round() as u32).clamp(40, 240));
    let on = |part: &str| !o.mute.iter().any(|m| m == part);
    let mix = jam::Mix {
        drums: on("drums"),
        bass: on("bass"),
        guitar: on("guitar"),
    };
    let pattern = jam::pattern(&v, root, bpm, mix);
    let chords: Vec<String> = v.chords.iter().map(|c| c.name(root)).collect();
    println!(
        "{root} {title} over a {} groove at {bpm} bpm: {}",
        v.groove.name.to_lowercase(),
        chords.join(" | ")
    );
    if let Some(path) = &o.wav {
        let loop_s = v.steps() as f32 * 60.0 / (bpm * v.groove.steps_per_beat) as f32;
        let loops = o.loops.unwrap_or((60.0 / loop_s).ceil().max(1.0) as u32);
        let sr = 44_100;
        let mut e = audio::Engine::new(sr as f32);
        e.handle(audio::Cmd::Jam(Some(pattern)));
        let n = (loops as f32 * loop_s * sr as f32) as usize;
        let mut pcm: Vec<f32> = (0..n).map(|_| e.next()).collect();
        // Stop on the downbeat after the last loop, then let it ring out.
        e.handle(audio::Cmd::Jam(None));
        pcm.extend((0..sr / 2).map(|_| e.next()));
        std::fs::write(path, record::wav(&pcm, sr)).map_err(|err| format!("{path}: {err}"))?;
        println!(
            "wrote {path}: {loops} loops, {:.0} s",
            pcm.len() as f32 / sr as f32
        );
        return Ok(());
    }
    let a = audio::Audio::new()
        .ok_or("no audio output device (or built without the `audio` feature); try --wav")?;
    a.send(audio::Cmd::Jam(Some(pattern)));
    println!("Press Enter to stop.\n");
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = std::io::stdin().read_line(&mut String::new());
        let _ = tx.send(());
    });
    let width = chords.iter().map(|c| c.len()).max().unwrap_or(0);
    while rx.try_recv().is_err() {
        if let Some(step) = a.jam_step() {
            let p = v.locate(step);
            let c = &v.chords[p.chord];
            let beats: String = (0..4)
                .map(|b| if b == p.beat { '●' } else { '·' })
                .collect();
            let tones: Vec<String> = c
                .tones
                .iter()
                .map(|&t| {
                    let semis = (c.root_semis() + t) % 12;
                    Note::from_root_index(((root.pc() + semis) % 12) as usize).to_string()
                })
                .collect();
            // On the journey: the mode, and what changed from the one before.
            let mode = c
                .scale
                .and_then(scale)
                .map(|m| {
                    let i = theory::BRIGHTNESS
                        .iter()
                        .position(|&b| b == m.id)
                        .unwrap_or(0);
                    let prev = scale(theory::BRIGHTNESS[(i + 6) % 7]).unwrap();
                    let what = format!("{root} {} ({})", m.name, jam::change(prev, m));
                    format!("{what:<38}")
                })
                .unwrap_or_default();
            print!(
                "\r  {mode}{:<width$}  {:<9} {beats}   land on {:<14}",
                c.name(root),
                c.numeral(),
                tones.join(" ")
            );
            let _ = std::io::stdout().flush();
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    a.send(audio::Cmd::Jam(None));
    std::thread::sleep(std::time::Duration::from_millis(200));
    Ok(())
}

fn detect(o: &Opts) -> Result<(), String> {
    let mut w = [0.0f32; 12];
    for (i, n) in o.positional[1..].iter().enumerate() {
        let note = Note::parse(n).ok_or(format!("unknown note '{n}'"))?;
        w[note.pc() as usize] += if i == 0 { 2.0 } else { 1.0 };
    }
    let guesses = theory::guess(&w, 8);
    if guesses.is_empty() {
        return Err(
            "give at least three different notes, e.g. `fretmodes detect E F G# A B`".into(),
        );
    }
    for g in guesses {
        let s = &SCALES[g.scale];
        let root = Note::from_root_index(g.root as usize);
        let notes: Vec<String> = s.spell(root).iter().map(|n| n.to_string()).collect();
        println!("  {:<26} {}", format!("{root} {}", s.name), notes.join(" "));
    }
    Ok(())
}

fn licks_cmd(o: &Opts) -> Result<(), String> {
    let s = find_scale(o)?;
    for (name, phrase) in licks::licks(s) {
        let m = licks::midis(o.root, &phrase);
        let f = licks::fingering(&m, o.root, o.tuning, o.frets);
        println!(
            "{} {}: {name}\n{}\n",
            o.root,
            s.name,
            licks::tab(&phrase, &f, o.tuning)
        );
    }
    Ok(())
}

fn list() {
    let mut family = None;
    for s in SCALES {
        if family != Some(s.family) {
            println!("\n{}", s.family.label());
            family = Some(s.family);
        }
        println!("  {:<24} {:<22} {}", s.id, s.formula, s.aka);
    }
}

fn lessons_cmd(o: &Opts) -> Result<(), String> {
    if o.markdown {
        print!("{}", lessons::markdown());
        return Ok(());
    }
    match o.positional.get(1) {
        Some(n) => {
            let i: usize = n
                .parse()
                .ok()
                .filter(|i| (1..=lessons::LESSONS.len()).contains(i))
                .ok_or(format!("lesson must be 1-{}", lessons::LESSONS.len()))?;
            print!("{}", (lessons::LESSONS[i - 1].body)());
        }
        None => {
            for (i, l) in lessons::LESSONS.iter().enumerate() {
                println!("{:>3}. {}", i + 1, l.title);
            }
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args
        .iter()
        .any(|a| a == "-h" || a == "--help" || a == "help")
    {
        print!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    if args.iter().any(|a| a == "-V" || a == "--version") {
        println!("fretmodes {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    let o = match parse(&args) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("error: {e}");
            return ExitCode::from(2);
        }
    };
    let result = match o.positional.first().map(String::as_str) {
        #[cfg(feature = "gui")]
        None => gui::run(),
        #[cfg(not(feature = "gui"))]
        None => tui::run().map_err(|e| e.to_string()),
        Some("tui") => tui::run().map_err(|e| e.to_string()),
        Some("show") => show(&o),
        Some("fit") => fit_cmd(&o),
        Some("play") => play(&o),
        Some("jam") => jam_cmd(&o),
        Some("detect") => detect(&o),
        Some("licks") => licks_cmd(&o),
        Some("list") => {
            list();
            Ok(())
        }
        Some("tunings") => {
            TUNINGS
                .iter()
                .for_each(|t| println!("  {:<10} {}", t.id, t.name));
            Ok(())
        }
        Some("lessons") => lessons_cmd(&o),
        Some(c) => Err(format!("unknown command '{c}' (try --help)")),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}
