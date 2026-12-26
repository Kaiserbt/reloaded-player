//! Reloaded Player: the file of a quick save state.
//!
//! ```text
//! "RPESTADO"            8 bytes
//! format                u32, FORMAT
//! length of the header  u32
//! header                UTF-8 text, "name=value" lines
//! state                 as `SaveState::write_body` leaves it
//! ```
//! States from before v1.19.4 have only the last part. The launcher reads the header too (saves.rs).

use crate::game::{
    relink::Place,
    savestate::{Buffer, ReadError, SaveState, WriteError},
};
use byteorder::{ReadBytesExt, WriteBytesExt, LE};
use std::{
    collections::BTreeSet,
    fs::File,
    io::{self, Read, Write},
    path::Path,
};

const MAGIC: &[u8; 8] = b"RPESTADO";
/// Raise it when `SaveState`, or anything inside it, changes: states of another format are refused
/// with a message, instead of being read wrong. There is a test to remember it.
pub const FORMAT: u32 = 1;
const MAX_HEADER: u32 = 1 << 20;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Header {
    /// Fingerprint of the exe and mod packages that made it.
    pub game: u64,
    /// Fingerprint of what the emulator changes in the game's code.
    pub engine: u64,
    /// "10.25", or nothing if it isn't the mod.
    pub version: String,
    pub room: String,
    pub battle: bool,
    /// Code that the game had changed since it started (see relink.rs).
    pub changes: BTreeSet<Place>,
    /// CRC-32 of the state.
    pub crc: u32,
}

#[derive(Debug)]
pub enum Error {
    /// Made by an emulator with another format.
    Format(u32),
    Damaged,
    Read(ReadError),
}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        match e.kind() {
            io::ErrorKind::UnexpectedEof => Self::Damaged,
            _ => Self::Read(ReadError::IOErr(e)),
        }
    }
}

impl Header {
    fn to_text(&self) -> String {
        let line = |s: &str| s.replace(['\r', '\n'], " ");
        let changes: Vec<String> = self.changes.iter().map(|p| p.to_text()).collect();
        format!(
            "juego={:016x}\nmotor={:016x}\nversion={}\nsala={}\ncombate={}\ncambios={}\ncrc={:08x}\n",
            self.game,
            self.engine,
            line(&self.version),
            line(&self.room),
            u8::from(self.battle),
            changes.join(","),
            self.crc,
        )
    }

    fn from_text(text: &str) -> Option<Self> {
        let get = |name: &str| text.lines().find_map(|l| l.strip_prefix(name)?.strip_prefix('='));
        let changes = get("cambios")?.split(',').filter(|c| !c.is_empty());
        Some(Self {
            game: u64::from_str_radix(get("juego")?, 16).ok()?,
            engine: u64::from_str_radix(get("motor")?, 16).ok()?,
            version: get("version")?.into(),
            room: get("sala")?.into(),
            battle: get("combate")? == "1",
            changes: changes.map(Place::from_text).collect::<Option<_>>()?,
            crc: u32::from_str_radix(get("crc")?, 16).ok()?,
        })
    }
}

/// Reads up to where the state starts. None: an old one, which starts right away.
pub fn read_header(file: &mut impl Read) -> Result<(Option<Header>, Vec<u8>), Error> {
    let mut magic = [0; 8];
    file.read_exact(&mut magic)?;
    if &magic != MAGIC {
        return Ok((None, magic.into())) // these bytes are part of the state
    }
    let format = file.read_u32::<LE>()?;
    if format != FORMAT {
        return Err(Error::Format(format))
    }
    let length = file.read_u32::<LE>()?;
    if length > MAX_HEADER {
        return Err(Error::Damaged)
    }
    let mut text = vec![0; length as usize];
    file.read_exact(&mut text)?;
    let header = std::str::from_utf8(&text).ok().and_then(Header::from_text).ok_or(Error::Damaged)?;
    Ok((Some(header), Vec::new()))
}

pub fn header_of(path: &Path) -> Result<Option<Header>, Error> {
    Ok(read_header(&mut File::open(path)?)?.0)
}

pub fn read(path: &Path) -> Result<(Option<Header>, SaveState), Error> {
    let mut file = File::open(path)?;
    let (header, mut body) = read_header(&mut file)?;
    file.read_to_end(&mut body)?;
    if header.as_ref().map_or(false, |h| h.crc != crc32fast::hash(&body)) {
        return Err(Error::Damaged)
    }
    // an old state has nothing to tell whether it's damaged: reading it could go wrong in any way
    std::panic::catch_unwind(|| SaveState::read_body(&body))
        .map_err(|_| Error::Damaged)?
        .map(|state| (header, state))
        .map_err(Error::Read)
}

