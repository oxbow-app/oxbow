import { FetchMoreResult } from './fetch-more-result';

/**
 * Reads on from a result paused at the backend's cap: `rows` more, or every remaining row when null.
 * `onProgress` hears how many rows the result holds while they arrive.
 */
export type MoreFetcher = (
  rows: number | null,
  onProgress: (rowsBuffered: number) => void,
) => Promise<FetchMoreResult>;
