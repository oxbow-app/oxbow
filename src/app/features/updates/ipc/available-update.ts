/** A version newer than the running one (Rust `updates::AvailableUpdate`). */
export type AvailableUpdate = {
  version: string;
  currentVersion: string;
  /** The release notes, when the release has any. */
  notes: string | null;
};
