import { Utf16Span } from '@editor/ipc/utf16-span';

/** One statement the user asked to run: its text and where it sits in the editor (UTF-16). */
export type StatementRequest = {
  sql: string;
  span: Utf16Span;
};
