// Without the `audio` feature the synth engine is compiled (and tested) but never driven.
#![cfg_attr(not(feature = "audio"), allow(dead_code))]

mod audio;
mod fretboard;
#[cfg(feature = "gui")]
mod gui;
mod lessons;
mod player;
mod quiz;
mod theory;
mod tui;

use std::io::IsTerminal;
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
      --bpm <n>          tempo for `play` (default 110)
      --no-color         plain output (also honoured: NO_COLOR)

EXAMPLES
  fretmodes show dorian -r D
  fretmodes show minor-pentatonic -r A -p 1 --degrees
  fretmodes fit egyptian -r C
";

struct Opts {
    root: Note,
    tuning: &'static fretboard::Tuning,
    frets: u8,
    position: Option<usize>,
    labels: Labels,
    bpm: u32,
    color: bool,
    markdown: bool,
    positional: Vec<String>,
}

fn parse(args: &[String]) -> Result<Opts, String> {
    let mut o = Opts {
        root: Note::parse("C").unwrap(),
        tuning: &TUNINGS[0],
        frets: 24,
        position: None,
        labels: Labels::Notes,
        bpm: 110,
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
                o.bpm = value(a)?
                    .parse()
                    .ok()
                    .filter(|n| (30..=300).contains(n))
                    .ok_or("--bpm must be 30-300")?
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
    let step = 60_000 / o.bpm / 2;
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
