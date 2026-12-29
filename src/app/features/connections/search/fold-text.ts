/** `text` for comparing as people read it: lower case and without accents ("Café" and "cafe" are the same). */
export function foldText(text: string): string {
  return text
    .normalize('NFD')
    .replace(/\p{Diacritic}/gu, '')
    .toLocaleLowerCase();
}
