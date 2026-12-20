import { describe, expect, it } from "vitest";
import { diffWords } from "./diff";

describe("diffWords", () => {
  it("marks what was removed and added, keeping shared words", () => {
    expect(diffWords("me and Sam was gonna send it", "Sam and I will send it")).toEqual([
      { kind: "removed", text: "me and" },
      { kind: "same", text: "Sam" },
      { kind: "removed", text: "was gonna" },
      { kind: "added", text: "and I will" },
      { kind: "same", text: "send it" },
    ]);
  });
  it("handles identical and empty text", () => {
    expect(diffWords("hi there", "hi there")).toEqual([{ kind: "same", text: "hi there" }]);
    expect(diffWords("", "new")).toEqual([{ kind: "added", text: "new" }]);
    expect(diffWords("", "")).toEqual([]);
  });
});
