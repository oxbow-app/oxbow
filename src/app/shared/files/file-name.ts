/** The last part of a file path, on macOS, Linux or Windows: `/data/shop.db` is `shop.db`. */
export function fileName(path: string): string {
  return path.split(/[/\\]/).pop() || path;
}
