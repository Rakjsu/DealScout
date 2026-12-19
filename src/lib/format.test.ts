import { it, expect } from "vitest";
import { formatPrice } from "./format";
it("formats cents in the given currency", () => {
  expect(formatPrice(2599, "BRL", "pt-BR")).toBe("R$\u00a025,99");
  expect(formatPrice(999, "USD", "en")).toBe("$9.99");
});
