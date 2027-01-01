//! MIDI music through the Windows synthesizer (winmm), like GameMaker 8 does. On Android, through the phone's own.

use super::SoundParams;
use serde::{Deserialize, Serialize};
use std::sync::{atomic::Ordering, mpsc, Arc};

#[derive(Clone, Serialize, Deserialize)]
pub struct MidiHandle {
    file: Arc<[u8]>,
    pub id: i32,
    pub length_ns: u128,
}

enum Msg {
    Short([u8; 3]),
    SysEx(Vec<u8>),
}

/// Events with their time in microseconds, and the total length.
struct Song {
    events: Vec<(u64, Msg)>,
    length: u64,
}

fn varlen(d: &[u8], p: &mut usize) -> Option<u32> {
    let mut v = 0u32;
    for _ in 0..4 {
        let b = *d.get(*p)?;
        *p += 1;
        v = v << 7 | u32::from(b & 0x7F);
        if b < 0x80 {
            break
        }
    }
    Some(v)
}

enum Raw {
    Msg(Msg),
    Tempo(u32),
    End,
}

/// Reads as many events as possible: a damaged track keeps what came before the damage.
fn read_track(d: &[u8], out: &mut Vec<(u64, Raw)>) -> Option<()> {
    let (mut p, mut tick, mut status) = (0, 0u64, 0u8);
    while p < d.len() {
        tick += u64::from(varlen(d, &mut p)?);
        let b = *d.get(p)?;
        if b >= 0x80 {
            p += 1;
            if b < 0xF0 {
                status = b;
            }
        }
        match b {
            0xFF => {
                let kind = *d.get(p)?;
                p += 1;
                let len = varlen(d, &mut p)? as usize;
                let data = d.get(p..p + len)?;
                p += len;
                match (kind, data) {
                    (0x51, [a, b, c]) => out.push((tick, Raw::Tempo(u32::from_be_bytes([0, *a, *b, *c])))),
                    (0x2F, _) => break,
                    _ => (),
                }
            },
            0xF0 | 0xF7 => {
                let len = varlen(d, &mut p)? as usize;
                let data = d.get(p..p + len)?;
                p += len;
                if b == 0xF0 && data.last() == Some(&0xF7) {
                    out.push((tick, Raw::Msg(Msg::SysEx([&[0xF0], data].concat()))));
                }
            },
            0xF1..=0xFE => (),
            _ if status == 0 => return None,
            _ => {
                let a = *d.get(p)?;
                let two = !matches!(status & 0xF0, 0xC0 | 0xD0);
                let c = if two { *d.get(p + 1)? } else { 0 };
                p += 1 + usize::from(two);
                out.push((tick, Raw::Msg(Msg::Short([status, a & 0x7F, c & 0x7F]))));
            },
        }
    }
    out.push((tick, Raw::End));
    Some(())
}

fn parse(d: &[u8]) -> Option<Song> {
    let start = d.windows(4).position(|w| w == b"MThd")?; // also finds it inside RIFF (.rmi) files
    let d = &d[start..];
    let be32 = |p: usize| d.get(p..p + 4).map(|b| u32::from_be_bytes(b.try_into().unwrap()) as usize);
    let division = u16::from_be_bytes(d.get(12..14)?.try_into().unwrap());
    let mut p = 8 + be32(4)?;
    let mut raw = Vec::new();
    while let Some(len) = be32(p + 4) {
        let end = (p + 8 + len).min(d.len());
        if &d[p..p + 4] == b"MTrk" {
            let _ = read_track(&d[p + 8..end], &mut raw);
        }
        p = end;
    }
    raw.sort_by_key(|e| e.0);

    // microseconds per tick = tempo / div
    let (mut tempo, div, smpte) = if division & 0x8000 != 0 {
        let fps = u64::from((division >> 8) as u8 as i8 as i32 as u32).wrapping_neg() & 0xFF;
        (1_000_000, (fps * u64::from(division & 0xFF)).max(1), true)
    } else {
        (500_000, u64::from(division).max(1), false)
    };
    let (mut last, mut num) = (0, 0u64);
    let mut events = Vec::with_capacity(raw.len());
    for (tick, ev) in raw {
        num += (tick - last) * tempo;
        last = tick;
        match ev {
            Raw::Tempo(t) if !smpte => tempo = u64::from(t),
            Raw::Msg(m) => events.push((num / div, m)),
            _ => (),
        }
    }
    let length = num / div;
    (!events.is_empty() && length > 0).then_some(Song { events, length })
}

