use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};

const HEADER_LEN: usize = 48;

/// Present a conventional fmt chunk followed by a JUNK chunk to the decoder.
/// VOICE recorders put padding *inside* fmt, which Symphonia 0.5 doesn't skip
/// for IMA ADPCM. The read-time overlay keeps every file offset unchanged and
/// leaves the archived WAV byte-for-byte intact.
pub(super) struct WavInput {
    file: File,
    position: u64,
    header: Option<[u8; HEADER_LEN]>,
}

impl WavInput {
    pub(super) fn new(mut file: File) -> io::Result<Self> {
        let mut head = [0; HEADER_LEN];
        let header = match file.read_exact(&mut head) {
            Ok(()) => normalize(&mut head).then_some(head),
            Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => None,
            Err(e) => return Err(e),
        };
        file.rewind()?;
        Ok(Self {
            file,
            position: 0,
            header,
        })
    }
}

fn normalize(head: &mut [u8; HEADER_LEN]) -> bool {
    if &head[..4] != b"RIFF"
        || &head[8..16] != b"WAVEfmt "
        || head[20..22] != 0x0011u16.to_le_bytes() // IMA ADPCM
        || head[36..38] != 2u16.to_le_bytes() // standard extension size
        || head[40..] != [0; 8]
    {
        return false;
    }
    let fmt_len = u32::from_le_bytes(head[16..20].try_into().unwrap());
    let Some(junk_len) = fmt_len.checked_sub(20 + 8) else {
        return false;
    };
    head[16..20].copy_from_slice(&20u32.to_le_bytes());
    head[40..44].copy_from_slice(b"JUNK");
    head[44..48].copy_from_slice(&junk_len.to_le_bytes());
    true
}

impl Read for WavInput {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let count = self.file.read(buf)?;
        if let Some(header) = &self.header {
            if self.position < HEADER_LEN as u64 {
                let start = self.position as usize;
                let patched = count.min(HEADER_LEN - start);
                buf[..patched].copy_from_slice(&header[start..start + patched]);
            }
        }
        self.position += count as u64;
        Ok(count)
    }
}

impl Seek for WavInput {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        self.position = self.file.seek(pos)?;
        Ok(self.position)
    }
}
