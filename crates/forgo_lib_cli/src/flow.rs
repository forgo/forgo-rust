//! Conversations with the user, as [`forgo_lib_state`] machines: the
//! machine says what to print and what to ask ([`Io`]), and [`run`] does
//! it, feeding each answer back as an event. The same machine runs
//! against the terminal or a [`Script`] in tests.
//!
//! ```
//! use forgo_lib_cli::flow::{Script, confirm};
//!
//! let mut term = Script::new(["maybe", "y"]);
//! assert!(confirm(&mut term, "Overwrite out.png?", false).unwrap());
//! assert_eq!(term.transcript, "Overwrite out.png? [y/N] maybe\nPlease answer y or n.\nOverwrite out.png? [y/N] y\n");
//! ```

use forgo_lib_state::{Machine, Runner, Step};
use std::collections::VecDeque;
use std::io::{self, BufRead, Write};

/// What a flow asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Io {
    /// Print a line.
    Say(String),
    /// Ask: print the prompt, read a line, and send it back as an
    /// [`Answer`].
    Ask(String),
    /// The flow is over.
    Done,
}

/// What the user answered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    /// A line, its line break taken off.
    Line(String),
    /// The input ended.
    End,
}

/// Where a flow talks to the user.
pub trait Terminal {
    /// Prints `text` and a line break.
    fn say(&mut self, text: &str) -> io::Result<()>;
    /// Prints `prompt` and reads a line (`None`: the input ended).
    fn ask(&mut self, prompt: &str) -> io::Result<Option<String>>;
}

/// Runs `machine` from `start` against `term` until it says it's
/// [`Io::Done`] or stops asking; returns the state it ended in.
pub fn run<M>(machine: M, start: M::State, term: &mut dyn Terminal) -> io::Result<M::State>
where
    M: Machine<Event = Answer, Effect = Io>,
{
    let mut todo = VecDeque::new();
    let mut runner = Runner::start(machine, start, |fx| todo.push_back(fx));
    while let Some(io) = todo.pop_front() {
        match io {
            Io::Say(text) => term.say(&text)?,
            Io::Ask(prompt) => {
                let answer = match term.ask(&prompt)? {
                    Some(line) => Answer::Line(line),
                    None => Answer::End,
                };
                runner.send(&answer, |fx| todo.push_back(fx));
            }
            Io::Done => break,
        }
    }
    Ok(runner.into_parts().1)
}

/// Asks a yes-or-no `question` until it gets one; `default` for an empty
/// answer or the end of input.
pub fn confirm(term: &mut dyn Terminal, question: &str, default: bool) -> io::Result<bool> {
    let m = Confirm {
        prompt: format!("{question} {} ", if default { "[Y/n]" } else { "[y/N]" }),
        default,
    };
    Ok(run(m, Reply::Asking, term)? == Reply::Yes)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reply {
    Asking,
    Yes,
    No,
}

struct Confirm {
    prompt: String,
    default: bool,
}

impl Machine for Confirm {
    type State = Reply;
    type Event = Answer;
    type Effect = Io;

    fn on(&self, s: &Reply, a: &Answer) -> Step<Reply, Io> {
        let pick = |b: bool| Step::go(if b { Reply::Yes } else { Reply::No }).emit(Io::Done);
        match (s, a) {
            (Reply::Asking, Answer::End) => pick(self.default),
            (Reply::Asking, Answer::Line(l)) => match l.trim().to_ascii_lowercase().as_str() {
                "" => pick(self.default),
                "y" | "yes" => pick(true),
                "n" | "no" => pick(false),
                // Asked again: entering Asking asks.
                _ => Step::go(Reply::Asking).emit(Io::Say("Please answer y or n.".into())),
            },
            _ => Step::unhandled(),
        }
    }

    fn enter(&self, s: &Reply) -> Option<Io> {
        (*s == Reply::Asking).then(|| Io::Ask(self.prompt.clone()))
    }
}

/// The user's terminal, not standard input or output (so prompts work
/// while those are piped): `/dev/tty` on Unix, the console on Windows.
pub struct Tty {
    input: io::BufReader<std::fs::File>,
    output: std::fs::File,
}

impl Tty {
    /// Opens the terminal; an error if there's none (in CI, say).
    pub fn open() -> io::Result<Tty> {
        let (inp, out) = if cfg!(windows) {
            ("CONIN$", "CONOUT$")
        } else {
            ("/dev/tty", "/dev/tty")
        };
        Ok(Tty {
            input: io::BufReader::new(std::fs::File::open(inp)?),
            output: std::fs::OpenOptions::new().write(true).open(out)?,
        })
    }
}

impl Terminal for Tty {
    fn say(&mut self, text: &str) -> io::Result<()> {
        writeln!(self.output, "{text}")
    }

    fn ask(&mut self, prompt: &str) -> io::Result<Option<String>> {
        write!(self.output, "{prompt}")?;
        self.output.flush()?;
        let mut line = String::new();
        if self.input.read_line(&mut line)? == 0 {
            return Ok(None);
        }
        Ok(Some(line.trim_end_matches(['\n', '\r']).to_string()))
    }
}

/// Scripted answers, for tests: what was printed and answered goes in
/// [`transcript`](Script::transcript).
pub struct Script {
    answers: VecDeque<String>,
    /// Everything printed, prompts and answers included.
    pub transcript: String,
}

impl Script {
    /// The answers to give, in order; after them, the input ends.
    pub fn new<S: Into<String>>(answers: impl IntoIterator<Item = S>) -> Script {
        Script {
            answers: answers.into_iter().map(Into::into).collect(),
            transcript: String::new(),
        }
    }
}

impl Terminal for Script {
    fn say(&mut self, text: &str) -> io::Result<()> {
        self.transcript.push_str(text);
        self.transcript.push('\n');
        Ok(())
    }

    fn ask(&mut self, prompt: &str) -> io::Result<Option<String>> {
        self.transcript.push_str(prompt);
        let a = self.answers.pop_front();
        match &a {
            Some(line) => {
                self.transcript.push_str(line);
                self.transcript.push('\n');
            }
            None => self.transcript.push_str("<end>\n"),
        }
        Ok(a)
    }
}