impl MidiHandle {
    pub fn new(file: Box<[u8]>, id: i32) -> Option<Self> {
        let length_ns = u128::from(parse(&file)?.length) * 1000;
        Some(Self { file: file.into(), id, length_ns })
    }
}

enum Command {
    Play { #[cfg(target_os = "android")] file: Arc<[u8]>, song: Song, params: Arc<SoundParams>, looping: bool },
    Stop,
}

/// The thread that plays the music is started with the first song.
#[derive(Default)]
pub struct MidiPlayer(Option<mpsc::Sender<Command>>);

impl MidiPlayer {
    pub fn play(&mut self, handle: &MidiHandle, params: Arc<SoundParams>, looping: bool) {
        if let Some(song) = parse(&handle.file) {
            let sender = self.0.get_or_insert_with(|| {
                let (tx, rx) = mpsc::channel();
                std::thread::spawn(move || run(rx));
                tx
            });
            let _ = sender.send(Command::Play {
                #[cfg(target_os = "android")]
                file: handle.file.clone(),
                song,
                params,
                looping,
            });
        }
    }

    pub fn stop(&self) {
        if let Some(sender) = &self.0 {
            let _ = sender.send(Command::Stop);
        }
    }
}

#[cfg(target_os = "android")]
fn run(rx: mpsc::Receiver<Command>) {
    use crate::android_main::Music;
    use std::time::Duration;

    let Some(mut out) = Music::open() else {
        eprintln!("Warning: no MIDI player, MIDI music will be silent");
        while rx.recv().is_ok() {}
        return
    };
    // the volume of the song that is playing: it can change at any moment
    let mut playing: Option<(Arc<SoundParams>, f32)> = None;
    loop {
        let command = match rx.recv_timeout(Duration::from_millis(if playing.is_some() { 30 } else { 1000 })) {
            Ok(c) => Some(c),
            Err(mpsc::RecvTimeoutError::Timeout) => None,
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        };
        // only the last one matters
        match rx.try_iter().last().or(command) {
            Some(Command::Play { file, params, looping, song: _ }) => {
                let gain = f32::from_bits(params.volume.load(Ordering::Acquire));
                out.play(&file, looping, gain);
                playing = Some((params, gain));
            },
            Some(Command::Stop) => {
                if playing.take().is_some() {
                    out.stop();
                }
            },
            None => {
                if let Some((params, gain)) = &mut playing {
                    let now = f32::from_bits(params.volume.load(Ordering::Acquire));
                    if now != *gain {
                        *gain = now;
                        out.set_volume(now);
                    }
                }
            },
        }
    }
    out.stop();
}

#[cfg(not(any(windows, target_os = "android")))]
fn run(rx: mpsc::Receiver<Command>) {
    while rx.recv().is_ok() {}
}

#[cfg(windows)]
fn run(rx: mpsc::Receiver<Command>) {
    use std::time::{Duration, Instant};

    let Some(mut out) = win::Out::open() else {
        eprintln!("Warning: no MIDI output device, MIDI music will be silent");
        while rx.recv().is_ok() {}
        return
    };
    let mut next = rx.recv().ok();
    while let Some(cmd) = next.take() {
        out.silence();
        if let Command::Play { song, params, looping } = cmd {
            let gain = || f32::from_bits(params.volume.load(Ordering::Acquire));
            let mut start = Instant::now();
            let mut index = 0;
            out.set_gain(gain());
            loop {
                match rx.try_recv() {
                    Ok(c) => {
                        next = Some(c);
                        break
                    },
                    Err(mpsc::TryRecvError::Disconnected) => break,
                    Err(mpsc::TryRecvError::Empty) => (),
                }
                out.set_gain(gain());
                let now = start.elapsed().as_micros() as u64;
                while let Some((time, msg)) = song.events.get(index).filter(|e| e.0 <= now) {
                    let _ = time;
                    match msg {
                        Msg::Short(m) => out.short(*m),
                        Msg::SysEx(data) => out.sysex(data),
                    }
                    index += 1;
                }
                let target = match song.events.get(index) {
                    Some(e) => e.0,
                    None if now < song.length => song.length,
                    None if looping => {
                        out.silence();
                        start += Duration::from_micros(song.length);
                        index = 0;
                        continue
                    },
                    None => break,
                };
                std::thread::sleep(Duration::from_micros(target.saturating_sub(now).min(10_000)));
            }
            if next.is_some() {
                continue
            }
            out.silence();
        }
        next = rx.recv().ok();
    }
}

#[cfg(windows)]
mod win {
    use std::{ffi::c_void, mem, ptr};

