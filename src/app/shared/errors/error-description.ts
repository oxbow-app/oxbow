/**
 * User-facing copy for an error: `title` says what failed and how to fix it, in one sentence; `detail` is the
 * server's or driver's own text (secrets already redacted), shown smaller under it, or null.
 */
export type ErrorDescription = {
  title: string;
  detail: string | null;
};
