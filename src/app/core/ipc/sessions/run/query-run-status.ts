/** Where a statement run is: streaming, or one of its three ends. */
export type QueryRunStatus = 'running' | 'succeeded' | 'failed' | 'cancelled';
