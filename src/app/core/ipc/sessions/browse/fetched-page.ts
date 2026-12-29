import { Row } from '@core/ipc/common/row';

/** One page of a buffered result (Rust `services::FetchedPage`). */
export type FetchedPage = {
  rows: Row[];
  offset: number;
  pageSize: number;
  hasMore: boolean;
};
