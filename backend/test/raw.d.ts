/** Vite's `?raw` import gives a file's text, which is how the tests load their fixtures. */
declare module "*?raw" {
  const text: string;
  export default text;
}
