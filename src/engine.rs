//! The link to ManimGX: a Python process that is told what to show on its input, and answers
//! on its output. What a link can do is in its type, so nothing is asked of one still booting.

#[cfg(windows)]
use std::os::windows::process::CommandExt;

use crate::config::{MANIMGX, PYTHON, PYTHONS, RUNTIME, RUNTIME_FILE};
use std::{
    env::var_os,
    fmt::Display,
    io::{Error, Read, Result, Write},
    path::Path,
    process::{ChildStdin, ChildStdout, Command, Stdio},
    str::from_utf8,
};

/// Proof that the engine said it is ready; only its answer makes one.
pub struct Ready(());

/// The state of a link whose engine has yet to start.
pub struct Booting(());

/// A link to an engine; the engine ends when it is dropped.
pub struct Link<State> {
    input: ChildStdin,
    #[expect(dead_code, reason = "the state is only for the type")]
    state: State,
}

/// What an engine says, read into one buffer that every answer reuses.
pub struct Answers {
    output: ChildStdout,
    head: [u32; 4],
    body: Vec<u8>,
}

/// One answer, borrowed from the buffer.
pub enum Answer<'a> {
    Ready(Ready),
    /// The whole scene is recorded: how many frames, how many a second, and where its layers are.
    Take {
        frames: u32,
        rate: f32,
        boxes: &'a [u8],
    },
    /// Where the layers are in the one frame that follows.
    Boxes(&'a [u8]),
    /// A picture, four bytes a pixel: blue, green, red and alpha.
    Frame {
        width: u32,
        height: u32,
        pixels: &'a [u8],
    },
    /// The request was overtaken by a later one.
    Cut,
    Failed {
        line: u32,
        message: &'a str,
    },
    /// How much of the video is written, from 0 to 1.
    Progress(f32),
    Exported(&'a str),
    /// Where the mix of the scene's sound is, before the take it is of; nowhere if it has none.
    Sound(&'a str),
    /// The frames of what was looked at, one after another; none if it has no picture.
    Look {
        number: u32,
        width: u32,
        height: u32,
        frames: &'a [u8],
    },
    /// A picture of the scene, as a PNG file in base64.
    Picture(&'a str),
}

const FRAME: u32 = 3;
const LOOK: u32 = 9;

impl Link<Booting> {
    /// Starts an engine: the Python that is asked for, or one `uv` gets with ManimGX in it.
    ///
    /// # Errors
    /// If there is no such program.
    pub fn start() -> Result<(Self, Answers)> {
        let mut command = var_os(PYTHON).map_or_else(
            || {
                let mut uv = Command::new("uv");
                uv.args(["run", "--no-project", "--python", PYTHONS, "--with", MANIMGX, "python"]);
                uv
            },
            Command::new,
        );
        hide_console(&mut command);
        let mut child = command
            .args(["-X", "utf8", "-W", "ignore", "-c", BOOT])
            .arg(RUNTIME_FILE)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let missing = || Error::other("the engine has no pipes");
        let mut input = child.stdin.take().ok_or_else(missing)?;
        let output = child.stdout.take().ok_or_else(missing)?;
        write!(input, "{}\n{RUNTIME}", RUNTIME.len())?;
        input.flush()?;
        Ok((Self { input, state: Booting(()) }, Answers { output, head: [0; 4], body: Vec::new() }))
    }

    /// The link, once its engine answers that it is ready.
    pub fn ready(self, ready: Ready) -> Link<Ready> {
        Link { input: self.input, state: ready }
    }
}

/// Runs the runtime from the input, so that it needs no file of its own.
const BOOT: &str = "import sys; read = sys.stdin.buffer; \
    exec(compile(read.read(int(read.readline())), sys.argv[1], 'exec'))";

impl Link<Ready> {
    /// Asks for the whole scene to be recorded.
    pub fn take(&mut self, path: &Path, source: &str) -> Result<()> {
        write!(self.input, "take\t{}\t{}\n{source}", path.display(), source.len())?;
        self.input.flush()
    }

    /// Asks for the scene at one time, without recording the rest.
    pub fn still(&mut self, path: &Path, time: f32, source: &str) -> Result<()> {
        write!(self.input, "still\t{}\t{time}\t{}\n{source}", path.display(), source.len())?;
        self.input.flush()
    }

    /// Asks for a frame of what was recorded last.
    pub fn frame(&mut self, index: u32) -> Result<()> {
        writeln!(self.input, "frame\t{index}\t0")?;
        self.input.flush()
    }

    /// Asks what a shape or an animation looks like, given the call that makes it.
    pub fn look(&mut self, number: u32, call: impl Display) -> Result<()> {
        let call = call.to_string();
        write!(self.input, "look\t{number}\t{}\n{call}", call.len())?;
        self.input.flush()
    }

    /// Asks for a picture of the scene at one time, as a file would have it.
    pub fn picture(&mut self, path: &Path, time: f32, source: &str) -> Result<()> {
        write!(self.input, "picture\t{}\t{time}\t{}\n{source}", path.display(), source.len())?;
        self.input.flush()
    }

    /// Asks for the scene to be written to a video.
    pub fn export(&mut self, path: &Path, video: &Path, source: &str) -> Result<()> {
        let (path, video) = (path.display(), video.display());
        write!(self.input, "export\t{path}\t{video}\t{}\n{source}", source.len())?;
        self.input.flush()
    }
}

impl Answers {
    /// Waits for the next answer; the reader comes back with it in its buffer.
    ///
    /// # Errors
    /// If the engine has ended.
    pub fn next(mut self) -> Result<Self> {
        for word in &mut self.head {
            let mut bytes = [0; 4];
            self.output.read_exact(&mut bytes)?;
            *word = u32::from_le_bytes(bytes);
        }
        let [tag, .., size] = self.head;
        self.body.resize(size as usize, 0);
        self.output.read_exact(&mut self.body)?;
        if matches!(tag, FRAME | LOOK) {
            self.body.as_chunks_mut::<4>().0.iter_mut().for_each(|pixel| pixel.swap(0, 2));
        }
        Ok(self)
    }

    /// The answer in the buffer.
    pub fn view(&self) -> Answer<'_> {
        let body = self.body.as_slice();
        let text = || from_utf8(body).unwrap_or("the engine's message is not text");
        match self.head {
            [0, ..] => Answer::Ready(Ready(())),
            [1, frames, rate, _] => Answer::Take { frames, rate: rate as f32 / 1000., boxes: body },
            [2, ..] => Answer::Boxes(body),
            [FRAME, width, height, _] => Answer::Frame { width, height, pixels: body },
            [5, line, ..] => Answer::Failed { line, message: text() },
            [6, part, ..] => Answer::Progress(part as f32 / 1000.),
            [7, ..] => Answer::Exported(text()),
            [8, ..] => Answer::Sound(text()),
            [LOOK, number, size, _] => {
                Answer::Look { number, width: size >> 16, height: size & 0xffff, frames: body }
            }
            [10, ..] => Answer::Picture(text()),
            _ => Answer::Cut,
        }
    }
}

/// Keeps Windows from opening a console for the engine.
#[cfg(windows)]
fn hide_console(command: &mut Command) {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    command.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
fn hide_console(_: &mut Command) {}

#[cfg(test)]
mod tests {
    use crate::config::RUNTIME;

    #[test]
    fn nothing_of_the_runtime_takes_the_name_of_something_else() {
        let names = || {
            let lines = RUNTIME.lines();
            lines
                .filter_map(|line| line.strip_prefix("def ")?.split_once('('))
                .map(|(name, _)| name)
        };
        for name in names() {
            assert_eq!(names().filter(|other| *other == name).count(), 1, "{name}");
        }
    }
}
