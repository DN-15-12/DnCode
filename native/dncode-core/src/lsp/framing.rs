//! LSP base protocol: `Content-Length` header framing.

use std::io::{self, BufRead, Write};

const MAX_MESSAGE: usize = 64 * 1024 * 1024;

pub fn write_message<W: Write>(writer: &mut W, body: &[u8]) -> io::Result<()> {
    write!(writer, "Content-Length: {}\r\n\r\n", body.len())?;
    writer.write_all(body)?;
    writer.flush()
}

/// Returns `Ok(None)` on a clean end of stream.
pub fn read_message<R: BufRead>(reader: &mut R) -> io::Result<Option<Vec<u8>>> {
    let mut length: Option<usize> = None;
    let mut line = String::new();
    loop {
        line.clear();
        if reader.read_line(&mut line)? == 0 {
            return Ok(None);
        }
        let header = line.trim_end_matches(|c| c == '\r' || c == '\n');
        if header.is_empty() {
            break;
        }
        if let Some((name, value)) = header.split_once(':') {
            if name.eq_ignore_ascii_case("content-length") {
                length = value.trim().parse().ok();
            }
        }
    }
    let length = match length {
        Some(n) if n <= MAX_MESSAGE => n,
        _ => return Err(io::Error::new(io::ErrorKind::InvalidData, "bad Content-Length")),
    };
    let mut body = vec![0; length];
    reader.read_exact(&mut body)?;
    Ok(Some(body))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_two_messages() {
        let mut wire = Vec::new();
        write_message(&mut wire, b"{\"a\":1}").unwrap();
        write_message(&mut wire, "\u{00e9}".as_bytes()).unwrap();
        let mut reader = io::BufReader::new(&wire[..]);
        assert_eq!(read_message(&mut reader).unwrap().unwrap(), b"{\"a\":1}");
        assert_eq!(read_message(&mut reader).unwrap().unwrap().len(), 2);
        assert!(read_message(&mut reader).unwrap().is_none());
    }
}
