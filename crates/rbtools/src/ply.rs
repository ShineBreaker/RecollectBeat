//! Reader for the arcade chart format (`.ply`).
//!
//! The layout is established from the data itself (all 2315 shipped files parse to their exact end)
//! and from the reference simulator's reader, and is documented in `docs/chart-format.md`. Every
//! reserved byte is expected to be zero; a non-zero one is reported, not ignored, so a format change
//! cannot slip through silently (contract F12).

use rbchart::{BpmChange, Chart, Note, SoPoint};

const HEADER_SIZE: usize = 44;

struct Reader<'a> {
    d: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn new(d: &'a [u8]) -> Self {
        Reader { d, pos: 0 }
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        if self.pos + n > self.d.len() {
            return Err(format!(
                "unexpected end of file at {} (needed {} bytes, {} left)",
                self.pos,
                n,
                self.d.len().saturating_sub(self.pos)
            ));
        }
        let s = &self.d[self.pos..self.pos + n];
        self.pos += n;
        Ok(s)
    }

    fn u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }

    fn u16(&mut self) -> Result<u16, String> {
        let b = self.take(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }

    fn i16(&mut self) -> Result<i16, String> {
        Ok(self.u16()? as i16)
    }

    fn u32(&mut self) -> Result<u32, String> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn i32(&mut self) -> Result<i32, String> {
        Ok(self.u32()? as i32)
    }

    fn f32(&mut self) -> Result<f32, String> {
        Ok(f32::from_bits(self.u32()?))
    }

    /// Skip reserved bytes, remembering any that are not zero.
    fn reserved(&mut self, n: usize, at: &str, dirty: &mut Vec<String>) -> Result<(), String> {
        let b = self.take(n)?;
        if let Some(i) = b.iter().position(|x| *x != 0) {
            let mut hex = String::new();
            for x in b {
                hex.push_str(&format!("{x:02x}"));
            }
            dirty.push(format!("{at}: reserved byte {i} is not zero (bytes {hex})"));
        }
        Ok(())
    }
}

