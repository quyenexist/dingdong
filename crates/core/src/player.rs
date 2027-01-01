//! Plays one track at a time on its own thread, because the audio device must stay on one thread.
use crate::audio::{SAMPLE_RATE, seconds};
use rodio::{DeviceSinkBuilder, MixerDeviceSink, Player as Output, buffer::SamplesBuffer};
use std::num::NonZero;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::Duration;

const TICK: Duration = Duration::from_millis(50);

#[derive(Debug, Clone, PartialEq)]
pub struct Progress {
    pub track: String,
    pub position: f32,
    pub duration: f32,
    pub playing: bool,
}

enum Command {
    Play { track: String, samples: Arc<Vec<f32>>, from: f32 },
    Pause,
    Resume,
    Seek(f32),
    Stop,
}

pub struct Player(Sender<Command>);

struct Track {
    name: String,
    samples: Arc<Vec<f32>>,
    /// Where the current output started, in seconds.
    offset: f32,
    output: Output,
    _device: MixerDeviceSink,
}

impl Player {
    /// `report` gets progress while a track is loaded and `None` once when it ends or stops.
    pub fn new(report: impl Fn(Option<Progress>) + Send + 'static, fail: impl Fn(String) + Send + 'static) -> Self {
        let (sender, receiver) = channel();
        std::thread::spawn(move || run(&receiver, &report, &fail));
        Self(sender)
    }

    fn send(&self, command: Command) {
        // The thread lives as long as the sender, so this only fails if it panicked.
        let _ = self.0.send(command);
    }

    pub fn play(&self, track: String, samples: Arc<Vec<f32>>, from: f32) {
        self.send(Command::Play { track, samples, from });
    }
    pub fn pause(&self) {
        self.send(Command::Pause);
    }
    pub fn resume(&self) {
        self.send(Command::Resume);
    }
    pub fn seek(&self, to: f32) {
        self.send(Command::Seek(to));
    }
    pub fn stop(&self) {
        self.send(Command::Stop);
    }
}

fn run(receiver: &Receiver<Command>, report: &impl Fn(Option<Progress>), fail: &impl Fn(String)) {
    let mut track: Option<Track> = None;
    loop {
        // Sleep without waking up while nothing plays.
        let idle = track.as_ref().is_none_or(|t| t.output.is_paused());
        let command = if idle {
            receiver.recv().map_err(|_| RecvTimeoutError::Disconnected)
        } else {
            receiver.recv_timeout(TICK)
        };
        let opened = match command {
            Ok(Command::Play { track: name, samples, from }) => {
                // Free the old device before opening the new one.
                drop(track.take());
                open(name, samples, from, true).map(Some)
            }
            Ok(Command::Seek(to)) => match track.take() {
                Some(t) => {
                    let playing = !t.output.is_paused();
                    open(t.name.clone(), t.samples.clone(), to, playing).map(Some)
                }
                None => Ok(None),
            },
            Ok(Command::Pause) => {
                track.iter().for_each(|t| t.output.pause());
                Ok(track.take())
            }
            Ok(Command::Resume) => {
                track.iter().for_each(|t| t.output.play());
                Ok(track.take())
            }
            Ok(Command::Stop) => Ok(None),
            Err(RecvTimeoutError::Timeout) => Ok(track.take().filter(|t| !t.output.empty())),
            Err(RecvTimeoutError::Disconnected) => return,
        };
        track = opened.unwrap_or_else(|message| {
            fail(message);
            None
        });
        report(track.as_ref().map(Track::progress));
    }
}

/// Opened per play, so a newly connected headset is used right away.
fn open(name: String, samples: Arc<Vec<f32>>, from: f32, playing: bool) -> Result<Track, String> {
    let mut device = DeviceSinkBuilder::open_default_sink().map_err(|e| format!("Không mở được loa: {e}"))?;
    device.log_on_drop(false);
    let output = Output::connect_new(device.mixer());
    if !playing {
        output.pause();
    }
    let offset = from.clamp(0.0, seconds(samples.len()));
    let start = ((offset * SAMPLE_RATE as f32) as usize).min(samples.len());
    let rate = NonZero::new(SAMPLE_RATE).expect("sample rate is not zero");
    output.append(SamplesBuffer::new(NonZero::<u16>::MIN, rate, samples[start..].to_vec()));
    Ok(Track { name, samples, offset, output, _device: device })
}

impl Track {
    fn progress(&self) -> Progress {
        let duration = seconds(self.samples.len());
        Progress {
            track: self.name.clone(),
            position: (self.offset + self.output.get_pos().as_secs_f32()).min(duration),
            duration,
            playing: !self.output.is_paused(),
        }
    }
}
