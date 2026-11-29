import { fireEvent, render, screen } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import AddressInput, { AddressName } from "./AddressInput.jsx";
vi.mock("antd", () => ({ Input: props => <input {...props} /> }));
vi.mock("../../state/AddressBookContext.jsx", () => ({ useAddressBook: () => ({ labels: [
  { chain_id: "0x1", address: "0xaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", label: "Treasury" },
  { chain_id: "0x7a69", address: "0xbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb", label: "Treasury" },
] }) }));
it("completes aliases only for the selected chain and displays the matching label", () => {
  const onChange = vi.fn();
  render(<><AddressInput aria-label="Target" chainId="31337" value="@Treasury" onChange={onChange} /><AddressName address="0xaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa" chainId="1" /></>);
  fireEvent.blur(screen.getByLabelText("Target"));
  expect(onChange).toHaveBeenCalledWith({ target: { value: "0xbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb" } });
  expect(screen.getByText("Treasury", { selector: "small" })).toBeInTheDocument();
});
