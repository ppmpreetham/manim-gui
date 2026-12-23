//! The sound of the preview: the mix ManimGX made, played from its file as it is needed.

use crate::config::MIX_RATE;
use cpal::{
    Error as DeviceError, ErrorKind, OutputCallbackInfo,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use std::{
    fs::File,
    io::{BufReader, Error, Read, Result, Seek, SeekFrom},
    path::Path,
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    },
    thread::spawn,
    time::{Duration, Instant},
};

/// Which cue is heard in the high half, and for how many seconds in the low, as a float's bits.
static HEARD: AtomicU64 = AtomicU64::new(0);

/// How long a cue may take to be heard before the picture goes on without it.
const PATIENCE: Duration = Duration::from_millis(500);

/// How long the device plays silence before it rests, so that no old sound is left in it.
const REST: Duration = Duration::from_secs(1);

/// The bytes of one frame of the mix: a float for the left, and one for the right.
const FRAME: usize = 2 * size_of::<f32>();

/// What the device is to play next: a mix, or silence.
struct Cue {
    nth: u32,
    reel: Option<Reel<BufReader<File>>>,
}

/// The sound being played: the number of its cue, the time of the scene it is from, and when it
/// was asked for.
struct Playing {
    nth: u32,
    from: f32,
    began: Instant,
}

/// A device that plays mixes. One can take seconds to open, so it is opened once, on a thread of
/// its own that ends when this is dropped.
pub struct Speaker {
    cues: Sender<Cue>,
    opened: Receiver<Result<()>>,
    lost: Receiver<DeviceError>,
    ready: bool,
    nth: u32,
    playing: Option<Playing>,
}

impl Speaker {
    pub fn open() -> Self {
        let ((cues, asked), (open, opened), (lose, lost)) = (channel(), channel(), channel());
        spawn(move || {
            if let Err(error) = run(&asked, &open, lose) {
                // nobody is told if the editor is gone.
                let _ = open.send(Err(error));
            }
        });
        Self { cues, opened, lost, ready: false, nth: 0, playing: None }
    }

    /// Whether its device went away, so that another must be opened.
    pub fn is_lost(&self) -> bool {
        self.lost.try_recv().is_ok()
    }

    /// Plays a mix from a time of the scene, unless one plays already or the device is still to
    /// open.
    ///
    /// # Errors
    /// If the mix cannot be read, or there is nothing to play it on.
    pub fn play(&mut self, mix: &Path, from: f32) -> Result<()> {
        if let Ok(opened) = self.opened.try_recv() {
            opened?;
            self.ready = true;
        }
        if !self.ready || self.playing.is_some() {
            return Ok(());
        }
        let mut file = File::open(mix)?;
        let first = (f64::from(from) * f64::from(MIX_RATE)).round() as u64;
        file.seek(SeekFrom::Start(first * FRAME as u64))?;
        self.cue(Some(Reel::new(BufReader::new(file))))?;
        self.playing = Some(Playing { nth: self.nth, from, began: Instant::now() });
        Ok(())
    }

    /// Falls silent. A device that is gone is so already.
    pub fn stop(&mut self) {
        if self.playing.take().is_some() {
            let _ = self.cue(None);
        }
    }

    /// The time of the scene that is heard now; nothing if the picture must keep its own time.
    pub fn time(&self) -> Option<f32> {
        let Playing { nth, from, began } = self.playing.as_ref()?;
        let heard = HEARD.load(Ordering::Relaxed);
        if (heard >> 32) as u32 == *nth {
            return Some(from + f32::from_bits(heard as u32));
        }
        (began.elapsed() < PATIENCE).then_some(*from)
    }

    fn cue(&mut self, reel: Option<Reel<BufReader<File>>>) -> Result<()> {
        self.nth += 1;
        self.cues.send(Cue { nth: self.nth, reel }).map_err(Error::other)
    }
}

