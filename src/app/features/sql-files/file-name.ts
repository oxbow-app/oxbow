/** The last part of a path, as a tab title: `/a/b/report.sql` is `report.sql`. Both separators count. */
export function fileName(path: string): string {
  return (
    path
      .split(/[/\\]/)
      .filter((part) => part !== '')
      .at(-1) ?? path
  );
}
