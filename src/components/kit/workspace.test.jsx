import React from "react";
import { act, fireEvent, render, screen } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { Mono, TechDetails } from "./workspace.jsx";
import { ToolActivityProvider } from "../../state/ToolLifecycleContext.jsx";
vi.mock("../../lib/i18n.jsx", () => ({ useI18n: () => ({ locale: "en" }) }));
it("copies the full identifier behind abbreviated text and reports failure locally for retry", async () => {
  const writeText = vi.fn().mockRejectedValueOnce(new Error("denied")).mockResolvedValueOnce();
  Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText } });
  render(<Mono copyable title="0x-full-value">0x…value</Mono>);
  await act(async () => fireEvent.click(screen.getByRole("button", { name: "Copy" })));
  expect(writeText).toHaveBeenCalledWith("0x-full-value");
  await act(async () => fireEvent.click(screen.getByRole("button", { name: "Copy failed; retry" })));
  expect(screen.getByRole("button", { name: "Copied" })).toBeTruthy();
});
it("does not show stale copy success after the value changes", async () => {
  let finish;
  Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText: () => new Promise(resolve => { finish = resolve; }) } });
  const view = render(<Mono copyable>old</Mono>);
  fireEvent.click(screen.getByRole("button", { name: "Copy" }));
  view.rerender(<Mono copyable>new</Mono>);
  await act(async () => finish());
  expect(screen.queryByRole("button", { name: "Copied" })).toBeNull();
  expect(screen.getByRole("button", { name: "Copy" })).toBeEnabled();
});

it("defers technical evidence until expanded and releases it when collapsed", () => {
  const serialize = vi.fn(() => <pre>large evidence</pre>);
  render(<TechDetails summary="Raw response">{serialize}</TechDetails>);
  expect(serialize).not.toHaveBeenCalled();
  const details = screen.getByText("Raw response").closest("details");
  details.open = true;
  fireEvent(details, new Event("toggle"));
  expect(screen.getByText("large evidence")).toBeInTheDocument();
  expect(serialize).toHaveBeenCalledTimes(1);
  details.open = false;
  fireEvent(details, new Event("toggle"));
  expect(screen.queryByText("large evidence")).toBeNull();
});

it("releases expanded evidence on inherited or explicit hide and restores it on return", () => {
  const serialize = vi.fn(() => <pre>retained raw evidence</pre>);
  const tree = (toolActive, detailsActive) => <ToolActivityProvider active={toolActive}><TechDetails summary="Response evidence" active={detailsActive}>{serialize}</TechDetails></ToolActivityProvider>;
  const view = render(tree(true, true));
  const details = screen.getByText("Response evidence").closest("details");
  details.open = true;
  fireEvent(details, new Event("toggle"));
  expect(screen.getByText("retained raw evidence")).toBeInTheDocument();
  const materialized = serialize.mock.calls.length;
  view.rerender(tree(false, true));
  expect(screen.queryByText("retained raw evidence")).toBeNull();
  expect(serialize).toHaveBeenCalledTimes(materialized);
  view.rerender(tree(true, false));
  expect(screen.queryByText("retained raw evidence")).toBeNull();
  expect(serialize).toHaveBeenCalledTimes(materialized);
  view.rerender(tree(true, true));
  expect(details.open).toBe(true);
  expect(screen.getByText("retained raw evidence")).toBeInTheDocument();
});
