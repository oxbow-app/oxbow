/** A `.txt` file imported as its text (the `loader` option in `angular.json`). */
declare module '*.txt' {
  const text: string;
  export default text;
}
