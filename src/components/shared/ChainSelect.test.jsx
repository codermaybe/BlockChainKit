import React from "react";
import { act, fireEvent, render as renderView, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { ConfigProvider } from "antd";
import ChainSelect from "./ChainSelect.jsx";

const rowHeight = 32;
const viewportHeight = 256;
const isHolder = element => element.classList.contains("ant-select-dropdown-list-holder");
const heightOf = element => isHolder(element) ? viewportHeight : rowHeight;

beforeEach(() => {
  // JSDOM has no layout. Supply only dimensions; retain real AntD list,
  // scrolling, keyboard, accessibility and callback implementations.
  vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockImplementation(function () { return heightOf(this); });
  vi.spyOn(HTMLElement.prototype, "offsetHeight", "get").mockImplementation(function () { return heightOf(this); });
  vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(320);
  vi.spyOn(HTMLElement.prototype, "offsetWidth", "get").mockReturnValue(320);
  vi.spyOn(HTMLElement.prototype, "offsetParent", "get").mockImplementation(function () { return this.parentElement; });
  vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function () {
    const height = heightOf(this);
    return { x: 0, y: 0, top: 0, left: 0, right: 320, bottom: height, width: 320, height, toJSON() {} };
  });
});
afterEach(() => vi.restoreAllMocks());

function TestProvider({ children }) {
  return <ConfigProvider theme={{ token: { motion: false } }}>{children}</ConfigProvider>;
}
const render = element => renderView(element, { wrapper: TestProvider });
const catalog = Array.from({ length: 240 }, (_, index) => ({
  value: `chain-${index + 1}`,
  label: `Network ${String(index + 1).padStart(3, "0")} · Chain ID ${index + 1}`,
  metadata: { chainId: index + 1 },
}));
const label = number => catalog[number - 1].label;
const input = () => screen.getByRole("combobox", { name: "Network" });
const list = () => screen.getByRole("listbox");
const row = number => within(list()).getByRole("option", { name: label(number) });
const scroller = () => list().querySelector(".ant-select-dropdown-list-holder");
const key = (name, code) => fireEvent.keyDown(input(), { key: name, keyCode: code, which: code });
const activeRow = () => document.getElementById(input().getAttribute("aria-activedescendant"));
const open = async () => {
  await act(async () => fireEvent.mouseDown(input()));
  if (!input().disabled) await waitFor(() => expect(list()).toBeVisible());
};
const expectActiveInView = () => {
  const option = activeRow();
  expect(option).toBeVisible();
  const top = (Number(option.getAttribute("aria-posinset")) - 1) * rowHeight;
  expect(top).toBeGreaterThanOrEqual(scroller().scrollTop);
  expect(top + rowHeight).toBeLessThanOrEqual(scroller().scrollTop + scroller().clientHeight);
};
const scrollTo = async index => {
  await act(async () => fireEvent.scroll(scroller(), { target: { scrollTop: index * rowHeight } }));
};
const expectBounded = () => {
  // A viewport and overscan, not an arbitrary catalog/page cap.
  expect(within(list()).getAllByRole("option").length).toBeLessThanOrEqual(2 * (Math.ceil(viewportHeight / rowHeight) + 1));
};

it("recycles distant virtual rows without changing selection, retaining original option metadata", async () => {
  const onChange = vi.fn();
  const onSelect = vi.fn();
  render(<ChainSelect aria-label="Network" options={catalog} value="chain-1" onChange={onChange} onSelect={onSelect} />);
  await open();
  expect(row(1)).toBeVisible();
  expectBounded();
  await scrollTo(200);
  await waitFor(() => expect(row(201)).toBeVisible());
  expect(within(list()).queryByRole("option", { name: label(1) })).toBeNull();
  expectBounded();
  await waitFor(expectActiveInView);
  expect(onChange).not.toHaveBeenCalled();
  expect(onSelect).not.toHaveBeenCalled();
  await scrollTo(0);
  await waitFor(() => expect(row(1)).toBeVisible());
  expect(within(list()).queryByRole("option", { name: label(201) })).toBeNull();
  await scrollTo(200);
  await waitFor(() => expect(row(201)).toBeVisible());
  fireEvent.click(row(201));
  expect(onChange).toHaveBeenCalledWith("chain-201", catalog[200]);
  expect(onChange.mock.calls[0][1]).toBe(catalog[200]);
  expect(onSelect.mock.calls[0][1]).toBe(catalog[200]);
});

it("searches the complete catalog by name or chain ID in original order and resets on clearing", async () => {
  const onChange = vi.fn();
  render(<ChainSelect aria-label="Network" options={catalog} value="chain-1" onChange={onChange} />);
  await open();
  fireEvent.change(input(), { target: { value: " chain id 240 " } });
  expect(await within(list()).findByRole("option", { name: label(240) })).toBeVisible();
  fireEvent.change(input(), { target: { value: "NETWORK 24" } });
  expect(row(240)).toBeVisible();
  fireEvent.change(input(), { target: { value: "Chain ID 2" } });
  expect(within(list()).getAllByRole("option")[0]).toHaveTextContent(label(2));
  fireEvent.change(input(), { target: { value: "" } });
  expect(row(1)).toBeVisible();
  expect(within(list()).queryByRole("option", { name: label(240) })).toBeNull();
  expect(onChange).not.toHaveBeenCalled();
  fireEvent.change(input(), { target: { value: "240" } });
  fireEvent.click(row(240));
  expect(onChange.mock.calls[0][1]).toBe(catalog[239]);
});

