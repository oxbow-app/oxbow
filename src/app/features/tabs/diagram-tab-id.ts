/** The id of the tab with `schema`'s diagram, so opening it twice focuses its tab. */
export function diagramTabId(schema: string): string {
  return `diagram:${schema}`;
}