/// Opens the device, and plays what it is asked to for as long as somebody may ask.
fn run(asked: &Receiver<Cue>, open: &Sender<Result<()>>, lose: Sender<DeviceError>) -> Result<()> {
    let missing = || Error::other("there is no device to play sound on");
    let device = cpal::default_host().default_output_device().ok_or_else(missing)?;
    let config = device.default_output_config().map_err(Error::other)?.config();
    let (rate, channels) = (config.sample_rate as f32, usize::from(config.channels));
    let (cues, cued) = channel::<Cue>();
    let (mut cue, mut played) = (Cue { nth: 0, reel: None }, 0_u64);
    let fill = move |out: &mut [f32], info: &OutputCallbackInfo| {
        if let Some(next) = cued.try_iter().last() {
            (cue, played) = (next, 0);
        }
        let Some(reel) = &mut cue.reel else { return out.fill(0.) };
        let times = info.timestamp();
        let ahead = times.playback.saturating_duration_since(times.callback);
        let heard = (played as f64 / f64::from(rate)) as f32 - ahead.as_secs_f32();
        let heard = u64::from(cue.nth) << 32 | u64::from(heard.max(0.).to_bits());
        HEARD.store(heard, Ordering::Relaxed);
        for frame in out.chunks_mut(channels) {
            spread(reel.next(MIX_RATE as f32 / rate), frame);
            played += 1;
        }
    };
    let trouble = move |error: DeviceError| {
        let gone = [ErrorKind::DeviceNotAvailable, ErrorKind::StreamInvalidated];
        if gone.contains(&error.kind()) {
            let _ = lose.send(error);
        }
    };
    let stream = device.build_output_stream(config, fill, trouble, None).map_err(Error::other)?;
    stream.play().map_err(Error::other)?;
    HEARD.store(0, Ordering::Relaxed);
    let _ = open.send(Ok(()));
    let mut quiet = true;
    loop {
        let next = if quiet { asked.recv_timeout(REST) } else { asked.recv().map_err(Into::into) };
        let next = match next {
            Err(RecvTimeoutError::Timeout) => {
                stream.pause().map_err(Error::other)?;
                let next = asked.recv();
                stream.play().map_err(Error::other)?;
                next.map_err(Into::into)
            }
            next => next,
        };
        let Ok(next) = next else { return Ok(()) };
        quiet = next.reel.is_none();
        cues.send(next).map_err(Error::other)?;
    }
}

/// Puts a frame of two channels into as many as a device has.
fn spread([left, right]: [f32; 2], out: &mut [f32]) {
    match out {
        [one] => *one = f32::midpoint(left, right),
        [first, second, rest @ ..] => {
            (*first, *second) = (left, right);
            rest.fill(0.);
        }
        [] => {}
    }
}

/// A mix read at the rate of a device: the frames between two of its own are blends of them.
struct Reel<R> {
    mix: R,
    due: f32,
    now: [f32; 2],
    next: [f32; 2],
}

impl<R: Read> Reel<R> {
    fn new(mut mix: R) -> Self {
        let (now, next) = (frame(&mut mix), frame(&mut mix));
        Self { mix, due: 0., now, next }
    }

    /// The next frame for a device, each of whose frames is this many of the mix.
    fn next(&mut self, step: f32) -> [f32; 2] {
        while self.due >= 1. {
            self.due -= 1.;
            self.now = self.next;
            self.next = frame(&mut self.mix);
        }
        let blend = |side: usize| self.now[side] + (self.next[side] - self.now[side]) * self.due;
        let out = [blend(0), blend(1)];
        self.due += step;
        out
    }
}

/// The next frame of a mix, silent after its end.
fn frame(mix: &mut impl Read) -> [f32; 2] {
    let mut bytes = [[0; size_of::<f32>()]; 2];
    let whole = mix.read_exact(bytes.as_flattened_mut()).is_ok();
    if whole { bytes.map(f32::from_le_bytes) } else { [0.; 2] }
}

#[cfg(test)]
mod tests {
    use super::{Reel, spread};

    /// A mix whose left side counts its frames, and whose right side is the opposite.
    fn counting(frames: u8) -> Vec<u8> {
        let sides = (0..frames).flat_map(|nth| [f32::from(nth), -f32::from(nth)]);
        sides.flat_map(f32::to_le_bytes).collect()
    }

    #[test]
    fn a_mix_is_read_at_the_rate_of_the_device() {
        for step in [1., 0.5, 2., 48_000. / 44_100.] {
            let mix = counting(100);
            let mut reel = Reel::new(&mix[..]);
            for nth in 0..40_u8 {
                let [left, right] = reel.next(step);
                assert!((left - f32::from(nth) * step).abs() < 0.001, "{step}: {left}");
                assert!((left + right).abs() < f32::EPSILON);
            }
        }
    }

    #[test]
    fn a_mix_is_silent_after_its_end() {
        let mix = counting(3);
        let mut reel = Reel::new(&mix[..]);
        let heard = [0; 6].map(|_| reel.next(1.)[0]);
        assert!(heard.into_iter().eq([0., 1., 2., 0., 0., 0.]));
    }

    #[test]
    fn a_frame_fills_every_channel_of_the_device() {
        let (mut one, mut two, mut six) = ([9.; 1], [9.; 2], [9.; 6]);
        spread([1., 0.], &mut one);
        spread([1., 0.5], &mut two);
        spread([1., 0.5], &mut six);
        assert!(one.into_iter().eq([0.5]) && two.into_iter().eq([1., 0.5]));
        assert!(six.into_iter().eq([1., 0.5, 0., 0., 0., 0.]));
    }
}
