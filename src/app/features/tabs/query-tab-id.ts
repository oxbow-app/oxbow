/** The id of the tab that shows a saved query, so opening the same query twice focuses its tab. */
export function queryTabId(queryId: string): string {
  return `query:${queryId}`;
}