pub fn write(path: &Path, mut header: Header, state: &SaveState) -> Result<(), WriteError> {
    let mut body = Vec::new();
    state.write_body(&mut body, &mut Buffer::new())?;
    header.crc = crc32fast::hash(&body);
    let text = header.to_text();
    let mut file = File::create(path).map_err(WriteError::IOErr)?;
    let mut save = || {
        file.write_all(MAGIC)?;
        file.write_u32::<LE>(FORMAT)?;
        file.write_u32::<LE>(text.len() as u32)?;
        file.write_all(text.as_bytes())?;
        file.write_all(&body)?;
        file.sync_all() // it is about to replace the state from before
    };
    save().map_err(WriteError::IOErr)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header() -> Header {
        Header {
            game: 0xFEDC_BA98_7654_3210,
            engine: 7,
            version: "10.25".into(),
            room: "PuebloAlba".into(),
            battle: true,
            changes: [Place::Event(3, 2, 6), Place::Room(14)].into(),
            crc: 0xF000_0001,
        }
    }

    fn file(format: u32, length: Option<u32>, text: &str) -> Vec<u8> {
        let mut out = MAGIC.to_vec();
        out.extend(format.to_le_bytes());
        out.extend(length.unwrap_or(text.len() as u32).to_le_bytes());
        out.extend(text.as_bytes());
        out
    }

    #[test]
    fn header_and_back() {
        let bytes = file(FORMAT, None, &header().to_text());
        assert_eq!(read_header(&mut bytes.as_slice()).unwrap(), (Some(header()), Vec::new()));
        // cut anywhere: an error, never a crash
        for n in 0..bytes.len() {
            assert!(matches!(read_header(&mut &bytes[..n]), Err(Error::Damaged)), "{n}");
        }
    }

    #[test]
    fn what_cannot_be_used_is_refused() {
        let text = header().to_text();
        assert!(matches!(read_header(&mut file(FORMAT + 1, None, "x").as_slice()), Err(Error::Format(f)) if f == FORMAT + 1));
        assert!(matches!(read_header(&mut file(FORMAT, Some(u32::MAX), &text).as_slice()), Err(Error::Damaged)));
        assert!(matches!(read_header(&mut file(FORMAT, None, "juego=1\n").as_slice()), Err(Error::Damaged)));
        let old = [5u8, 0, 0, 0, 0, 0, 0, 0, 1, 2];
        assert_eq!(read_header(&mut old.as_slice()).unwrap(), (None, old[..8].to_vec()));
    }

    #[test]
    fn a_damaged_state_is_an_error() {
        // says it is huge: the memory isn't reserved
        let mut huge = u64::MAX.to_le_bytes().to_vec();
        huge.extend([0x10, b'a']);
        let mut noise = 5000u64.to_le_bytes().to_vec();
        noise.extend((0..3000u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8));
        for bytes in [&huge[..], &noise, &noise[..8], &noise[..3], &[]] {
            assert!(SaveState::read_body(bytes).is_err());
        }
    }

    /// If this fails, what a state holds may have changed. If it did, raise FORMAT (older states will be
    /// refused) or teach `read` to understand them; then put the new number here.
    #[test]
    fn format_goes_with_the_contents() {
        let parts = [
            (include_str!("savestate.rs"), "pub struct SaveState {"),
            (include_str!("../game.rs"), "pub struct RoomState {"),
            (include_str!("../game.rs"), "pub struct Assets {"),
            (include_str!("../instance.rs"), "pub struct Instance {"),
            (include_str!("../render.rs"), "pub struct RendererState {"),
            (include_str!("../gml/runtime.rs"), "pub enum Instruction {"),
            (include_str!("../gml/runtime.rs"), "pub enum Node {"),
            (include_str!("../gml/compiler.rs"), "pub struct Compiler {"),
        ];
        let mark = parts.iter().fold(0, |mark, (source, start)| {
            let source = source.replace('\r', "");
            let part = &source[source.find(start).unwrap()..];
            crate::game::relink::fingerprint(mark, part[..part.find("\n}").unwrap()].as_bytes())
        });
        // the GML functions are saved by position
        let names: Vec<&str> = crate::gml::mappings::FUNCTIONS.keys().copied().collect();
        let mark = crate::game::relink::fingerprint(mark, names.join(",").as_bytes());
        assert_eq!((FORMAT, mark), (1, 2164013133344519884));
    }
}
