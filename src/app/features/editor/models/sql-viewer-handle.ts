/** The live read-only CodeMirror view, seen from its Angular wrapper. */
export type SqlViewerHandle = {
  setText(text: string): void;
  destroy(): void;
};
