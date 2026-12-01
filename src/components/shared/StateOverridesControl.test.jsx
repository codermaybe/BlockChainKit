import { fireEvent, render, screen } from "@testing-library/react";
import { useState } from "react";
import { expect, it, vi } from "vitest";
import StateOverridesControl from "./StateOverridesControl.jsx";
vi.mock("../../lib/i18n.jsx", () => ({ useI18n: () => ({ locale: "en" }) }));
function Form() {
  const [value, setValue] = useState("");
  return <><StateOverridesControl value={value} onChange={setValue} /><output aria-label="draft">{value}</output></>;
}
it("edits exact balances and storage slots without writing JSON", () => {
  render(<Form />); fireEvent.click(screen.getByText("Simulation state overrides"));
  fireEvent.click(screen.getByRole("button", { name: "Add override address" }));
  fireEvent.change(screen.getByLabelText("Override address 1"), { target: { value: "0x1111111111111111111111111111111111111111" } });
  fireEvent.change(screen.getByLabelText("Balance 1"), { target: { value: "9007199254740993" } });
  fireEvent.click(screen.getByRole("button", { name: "Add storage slot" }));
  fireEvent.change(screen.getByLabelText("Slot 1.1"), { target: { value: "7" } });
  fireEvent.change(screen.getByLabelText("Slot value 1.1"), { target: { value: "9007199254740995" } });
  expect(JSON.parse(screen.getByLabelText("draft").textContent)).toEqual([{ address: "0x1111111111111111111111111111111111111111", balance: "9007199254740993", nonce: null, code: null, state_diff: [{ slot: "7", value: "9007199254740995" }] }]);
  fireEvent.click(screen.getByRole("button", { name: "Remove address" }));
  expect(screen.getByLabelText("draft")).toHaveTextContent("");
});
it("keeps malformed advanced JSON editable without crashing field mode", () => {
  render(<StateOverridesControl value='[{"state_diff":"bad"}]' onChange={vi.fn()} />);
  fireEvent.click(screen.getByText("Simulation state overrides"));
  expect(screen.getByText("Invalid JSON. Switch to JSON to correct it.")).toBeInTheDocument();
});
