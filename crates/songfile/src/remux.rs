use std::fs::File;
use std::io::{BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::Path;

use matroska_demuxer::{Frame, MatroskaFile, TrackType};
use ogg::{PacketReader, PacketWriteEndInfo, PacketWriter};
use sha2::{Digest, Sha256};

use crate::{Error, Result};

/// Opus counts time in 48 kHz samples whatever the original rate was.
const SAMPLES_PER_MS: u32 = 48;
/// A new page every second of audio, so seeking stays exact.
const PAGE_SAMPLES: u64 = 48_000;

/// Moves the Opus audio of the WebM file `from` into the new Ogg file `to`, unchanged.
///
/// The encoder's padding after the last sound (under 20 ms of silence) is kept: a
/// player skips it in WebM, and here it only makes the file that much longer.
pub fn webm_to_opus(from: &Path, to: &Path) -> Result<()> {
    let bad = |e: &dyn std::fmt::Display| Error::Unsupported(e.to_string());
    let mut mkv = MatroskaFile::open(BufReader::new(File::open(from)?)).map_err(|e| bad(&e))?;
    let track = mkv
        .tracks()
        .iter()
        .find(|t| t.track_type() == TrackType::Audio)
        .ok_or_else(|| Error::Unsupported("no audio track".into()))?;
    if track.codec_id() != "A_OPUS" || track.content_encodings().is_some() {
        return Err(Error::Unsupported(format!("codec {}", track.codec_id())));
    }
    let number = track.track_number().get();
    // WebM keeps the exact header an Ogg file starts with.
    let head = track
        .codec_private()
        .filter(|h| h.len() >= 19 && h.starts_with(b"OpusHead"))
        .ok_or_else(|| Error::Unsupported("no Opus header".into()))?
        .to_vec();

    let mut out = PacketWriter::new(BufWriter::new(File::create(to)?));
    // One stream per file, so any fixed serial will do.
    let serial = 1;
    out.write_packet(head, serial, PacketWriteEndInfo::EndPage, 0)?;
    let mut comments = b"OpusTags".to_vec();
    let vendor = b"Xendale";
    comments.extend((vendor.len() as u32).to_le_bytes());
    comments.extend(vendor);
    comments.extend(0u32.to_le_bytes());
    out.write_packet(comments, serial, PacketWriteEndInfo::EndPage, 0)?;

    let mut frame = Frame::default();
    let mut waiting: Option<Vec<u8>> = None;
    let (mut samples, mut page_start) = (0u64, 0u64);
    while mkv.next_frame(&mut frame).map_err(|e| bad(&e))? {
        if frame.track != number {
            continue;
        }
        // The last packet must be marked as such, so each one waits for the next.
        if let Some(packet) = waiting.take() {
            samples += u64::from(packet_samples(&packet)?);
            let end = if samples - page_start >= PAGE_SAMPLES {
                page_start = samples;
                PacketWriteEndInfo::EndPage
            } else {
                PacketWriteEndInfo::NormalPacket
            };
            out.write_packet(packet, serial, end, samples)?;
        }
        waiting = Some(std::mem::take(&mut frame.data));
    }
    let last = waiting.ok_or_else(|| Error::Unsupported("no audio".into()))?;
    samples += u64::from(packet_samples(&last)?);
    out.write_packet(last, serial, PacketWriteEndInfo::EndStream, samples)?;
    let mut file = out.into_inner();
    file.flush()?;
    file.get_ref().sync_all()?;
    Ok(())
}

/// How long an Opus packet plays, in 48 kHz samples (RFC 6716, section 3.1).
fn packet_samples(packet: &[u8]) -> Result<u32> {
    let toc = *packet
        .first()
        .ok_or_else(|| Error::Unsupported("empty Opus packet".into()))?;
    let config = toc >> 3;
    let tenths_of_ms = match config {
        0..=11 => [100, 200, 400, 600][usize::from(config % 4)],
        12..=15 => [100, 200][usize::from(config % 2)],
        _ => [25, 50, 100, 200][usize::from(config % 4)],
    };
    let frames = match toc & 3 {
        0 => 1,
        1 | 2 => 2,
        _ => u32::from(
            packet
                .get(1)
                .ok_or_else(|| Error::Unsupported("cut Opus packet".into()))?
                & 0x3f,
        ),
    };
    Ok(frames * tenths_of_ms * SAMPLES_PER_MS / 10)
}

/// [`audio_digest`], or the whole file's digest when its audio can't be told apart from
/// the rest. Fails only when the file can't be read.
pub fn fingerprint(path: &Path) -> Result<[u8; 32]> {
    if let Ok(audio) = audio_digest(path) {
        return Ok(audio);
    }
    let mut file = File::open(path)?;
    let mut hash = Sha256::new();
    let mut part = vec![0; 64 * 1024];
    loop {
        match file.read(&mut part)? {
            // Reading may have failed for a moment only: that isn't different audio.
            0 => return Ok(audio_digest(path).unwrap_or_else(|_| hash.finalize().into())),
            n => hash.update(&part[..n]),
        }
    }
}

/// SHA-256 of the audio alone: the same before and after [`webm_to_opus`] and
/// [`crate::write_tags`]. Knows WebM, Ogg Opus and M4A.
pub fn audio_digest(path: &Path) -> Result<[u8; 32]> {
    let mut file = BufReader::new(File::open(path)?);
    let mut start = [0u8; 12];
    file.read_exact(&mut start)?;
    file.rewind()?;
    let mut hash = Sha256::new();
    if start.starts_with(b"OggS") {
        let mut packets = PacketReader::new(file);
        let mut n = 0;
        while let Some(p) = packets
            .read_packet()
            .map_err(|e| Error::Unsupported(e.to_string()))?
        {
            // The first two hold the header and the tags.
            if n >= 2 {
                hash.update((p.data.len() as u64).to_le_bytes());
                hash.update(&p.data);
            }
            n += 1;
        }
        if n < 3 {
            return Err(Error::Unsupported("no audio".into()));
        }
    } else if start.starts_with(&[0x1a, 0x45, 0xdf, 0xa3]) {
        let bad = |e: matroska_demuxer::DemuxError| Error::Unsupported(e.to_string());
        let mut mkv = MatroskaFile::open(file).map_err(bad)?;
        let number = mkv
            .tracks()
            .iter()
            .find(|t| t.track_type() == TrackType::Audio)
            .map(|t| t.track_number().get());
        let mut frame = Frame::default();
        while mkv.next_frame(&mut frame).map_err(bad)? {
            if Some(frame.track) == number {
                hash.update((frame.data.len() as u64).to_le_bytes());
                hash.update(&frame.data);
            }
        }
    } else if &start[4..8] == b"ftyp" {
        hash_media_boxes(&mut file, &mut hash)?;
    } else {
        return Err(Error::Unsupported("unknown container".into()));
    }
    Ok(hash.finalize().into())
}

/// MP4 keeps the audio in `mdat` boxes; everything else is description.
fn hash_media_boxes(file: &mut (impl Read + Seek), hash: &mut Sha256) -> Result<()> {
    let len = file.seek(SeekFrom::End(0))?;
    let mut at = 0;
    let mut found = false;
    while at + 8 <= len {
        file.seek(SeekFrom::Start(at))?;
        let mut h = [0u8; 8];
        file.read_exact(&mut h)?;
        let (mut size, mut header) = (
            u64::from(u32::from_be_bytes([h[0], h[1], h[2], h[3]])),
            8u64,
        );
        if size == 1 {
            let mut big = [0u8; 8];
            file.read_exact(&mut big)?;
            size = u64::from_be_bytes(big);
            header = 16;
        } else if size == 0 {
            size = len - at;
        }
        let end = at.checked_add(size).filter(|e| *e <= len && size >= header);
        let Some(end) = end else {
            return Err(Error::Unsupported("cut MP4 file".into()));
        };
        if &h[4..8] == b"mdat" {
            found = true;
            std::io::copy(&mut file.by_ref().take(size - header), hash)?;
        }
        at = end;
    }
    if !found {
        return Err(Error::Unsupported("no audio".into()));
    }
    Ok(())
}
