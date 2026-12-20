import { describe, it, expect, vi, afterEach } from "vitest";
import { copyText } from "./clipboard";

afterEach(() => { vi.restoreAllMocks(); });

const navWith = (writeText?: (t: string) => Promise<void>) => ({ clipboard: writeText ? { writeText } : undefined }) as unknown as Navigator;

describe("copyText", () => {
  it("uses the Clipboard API when it works", async () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    expect(await copyText("hello", document, navWith(writeText))).toBe(true);
    expect(writeText).toHaveBeenCalledWith("hello");
  });
  it("falls back to a textarea when the API refuses", async () => {
    const exec = vi.fn().mockReturnValue(true);
    (document as unknown as { execCommand: unknown }).execCommand = exec;
    const writeText = vi.fn().mockRejectedValue(new Error("denied"));
    expect(await copyText("hello", document, navWith(writeText))).toBe(true);
    expect(exec).toHaveBeenCalledWith("copy");
    expect(document.querySelector("textarea")).toBeNull();
  });
  it("falls back when there is no Clipboard API, and reports a failed copy", async () => {
    (document as unknown as { execCommand: unknown }).execCommand = vi.fn().mockReturnValue(false);
    expect(await copyText("hello", document, navWith())).toBe(false);
    (document as unknown as { execCommand: unknown }).execCommand = vi.fn(() => { throw new Error("no"); });
    expect(await copyText("hello", document, navWith())).toBe(false);
  });
});
