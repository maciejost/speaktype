/** The languages SpeakType transcribes, as Whisper codes. "auto" picks between them. */
export const LANGUAGES: [code: string, name: string][] = [
  ["auto", "Detect (Norwegian or English)"],
  ["no", "Norwegian"],
  ["en", "English"],
];

export function languageName(code: string) {
  return LANGUAGES.find(([c]) => c === code)?.[1] ?? code;
}
