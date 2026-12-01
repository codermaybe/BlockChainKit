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

it("searches labels on the current chain and selects with the keyboard without submitting", () => {
  const onChange = vi.fn(), onPressEnter = vi.fn();
  render(<AddressInput aria-label="Recipient" chainId="1" value="@trea" onChange={onChange} onPressEnter={onPressEnter} />);
  const input = screen.getByRole("combobox", { name: "Recipient" });
  fireEvent.focus(input);
  expect(screen.getAllByRole("option")).toHaveLength(1);
  expect(screen.getByRole("option")).toHaveTextContent("0xaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
  fireEvent.keyDown(input, { key: "ArrowDown" });
  fireEvent.keyDown(input, { key: "Enter" });
  expect(onChange).toHaveBeenCalledExactlyOnceWith({ target: { value: "0xaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa" } });
  expect(onPressEnter).not.toHaveBeenCalled();
  expect(screen.queryByRole("listbox")).toBeNull();
});

it("does not choose a label or submit during IME composition, and Escape dismisses suggestions", () => {
  const onChange = vi.fn(), onPressEnter = vi.fn();
  render(<AddressInput aria-label="Recipient" chainId="1" value="@Treasury" onChange={onChange} onPressEnter={onPressEnter} />);
  const input = screen.getByRole("combobox");
  fireEvent.focus(input);
  fireEvent.keyDown(input, { key: "Enter", isComposing: true });
  expect(onChange).not.toHaveBeenCalled();
  expect(onPressEnter).not.toHaveBeenCalled();
  fireEvent.keyDown(input, { key: "Escape" });
  expect(input).toHaveAttribute("aria-expanded", "false");
});
