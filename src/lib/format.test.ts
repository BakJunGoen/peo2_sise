import { describe, expect, it } from "vitest";
import { formatPrice, trimNum } from "./format";

describe("formatPrice (D5)", () => {
  it("1 div 미만은 ex", () => {
    expect(formatPrice(150, 300)).toBe("150 ex");
    expect(formatPrice(0.5, 300)).toBe("0.5 ex");
  });
  it("1 div 이상은 div", () => {
    expect(formatPrice(450, 300)).toBe("1.5 div");
    expect(formatPrice(3000, 300)).toBe("10 div");
  });
  it("환율을 모르면 ex", () => {
    expect(formatPrice(12.34, null)).toBe("12.3 ex");
    expect(formatPrice(null, 300)).toBe("—");
  });
  it("trimNum", () => {
    expect(trimNum(1.2)).toBe("1.2");
    expect(trimNum(0.0123)).toBe("0.0123");
  });
});
