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
  // jsdom has no layout. Supply the dimensions read by the real virtual-list
  // scrollTo implementation; options, scrolling, and callbacks remain real.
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
}));
const label = (number) => catalog[number - 1].label;
const input = () => screen.getByRole("combobox", { name: "Network" });
const open = async () => {
  await act(async () => fireEvent.mouseDown(input()));
  if (!input().disabled) await waitFor(() => expect(list()).toBeVisible());
};
const list = () => screen.getByRole("listbox");
const row = (number) => within(list()).getByRole("option", { name: label(number) });
const key = (name, code) => fireEvent.keyDown(input(), { key: name, keyCode: code, which: code });
const activeRow = () => document.getElementById(input().getAttribute("aria-activedescendant"));
const expectActiveInView = () => {
  const option = activeRow();
  expect(option).toBeVisible();
  const scroller = list().querySelector(".ant-select-dropdown-list-holder");
  const top = (Number(option.getAttribute("aria-posinset")) - 1) * rowHeight;
  expect(top).toBeGreaterThanOrEqual(scroller.scrollTop);
  expect(top + rowHeight).toBeLessThanOrEqual(scroller.scrollTop + scroller.clientHeight);
};
const scrollNearEnd = async () => {
  const scroller = list().querySelector(".ant-select-dropdown-list-holder");
  expect(scroller).not.toBeNull();
  Object.defineProperties(scroller, {
    clientHeight: { configurable: true, value: 256 },
    scrollHeight: { configurable: true, get: () => Number.parseFloat(scroller.firstElementChild.style.height) },
  });
  const top = scroller.scrollHeight - scroller.clientHeight;
  await act(async () => fireEvent.scroll(scroller, { target: { scrollTop: top } }));
  return scroller;
};

it("starts with a limited list and appends scrollable chains without changing selection or scroll position", async () => {
  const onChange = vi.fn();
  const onSelect = vi.fn();
  render(<ChainSelect aria-label="Network" options={catalog} value="chain-1" onChange={onChange} onSelect={onSelect} />);
  await open();
  expect(row(1)).toBeVisible();
  expect(within(list()).queryByRole("option", { name: label(81) })).toBeNull();
  const scroller = await scrollNearEnd();
  const previousTop = scroller.scrollTop;
  await waitFor(() => expect(scroller.scrollHeight).toBeGreaterThan(previousTop + scroller.clientHeight));
  expect(scroller.scrollTop).toBe(previousTop);
  fireEvent.scroll(scroller, { target: { scrollTop: 2500 } });
  await waitFor(() => expect(row(81)).toBeVisible());
  expect(onChange).not.toHaveBeenCalled();
  fireEvent.click(row(81));
  expect(onChange).toHaveBeenCalledWith("chain-81", catalog[80]);
  expect(onSelect).toHaveBeenCalledWith("chain-81", catalog[80]);
});

it("searches the entire catalog by name or chain ID in original order and resets after clearing", async () => {
  const onChange = vi.fn();
  render(<ChainSelect aria-label="Network" options={catalog} value="chain-1" onChange={onChange} />);
  await open();
  fireEvent.change(input(), { target: { value: "chain id 240" } });
  expect(await within(list()).findByRole("option", { name: label(240) })).toBeVisible();
  fireEvent.change(input(), { target: { value: "NETWORK 24" } });
  expect(row(240)).toBeVisible();
  fireEvent.change(input(), { target: { value: "" } });
  expect(row(1)).toBeVisible();
  expect(within(list()).queryByRole("option", { name: label(240) })).toBeNull();
  expect(onChange).not.toHaveBeenCalled();
  fireEvent.change(input(), { target: { value: "240" } });
  fireEvent.click(row(240));
  expect(onChange).toHaveBeenCalledWith("chain-240", catalog[239]);
});

it("shows an off-page selected label without appending it out of order or silently replacing it", async () => {
  const onChange = vi.fn();
  const view = render(<ChainSelect aria-label="Network" options={catalog} value="chain-240" onChange={onChange} />);
  expect(screen.getByText(label(240))).toBeVisible();
  await open();
  expect(row(1)).toBeVisible();
  expect(within(list()).queryByRole("option", { name: label(240) })).toBeNull();
  view.rerender(<ChainSelect aria-label="Network" options={catalog} value="chain-239" onChange={onChange} />);
  expect(screen.getByText(label(239))).toBeVisible();
  expect(onChange).not.toHaveBeenCalled();
});

