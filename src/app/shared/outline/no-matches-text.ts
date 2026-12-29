/** The hint a sidebar section shows when the search matches none of its items: "No tables match ‘ord’". */
export function noMatchesText(items: string, filter: string): string {
  return `No ${items} match ‘${filter}’`;
}
