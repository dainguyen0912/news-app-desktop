export function parseTerms(value: string): string[] {
  const seen = new Set<string>();
  return value
    .split(",")
    .map((term) => term.trim())
    .filter((term) => {
      const key = term.toLocaleLowerCase();
      if (!term || seen.has(key)) return false;
      seen.add(key);
      return true;
    });
}