it("reveals a distant selected chain without reordering the catalog or changing selection", async () => {
  const onChange = vi.fn();
  render(<ChainSelect aria-label="Network" options={catalog} value="chain-240" onChange={onChange} />);
  expect(screen.getByText(label(240))).toBeVisible();
  await open();
  await waitFor(() => expect(row(240)).toBeVisible());
  await waitFor(expectActiveInView);
  expect(row(240)).toHaveAttribute("aria-posinset", "240");
  expectBounded();
  expect(onChange).not.toHaveBeenCalled();
});

it("releases popup rows on close, keeps focus/value and clears search on reopening", async () => {
  const onChange = vi.fn();
  render(<ChainSelect aria-label="Network" options={catalog} value="chain-1" onChange={onChange} />);
  await open();
  const focusedInput = input();
  await act(async () => focusedInput.focus());
  fireEvent.change(input(), { target: { value: "240" } });
  expect(row(240)).toBeVisible();
  key("Escape", 27);
  await waitFor(() => expect(input()).toHaveAttribute("aria-expanded", "false"));
  expect(document.querySelector(".chain-select-list")).toBeNull();
  expect(document.querySelector("[data-chain-index]")).toBeNull();
  expect(input()).not.toHaveAttribute("aria-activedescendant");
  expect(input()).toBe(focusedInput);
  expect(input()).toHaveFocus();
  expect(input()).toHaveValue("");
  expect(screen.getByTitle(label(1))).toBeVisible();
  await open();
  expect(row(1)).toBeVisible();
  expect(input()).toHaveValue("");
  expectBounded();
  expect(onChange).not.toHaveBeenCalled();
});

it("resets a changed custom catalog while open and preserves a caller label renderer", async () => {
  const onChange = vi.fn();
  const view = render(<ChainSelect aria-label="Network" options={catalog} value="chain-240" onChange={onChange} />);
  await open();
  fireEvent.change(input(), { target: { value: "no match" } });
  const custom = [{ value: "imported-987654", label: "Imported connection · Chain ID 987654", rpc: "https://example.invalid" }];
  view.rerender(<ChainSelect aria-label="Network" options={custom} value={custom[0].value} onChange={onChange}
    labelRender={({ value }) => `Custom label: ${value}`} />);
  await waitFor(() => expect(input()).toHaveValue(""));
  expect(within(list()).getByRole("option", { name: custom[0].label })).toBeVisible();
  expect(screen.getByText(`Custom label: ${custom[0].value}`)).toBeVisible();
  expect(onChange).not.toHaveBeenCalled();
  key("Enter", 13);
  expect(onChange).not.toHaveBeenCalled();
});

it("does not open disabled controls and releases an open popup immediately when disabled", async () => {
  const onChange = vi.fn();
  const view = render(<ChainSelect aria-label="Network" options={catalog} value="chain-240" disabled onChange={onChange} />);
  expect(input()).toBeDisabled();
  await open();
  key("End", 35);
  key("Enter", 13);
  expect(input()).toHaveAttribute("aria-expanded", "false");
  expect(onChange).not.toHaveBeenCalled();
  view.rerender(<ChainSelect aria-label="Network" options={catalog} value="chain-240" onChange={onChange} />);
  await open();
  view.rerender(<ChainSelect aria-label="Network" options={catalog} value="chain-240" disabled onChange={onChange} />);
  expect(input()).toHaveAttribute("aria-expanded", "false");
  expect(document.querySelector(".chain-select-list")).toBeNull();
  expect(input()).not.toHaveAttribute("aria-activedescendant");
  expect(screen.getByText(label(240))).toBeVisible();
});

it("keeps a visible keyboard cursor after pointer scrolling and synchronizes mouse hover", async () => {
  const onChange = vi.fn();
  render(<ChainSelect aria-label="Network" options={catalog} value="chain-1" onChange={onChange} />);
  await open();
  await scrollTo(200);
  await waitFor(() => expect(activeRow()).toHaveTextContent(label(201)));
  key("ArrowDown", 40);
  await waitFor(() => expect(activeRow()).toHaveTextContent(label(202)));
  await waitFor(expectActiveInView);
  fireEvent.mouseMove(row(203));
  expect(activeRow()).toBe(row(203));
  expect(onChange).not.toHaveBeenCalled();
  key("Enter", 13);
  expect(onChange.mock.calls[0][1]).toBe(catalog[202]);
});

it("supports PageUp/PageDown/Home/End, skips disabled options and ignores IME confirmation", async () => {
  const onSelect = vi.fn();
  const options = catalog.map((option, index) => index === 239 ? { ...option, disabled: true } : option);
  render(<ChainSelect aria-label="Network" options={options} value="chain-1" onSelect={onSelect} />);
  await open();
  key("PageDown", 34);
  await waitFor(() => expect(activeRow()).toHaveTextContent(label(9)));
  await waitFor(expectActiveInView);
  key("PageUp", 33);
  await waitFor(() => expect(activeRow()).toHaveTextContent(label(1)));
  fireEvent.compositionStart(input());
  fireEvent.keyDown(input(), { key: "End", keyCode: 229, which: 229, isComposing: true });
  fireEvent.keyDown(input(), { key: "Enter", keyCode: 13, which: 13 });
  expect(onSelect).not.toHaveBeenCalled();
  expect(activeRow()).toHaveTextContent(label(1));
  fireEvent.compositionEnd(input());
  key("End", 35);
  await waitFor(() => expect(activeRow()).toHaveTextContent(label(239)));
  await waitFor(expectActiveInView);
  key("Home", 36);
  await waitFor(() => expect(activeRow()).toHaveTextContent(label(1)));
  key("End", 35);
  await waitFor(() => expect(activeRow()).toHaveTextContent(label(239)));
  key("Enter", 13);
  expect(onSelect.mock.calls[0][1]).toBe(options[238]);
});