/// Parse one arcade chart file.
pub fn parse_ply(bytes: &[u8]) -> Result<Chart, String> {
    let mut r = Reader::new(bytes);
    if bytes.len() < HEADER_SIZE {
        return Err(format!(
            "file is only {} bytes, header needs {HEADER_SIZE}",
            bytes.len()
        ));
    }
    let mut dirty = Vec::new();
    let header = r.u32()?;
    let format_type = r.u8()? as u32;
    r.reserved(11, "header", &mut dirty)?;
    let startbpm = r.f32()? as f64;
    let length = r.u32()?;
    r.reserved(4, "header", &mut dirty)?;
    let numnotes = r.u16()? as u32;
    let numbpmchanges = r.u16()? as u32;
    let numgeneratednotes = r.u16()? as u32;
    r.reserved(2, "header", &mut dirty)?;
    let numsopoints = r.u16()? as u32;
    r.reserved(6, "header", &mut dirty)?;

    let mut notes = Vec::with_capacity(numnotes as usize);
    for i in 0..numnotes {
        let at = format!("note {i}");
        let starttime = r.i32()?;
        let flytime = r.i32()?;
        let id = r.u16()?;
        let source = r.i16()? as i32;
        let numreflectnotes = r.u16()?;
        let mut reflectnotes = Vec::with_capacity(numreflectnotes as usize);
        for _ in 0..numreflectnotes {
            reflectnotes.push(r.u16()?);
        }
        let numalsoreflectednotes = r.u8()? as i32;
        let side = r.u8()?;
        let istop = r.u8()?;
        let kind = r.u8()?;
        let lolength = r.u16()?;
        let position = r.i16()?;
        let isset = r.u8()?;
        r.reserved(3, &at, &mut dirty)?;
        let magicnumber = r.u8()?;
        // 11 bytes follow: three zero, then the undocumented byte, then seven zero (all 1.8M notes)
        r.reserved(3, &at, &mut dirty)?;
        let param36 = r.u8()?;
        r.reserved(7, &at, &mut dirty)?;
        let (chainlastid, chainnextid, chainid, chaindeltatime) = if magicnumber & 0x08 != 0 {
            let a = r.i16()? as i32;
            let b = r.i16()? as i32;
            let c = r.i16()? as i32;
            let e = r.i16()? as i32;
            r.reserved(4, &at, &mut dirty)?;
            (a, b, c, e)
        } else {
            (-1, -1, 0, 0)
        };
        notes.push(Note {
            starttime,
            flytime,
            id,
            source,
            numreflectnotes,
            reflectnotes,
            numalsoreflectednotes,
            side,
            istop,
            kind,
            lolength,
            position,
            isset,
            magicnumber,
            param36,
            chainlastid,
            chainnextid,
            chainid,
            chaindeltatime,
        });
    }

    let mut bpmchanges = Vec::with_capacity(numbpmchanges as usize);
    for i in 0..numbpmchanges {
        let at = format!("event {i}");
        let kind = r.u16()?;
        let id = r.u16()?;
        let time = r.i32()?;
        r.reserved(4, &at, &mut dirty)?;
        // a constant word: 3 in every one of the 11,562 shipped records
        let tag = r.u32()?;
        if tag != 3 {
            dirty.push(format!("{at}: word at offset 12 is {tag}, expected 3"));
        }
        let event = r.f32()? as f64;
        r.reserved(16, &at, &mut dirty)?;
        bpmchanges.push(BpmChange {
            kind,
            id,
            time,
            event,
        });
    }

    let mut sopoints = Vec::with_capacity(numsopoints as usize);
    for i in 0..numsopoints {
        let at = format!("so point {i}");
        let noteid = r.u16()?;
        let id = r.u16()?;
        // the arcade record is noteid, id, starttime, flytime, flags (the last three 32-bit each);
        // the community file keeps the flags under the key `position` (the reference simulator's
        // name for it), so that is the key we write too
        let starttime = r.i32()?;
        let flytime = r.i32()?;
        let flags = r.u32()?;
        if flags > 0xFFFF {
            dirty.push(format!(
                "{at}: flags word {flags:#x} does not fit the community format"
            ));
        }
        sopoints.push(SoPoint {
            noteid,
            id,
            flags: flags as u16,
            starttime,
            flytime,
        });
    }

    // The file ends here; anything after the last record must be zero padding.
    if r.pos != bytes.len() {
        let rest = &bytes[r.pos..];
        if rest.iter().any(|b| *b != 0) {
            return Err(format!(
                "{} trailing bytes after the last record and they are not zero (first non-zero at {})",
                rest.len(),
                r.pos + rest.iter().position(|b| *b != 0).unwrap_or(0)
            ));
        }
    }
    if !dirty.is_empty() {
        return Err(format!(
            "reserved bytes are not zero:\n{}",
            dirty.join("\n")
        ));
    }

    let chart = Chart {
        header,
        format_type,
        startbpm,
        length,
        numnotes,
        numbpmchanges,
        numgeneratednotes,
        numsopoints,
        notes,
        bpmchanges,
        sopoints,
    };
    let problems = chart.validate();
    if problems.is_empty() {
        Ok(chart)
    } else {
        Err(format!(
            "chart validation failed after parsing:\n{problems}"
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A minimal chart with one tap per side, one long note with an SO point and a chain pair, so
    /// every branch of the reader is exercised.
    fn build_chart() -> Vec<u8> {
        let mut b = Vec::new();
        let put_u8 = |b: &mut Vec<u8>, v: u8| b.push(v);
        let put_u16 = |b: &mut Vec<u8>, v: u16| b.extend_from_slice(&v.to_le_bytes());
        let put_i32 = |b: &mut Vec<u8>, v: i32| b.extend_from_slice(&v.to_le_bytes());
        let put_f32 = |b: &mut Vec<u8>, v: f32| b.extend_from_slice(&v.to_le_bytes());
        // header
        b.extend_from_slice(&rbchart::HEADER_MAGIC.to_le_bytes());
        put_u8(&mut b, 20);
        b.extend_from_slice(&[0u8; 11]);
        put_f32(&mut b, 180.0);
        put_i32(&mut b, 100_000);
        b.extend_from_slice(&[0u8; 4]);
        put_u16(&mut b, 4); // notes
        put_u16(&mut b, 1); // bpm changes
        put_u16(&mut b, 3); // generated (notes 0, 2, 3 carry magic 0x10)
        b.extend_from_slice(&[0u8; 2]);
        put_u16(&mut b, 1); // so points
        b.extend_from_slice(&[0u8; 6]);
        // note 0: source tap, side 1, position 3, magic 0x10, long? no
        put_i32(&mut b, -100);
        put_i32(&mut b, 1_000);
        put_u16(&mut b, 0);
        put_u16(&mut b, 0xFFFF); // source -1
        put_u16(&mut b, 0); // reflectnotes
        put_u8(&mut b, 0);
        put_u8(&mut b, 1);
        put_u8(&mut b, 0);
        put_u8(&mut b, 0); // tap
        put_u16(&mut b, 0); // lolength
        put_u16(&mut b, 3);
        put_u8(&mut b, 0);
        b.extend_from_slice(&[0u8; 3]);
        put_u8(&mut b, 0x10);
        b.extend_from_slice(&[0u8; 3]);
        put_u8(&mut b, 24); // undocumented byte
        b.extend_from_slice(&[0u8; 7]);
        // note 1: reflected tap of note 0, side 0
        put_i32(&mut b, 900);
        put_i32(&mut b, 1_000);
        put_u16(&mut b, 1);
        put_u16(&mut b, 0); // source note 0
        put_u16(&mut b, 0);
        put_u8(&mut b, 0);
        put_u8(&mut b, 0);
        put_u8(&mut b, 0);
        put_u8(&mut b, 0);
        put_u16(&mut b, 0);
        put_u16(&mut b, 3);
        put_u8(&mut b, 0);
        b.extend_from_slice(&[0u8; 3]);
        put_u8(&mut b, 0x40);
        b.extend_from_slice(&[0u8; 11]);
        // note 2: long note (type 1) with a chain extension
        put_i32(&mut b, 0);
        put_i32(&mut b, 1_000);
        put_u16(&mut b, 2);
        put_u16(&mut b, 0xFFFF);
        put_u16(&mut b, 0);
        put_u8(&mut b, 0);
        put_u8(&mut b, 1);
        put_u8(&mut b, 0);
        put_u8(&mut b, 1); // long
        put_u16(&mut b, 500);
        put_u16(&mut b, 1);
        put_u8(&mut b, 0);
        b.extend_from_slice(&[0u8; 3]);
        put_u8(&mut b, 0x08 | 0x10); // chained source
        b.extend_from_slice(&[0u8; 11]);
        put_u16(&mut b, 0); // chainlast
        put_u16(&mut b, 3); // chainnext -> note 3
        put_u16(&mut b, 7); // chainid
        put_u16(&mut b, 400); // chaindelta
        b.extend_from_slice(&[0u8; 4]);
        // note 3: switch long (type 4) with an SO point
        put_i32(&mut b, 0);
        put_i32(&mut b, 2_000);
        put_u16(&mut b, 3);
        put_u16(&mut b, 0xFFFF);
        put_u16(&mut b, 0);
        put_u8(&mut b, 0);
        put_u8(&mut b, 1);
        put_u8(&mut b, 0);
        put_u8(&mut b, 4);
        put_u16(&mut b, 0); // switch long notes carry no length in the arcade data
        put_u16(&mut b, 2);
        put_u8(&mut b, 0);
        b.extend_from_slice(&[0u8; 3]);
        put_u8(&mut b, 0x10);
        b.extend_from_slice(&[0u8; 11]);
        // event record: type 3 (BPM change), id 0
        put_u16(&mut b, 3);
        put_u16(&mut b, 0);
        put_i32(&mut b, 30_000);
        b.extend_from_slice(&[0u8; 4]);
        put_u16(&mut b, 3); // constant word at offset 12
        put_u16(&mut b, 0);
        put_f32(&mut b, 200.0);
        b.extend_from_slice(&[0u8; 16]);
        // so point of note 3: starttime, flytime, flags
        put_u16(&mut b, 3);
        put_u16(&mut b, 0);
        put_i32(&mut b, 2_100);
        put_i32(&mut b, 150);
        put_i32(&mut b, 1);
        b
    }

    #[test]
    fn reads_every_field() {
        let chart = parse_ply(&build_chart()).expect("chart parses");
        assert_eq!(chart.format_type, 20);
        assert_eq!(chart.startbpm, 180.0);
        assert_eq!(chart.notes.len(), 4);
        assert_eq!(chart.notes[0].starttime, -100);
        assert_eq!(chart.notes[0].magicnumber, 0x10);
        assert_eq!(chart.notes[0].param36, 24);
        assert_eq!(chart.notes[1].param36, 0);
        assert_eq!(chart.notes[1].source, 0);
        assert_eq!(chart.notes[2].chainnextid, 3);
        assert_eq!(chart.notes[2].chainid, 7);
        assert_eq!(chart.notes[3].kind, 4);
        assert_eq!(chart.sopoints.len(), 1);
        assert_eq!(chart.sopoints[0].noteid, 3);
        assert_eq!(chart.sopoints[0].flags, 1);
        assert_eq!(chart.sopoints[0].starttime, 2_100);
        assert_eq!(chart.bpmchanges[0].event, 200.0);
        assert_eq!(chart.bpmchanges[0].kind, 3);
    }

    #[test]
    fn rejects_truncated_input() {
        let mut b = build_chart();
        b.truncate(b.len() - 3);
        assert!(parse_ply(&b).is_err());
    }

    #[test]
    fn rejects_dirty_reserved_bytes() {
        let mut b = build_chart();
        b[5] = 1; // reserved byte in the header
        let err = parse_ply(&b).unwrap_err();
        assert!(err.contains("reserved"), "{err}");
    }

    #[test]
    fn rejects_trailing_garbage() {
        let mut b = build_chart();
        b.push(0x7f);
        let err = parse_ply(&b).unwrap_err();
        assert!(err.contains("trailing"), "{err}");
    }
}