it("clears search and pagination on reopening and safely accepts a changed custom catalog", async () => {
  const onChange = vi.fn();
  const view = render(<ChainSelect aria-label="Network" options={catalog} value="chain-240" onChange={onChange} />);
  await open();
  fireEvent.change(input(), { target: { value: "240" } });
  expect(row(240)).toBeVisible();
  key("Escape", 27);
  fireEvent.keyUp(input(), { key: "Escape", keyCode: 27, which: 27 });
  // AntD commits closing through MessageChannel; a second interaction must
  // follow the closed state rather than race the previous open render.
  await waitFor(() => expect(input()).toHaveAttribute("aria-expanded", "false"));
  expect(input()).toHaveValue("");
  await open();
  expect(input()).toHaveValue("");
  expect(row(1)).toBeVisible();
  expect(within(list()).queryByRole("option", { name: label(240) })).toBeNull();
  const custom = [{ value: "imported-987654", label: "Imported connection · Chain ID 987654" }];
  fireEvent.change(input(), { target: { value: "no match" } });
  await act(async () => view.rerender(<ChainSelect aria-label="Network" options={custom} value={custom[0].value} onChange={onChange} />));
  expect(input()).toHaveValue("");
  expect(within(list()).getByRole("option", { name: custom[0].label })).toBeVisible();
  expect(onChange).not.toHaveBeenCalled();
});

it("does not open or change a disabled control and closes when disabled while open", async () => {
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
  expect(input()).toHaveAttribute("aria-expanded", "true");
  view.rerender(<ChainSelect aria-label="Network" options={catalog} value="chain-240" disabled onChange={onChange} />);
  expect(input()).toHaveAttribute("aria-expanded", "false");
  expect(screen.getByText(label(240))).toBeVisible();
});

it("keeps a single visible keyboard cursor across appended pages and selects that chain, not the first", async () => {
  const onChange = vi.fn();
  const onSelect = vi.fn();
  render(<ChainSelect aria-label="Network" options={catalog} value="chain-1" onChange={onChange} onSelect={onSelect} />);
  await open();
  for (let index = 0; index < 80; index += 1) await act(async () => key("ArrowDown", 40));
  await waitFor(() => expect(activeRow()).toHaveTextContent(label(81)));
  await waitFor(expectActiveInView);
  expect(activeRow()).toHaveAttribute("role", "option");
  key("Enter", 13);
  expect(onChange).toHaveBeenCalledWith("chain-81", catalog[80]);
  expect(onSelect).toHaveBeenCalledWith("chain-81", catalog[80]);
});

it("keeps the cursor on visible chains after mouse scrolling appends options", async () => {
  const onSelect = vi.fn();
  render(<ChainSelect aria-label="Network" options={catalog} value="chain-1" onSelect={onSelect} />);
  await open();
  for (let index = 0; index < 10; index += 1) await act(async () => key("ArrowDown", 40));
  expect(activeRow()).toHaveTextContent(label(11));
  await waitFor(expectActiveInView);
  await scrollNearEnd();
  const position = Number(activeRow().getAttribute("aria-posinset"));
  expect(position).toBeGreaterThan(1);
  key("ArrowDown", 40);
  await waitFor(() => expect(activeRow()).toHaveTextContent(label(position + 1)));
  await waitFor(expectActiveInView);
  key("Enter", 13);
  expect(onSelect).toHaveBeenCalledWith(catalog[position].value, catalog[position]);
});

it("synchronizes mouse hover with keyboard selection without changing the selected chain early", async () => {
  const onChange = vi.fn();
  render(<ChainSelect aria-label="Network" options={catalog} value="chain-1" onChange={onChange} />);
  await open();
  fireEvent.mouseMove(row(3));
  expect(activeRow()).toBe(row(3));
  expect(onChange).not.toHaveBeenCalled();
  key("Enter", 13);
  expect(onChange).toHaveBeenCalledWith("chain-3", catalog[2]);
});

it("supports PageDown and End without a chain limit and leaves IME keys alone", async () => {
  const onSelect = vi.fn();
  render(<ChainSelect aria-label="Network" options={catalog} value="chain-1" onSelect={onSelect} />);
  await open();
  key("PageDown", 34);
  expect(activeRow()).not.toHaveTextContent(label(1));
  fireEvent.compositionStart(input());
  fireEvent.keyDown(input(), { key: "End", keyCode: 229, which: 229, isComposing: true });
  fireEvent.keyDown(input(), { key: "Enter", keyCode: 229, which: 229, isComposing: true });
  expect(onSelect).not.toHaveBeenCalled();
  fireEvent.compositionEnd(input());
  key("End", 35);
  await waitFor(() => expect(activeRow()).toHaveTextContent(label(240)));
  await waitFor(expectActiveInView);
  key("Enter", 13);
  expect(onSelect).toHaveBeenCalledWith("chain-240", catalog[239]);
});
