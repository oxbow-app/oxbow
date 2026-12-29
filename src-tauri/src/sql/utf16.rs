//! Conversions between the byte offsets the splitter works in and the UTF-16 code unit offsets of
//! JavaScript strings (and CodeMirror positions).

/// Converts byte offsets of one text to UTF-16 offsets. Offsets asked in increasing order cost one pass
/// over the text in total; a smaller offset than the previous one starts over from the beginning.
pub struct Utf16Converter<'a> {
    text: &'a str,
    byte: usize,
    utf16: usize,
}

impl<'a> Utf16Converter<'a> {
    pub fn new(text: &'a str) -> Self {
        Self {
            text,
            byte: 0,
            utf16: 0,
        }
    }

    /// The UTF-16 offset of byte offset `byte`, which must be a `char` boundary. An offset inside a
    /// character counts up to the start of that character; past the end, it is the text's UTF-16 length.
    pub fn to_utf16(&mut self, byte: usize) -> usize {
        if byte < self.byte {
            self.byte = 0;
            self.utf16 = 0;
        }
        let target = floor_char_boundary(self.text, byte);
        let skipped = self.text.get(self.byte..target).unwrap_or_default();
        self.utf16 += skipped.encode_utf16().count();
        self.byte = target;
        self.utf16
    }
}

/// The byte offset of UTF-16 offset `utf16` in `text`. An offset inside a surrogate pair maps to the
/// start of that character; past the end, it is the text's byte length.
pub fn utf16_to_byte(text: &str, utf16: usize) -> usize {
    let mut units = 0;
    for (byte, character) in text.char_indices() {
        let next = units + character.len_utf16();
        if next > utf16 {
            return byte;
        }
        units = next;
    }
    text.len()
}

/// The largest `char` boundary at or below `byte`, clamped to the text's length.
fn floor_char_boundary(text: &str, byte: usize) -> usize {
    let mut index = byte.min(text.len());
    while !text.is_char_boundary(index) {
        index -= 1;
    }
    index
}

#[cfg(test)]
mod tests {
    use super::*;

    // "é" is 2 bytes and 1 UTF-16 unit; "🦀" is 4 bytes and 2 units (a surrogate pair).
    const TEXT: &str = "aé🦀b";

    #[test]
    fn ascii_offsets_are_unchanged() {
        let mut converter = Utf16Converter::new("select 1");

        assert_eq!(converter.to_utf16(6), 6);
        assert_eq!(utf16_to_byte("select 1", 6), 6);
    }

    #[test]
    fn converts_byte_offsets_after_multi_byte_characters() {
        let mut converter = Utf16Converter::new(TEXT);

        let offsets: Vec<usize> = [0, 1, 3, 7, 8].map(|byte| converter.to_utf16(byte)).into();

        assert_eq!(offsets, vec![0, 1, 2, 4, 5]);
    }

    #[test]
    fn going_back_restarts_the_conversion() {
        let mut converter = Utf16Converter::new(TEXT);
        converter.to_utf16(8);

        assert_eq!(converter.to_utf16(3), 2);
    }

    #[test]
    fn a_byte_offset_past_the_end_is_the_utf16_length() {
        assert_eq!(Utf16Converter::new(TEXT).to_utf16(100), 5);
    }

    #[test]
    fn a_byte_offset_inside_a_character_counts_to_its_start() {
        assert_eq!(Utf16Converter::new(TEXT).to_utf16(5), 2);
    }

    #[test]
    fn converts_utf16_offsets_to_bytes() {
        let bytes: Vec<usize> = [0, 1, 2, 4, 5].map(|unit| utf16_to_byte(TEXT, unit)).into();

        assert_eq!(bytes, vec![0, 1, 3, 7, 8]);
    }

    #[test]
    fn a_utf16_offset_inside_a_surrogate_pair_maps_to_the_character_start() {
        assert_eq!(utf16_to_byte(TEXT, 3), 3);
    }

    #[test]
    fn a_utf16_offset_past_the_end_is_the_byte_length() {
        assert_eq!(utf16_to_byte(TEXT, 99), TEXT.len());
    }
}