    #[repr(C)]
    struct MidiHdr {
        data: *mut u8,
        buffer_length: u32,
        bytes_recorded: u32,
        user: usize,
        flags: u32,
        next: *mut c_void,
        reserved: usize,
        offset: u32,
        reserved2: [usize; 8],
    }

    #[link(name = "winmm")]
    extern "system" {
        fn midiOutOpen(out: *mut *mut c_void, id: u32, callback: usize, instance: usize, flags: u32) -> u32;
        fn midiOutClose(out: *mut c_void) -> u32;
        fn midiOutShortMsg(out: *mut c_void, msg: u32) -> u32;
        fn midiOutPrepareHeader(out: *mut c_void, hdr: *mut MidiHdr, size: u32) -> u32;
        fn midiOutUnprepareHeader(out: *mut c_void, hdr: *mut MidiHdr, size: u32) -> u32;
        fn midiOutLongMsg(out: *mut c_void, hdr: *mut MidiHdr, size: u32) -> u32;
    }

    const MIDI_MAPPER: u32 = u32::MAX;
    const MHDR_DONE: u32 = 1;

    /// The synthesizer has no reliable volume of its own, so each channel's volume is scaled.
    pub struct Out {
        handle: *mut c_void,
        volumes: [u8; 16],
        gain: f32,
    }

    impl Out {
        pub fn open() -> Option<Self> {
            let mut handle = ptr::null_mut();
            let ok = unsafe { midiOutOpen(&mut handle, MIDI_MAPPER, 0, 0, 0) } == 0;
            ok.then_some(Self { handle, volumes: [100; 16], gain: 1.0 })
        }

        fn send(&self, m: [u8; 3]) {
            unsafe { midiOutShortMsg(self.handle, u32::from_le_bytes([m[0], m[1], m[2], 0])) };
        }

        fn send_volume(&self, channel: usize) {
            // a channel's amplitude goes with the square of its volume
            let v = (f32::from(self.volumes[channel]) * self.gain.sqrt()).round() as u8;
            self.send([0xB0 | channel as u8, 7, v.min(127)]);
        }

        pub fn set_gain(&mut self, gain: f32) {
            if gain != self.gain {
                self.gain = gain;
                (0..16).for_each(|c| self.send_volume(c));
            }
        }

        pub fn short(&mut self, m: [u8; 3]) {
            if m[0] & 0xF0 == 0xB0 && m[1] == 7 {
                self.volumes[usize::from(m[0] & 0xF)] = m[2];
                self.send_volume(usize::from(m[0] & 0xF));
            } else {
                self.send(m);
            }
        }

        pub fn sysex(&mut self, data: &[u8]) {
            let mut data = data.to_vec();
            let size = mem::size_of::<MidiHdr>() as u32;
            unsafe {
                let mut hdr: MidiHdr = mem::zeroed();
                hdr.data = data.as_mut_ptr();
                hdr.buffer_length = data.len() as u32;
                hdr.bytes_recorded = data.len() as u32;
                let hdr = Box::into_raw(Box::new(hdr));
                if midiOutPrepareHeader(self.handle, hdr, size) == 0 {
                    if midiOutLongMsg(self.handle, hdr, size) == 0 {
                        for _ in 0..200 {
                            if ptr::read_volatile(ptr::addr_of!((*hdr).flags)) & MHDR_DONE != 0 {
                                break
                            }
                            std::thread::sleep(std::time::Duration::from_millis(1));
                        }
                    }
                    if midiOutUnprepareHeader(self.handle, hdr, size) != 0 {
                        // still in use by the driver: leak it instead of freeing it
                        mem::forget(data);
                        return
                    }
                }
                drop(Box::from_raw(hdr));
            }
            // GM and GS resets put every channel back to its default volume
            if matches!(data.as_slice(), [0xF0, 0x7E, _, 9, ..] | [0xF0, 0x41, _, 0x42, 0x12, 0x40, 0, 0x7F, ..]) {
                self.volumes = [100; 16];
                (0..16).for_each(|c| self.send_volume(c));
            }
        }

        /// Cuts every note and leaves the channels as a new song expects them.
        pub fn silence(&mut self) {
            self.volumes = [100; 16];
            for c in 0..16u8 {
                for (control, value) in [(120, 0), (123, 0), (121, 0), (0, 0), (32, 0), (10, 64), (91, 40), (93, 0)] {
                    self.send([0xB0 | c, control, value]);
                }
                self.send([0xC0 | c, 0, 0]);
                self.send([0xE0 | c, 0, 64]);
                self.send_volume(usize::from(c));
            }
        }
    }

    impl Drop for Out {
        fn drop(&mut self) {
            self.silence();
            unsafe { midiOutClose(self.handle) };
        }
    }
}
