export const LIBRARIES = [
  { name: "bromine", label: "bromine-lib" },
  { name: "lemlib", label: "LemLib" },
  { name: "ez", label: "EZ-Template" },
] as const;

export type Library = (typeof LIBRARIES)[number]["name"];

export function libraryNamed(name: unknown): Library | undefined {
  return LIBRARIES.find((library) => library.name === name)?.name;
}
