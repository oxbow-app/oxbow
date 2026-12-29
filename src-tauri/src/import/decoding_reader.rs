//! A reader that turns text in another encoding into UTF-8, so the CSV parser, which splits bytes, sees the
//! separators and quotes of a UTF-16 or Windows-1252 file as it sees those of a UTF-8 one.

use std::io::{self, Read};

use encoding_rs::{CoderResult, Decoder};

/// How many bytes are read from the file, and written as UTF-8, at a time.
const BUFFER_BYTES: usize = 16 * 1024;

pub(super) struct DecodingReader<R> {
    inner: R,
    decoder: Decoder,
    input: Vec<u8>,
    /// The part of `input` read from the file and not decoded yet.
    input_start: usize,
    input_end: usize,
    output: Vec<u8>,
    /// The part of `output` decoded and not handed out yet.
    output_start: usize,
    output_end: usize,
    /// The file has no more bytes.
    input_done: bool,
    /// The decoder has written everything, including what it held at the end of the file.
    finished: bool,
}

impl<R: Read> DecodingReader<R> {
    /// Reads `inner` through `decoder`. A malformed sequence becomes U+FFFD, as the encoding standard says.
    pub(super) fn new(inner: R, decoder: Decoder) -> Self {
        Self {
            inner,
            decoder,
            input: vec![0; BUFFER_BYTES],
            input_start: 0,
            input_end: 0,
            output: vec![0; BUFFER_BYTES],
            output_start: 0,
            output_end: 0,
            input_done: false,
            finished: false,
        }
    }

    /// Decodes the next part of the file into `output`, reading from the file when every byte read so far
    /// is decoded.
    fn fill_output(&mut self) -> io::Result<()> {
        if self.input_start == self.input_end && !self.input_done {
            self.input_end = self.inner.read(&mut self.input)?;
            self.input_start = 0;
            self.input_done = self.input_end == 0;
        }
        let (result, read, written, _) = self.decoder.decode_to_utf8(
            &self.input[self.input_start..self.input_end],
            &mut self.output,
            self.input_done,
        );
        self.input_start += read;
        self.output_start = 0;
        self.output_end = written;
        self.finished = self.input_done && result == CoderResult::InputEmpty;
        Ok(())
    }
}

impl<R: Read> Read for DecodingReader<R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        while self.output_start == self.output_end {
            if self.finished {
                return Ok(0);
            }
            self.fill_output()?;
        }
        let count = buffer.len().min(self.output_end - self.output_start);
        buffer[..count].copy_from_slice(&self.output[self.output_start..self.output_start + count]);
        self.output_start += count;
        Ok(count)
    }
}

#[cfg(test)]
mod tests {
    use encoding_rs::{UTF_16LE, WINDOWS_1252};

    use super::*;

    fn decode(bytes: &[u8], decoder: Decoder) -> String {
        let mut text = String::new();
        DecodingReader::new(bytes, decoder)
            .read_to_string(&mut text)
            .unwrap();
        text
    }

    #[test]
    fn windows_1252_becomes_utf8() {
        assert_eq!(
            decode(b"name\nJos\xE9 Pe\xF1a \x80\n", WINDOWS_1252.new_decoder()),
            "name\nJosé Peña €\n"
        );
    }

    #[test]
    fn utf16_drops_its_byte_order_mark_and_follows_it() {
        let little: Vec<u8> = [0xFF, 0xFE, b'a', 0, b',', 0, 0xE9, 0].to_vec();
        let big: Vec<u8> = [0xFE, 0xFF, 0, b'a', 0, b',', 0, 0xE9].to_vec();

        assert_eq!(decode(&little, UTF_16LE.new_decoder()), "a,é");
        assert_eq!(decode(&big, UTF_16LE.new_decoder()), "a,é");
    }

    #[test]
    fn text_longer_than_the_buffers_is_decoded_whole() {
        let bytes = b"\xE9".repeat(BUFFER_BYTES * 3 + 7);

        let text = decode(&bytes, WINDOWS_1252.new_decoder());

        assert_eq!(text.chars().count(), BUFFER_BYTES * 3 + 7);
        assert!(text.chars().all(|character| character == 'é'));
    }
}
