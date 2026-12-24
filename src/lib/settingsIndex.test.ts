import { describe, expect, it } from "vitest";
import { currentSectionIndex, readingLine } from "./settingsIndex";

describe("readingLine", () => {
  it("stays at the base while the page has plenty left to scroll", () => {
    expect(readingLine(130, 720, 5000, 1000)).toBe(130);
    expect(readingLine(130, 720, 590, 1000)).toBe(130);
  });
  it("slides down to the window's bottom edge as the page reaches its end", () => {
    expect(readingLine(130, 720, 400, 1000)).toBe(320);
    expect(readingLine(130, 720, 0, 1000)).toBe(720);
  });
  it("does not slide at the very top, even on a page too short to scroll", () => {
    expect(readingLine(130, 720, 0, 0)).toBe(130);
  });
  it("moves in proportion on a page that scrolls less than the window's slack: no jump on the first pixel", () => {
    // Window 1200 tall, base 130, the page scrolls only 100 px.
    expect(readingLine(130, 1200, 99, 1, 100)).toBeCloseTo(140.7, 1);
    expect(readingLine(130, 1200, 50, 50, 100)).toBeCloseTo(665, 1);
    expect(readingLine(130, 1200, 0, 100, 100)).toBe(1200);
    expect(readingLine(130, 1200, 0, 0, 100)).toBe(130);
  });
  it("never moves above the base, and clamps a negative remainder", () => {
    expect(readingLine(130, 720, -30, 1000)).toBe(720);
    expect(readingLine(190, 150, 0, 1000)).toBe(190);
    expect(readingLine(190, 150, 100, 1000)).toBe(190);
  });
});

describe("currentSectionIndex", () => {
  it("picks the lowest section whose top is at or above the line", () => {
    expect(currentSectionIndex([-900, -300, 40, 500], 130)).toBe(2);
    expect(currentSectionIndex([-900, -300, 130, 500], 130)).toBe(2);
  });
  it("reads the first section while the page is above all of them", () => {
    expect(currentSectionIndex([200, 600, 1000], 130)).toBe(0);
  });
  it("treats tops a few px apart as one place: the first wins", () => {
    expect(currentSectionIndex([-50, 20, 22], 130)).toBe(1);
  });
  it("gives each card of a side-by-side group its turn before the next section", () => {
    const tops = [-300, 500, 500, 900];
    expect(currentSectionIndex(tops, 400)).toBe(0);
    expect(currentSectionIndex(tops, 520)).toBe(1);
    expect(currentSectionIndex(tops, 800)).toBe(2);
    expect(currentSectionIndex(tops, 900)).toBe(3);
  });
  it("skips sections that are not on the page", () => {
    expect(currentSectionIndex([-50, NaN, 60], 130)).toBe(2);
  });
  it("marks every section in its turn down to the last one at the end of the page", () => {
    // Window 720 tall, base line 130; the last two sections never reach the base line.
    const tops = (scrollY: number) => [0, 500, 900, 1300, 1700, 2100, 2500].map((y) => y - scrollY);
    const page = 2900;
    const max = page - 720;
    const marked = new Set<number>();
    for (let y = 0; y <= max; y += 10) {
      marked.add(currentSectionIndex(tops(y), readingLine(130, 720, max - y, y)));
    }
    expect([...marked].sort()).toEqual([0, 1, 2, 3, 4, 5, 6]);
  });
  it("marks a side-by-side pair (same top) in its turn at the end of the page", () => {
    const tops = (scrollY: number) => [0, 500, 900, 900, 1300].map((y) => y - scrollY);
    const max = 1500 - 720;
    const seq: number[] = [];
    for (let y = 0; y <= max; y += 10) {
      const i = currentSectionIndex(tops(y), readingLine(130, 720, max - y, y, max));
      if (seq[seq.length - 1] !== i) seq.push(i);
    }
    expect(seq).toEqual([0, 1, 2, 3, 4]);
  });
});
