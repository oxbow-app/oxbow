/**
 * A statement in a script (Rust `services::Utf16Span`), in UTF-16 code units — JavaScript string indices
 * and CodeMirror positions, never bytes. `start` inclusive, `end` exclusive: `script.slice(start, end)`.
 */
export type Utf16Span = {
  start: number;
  end: number;
};
