import { describe, expect, it } from "vitest";
import { parseTerms } from "./text";

describe("parseTerms", () => {
  it("trims, removes blanks and de-duplicates case-insensitively", () => {
    expect(parseTerms(" AI, machine learning, ai, , Việt Nam ")).toEqual([
      "AI",
      "machine learning",
      "Việt Nam",
    ]);
  });
});

