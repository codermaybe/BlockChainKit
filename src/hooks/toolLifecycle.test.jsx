import { act, cleanup, fireEvent, render, renderHook, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { ToolActivityProvider, useToolActive } from "../state/ToolLifecycleContext.jsx";
import { useSensitiveInput } from "./useSensitiveInput.js";
import { useAbiDescription } from "./useAbiDescription.js";
import { describeEvmAbi } from "../native/client.js";
vi.mock("../native/client.js", () => ({ describeEvmAbi: vi.fn() }));
beforeEach(() => { vi.resetAllMocks(); vi.useFakeTimers(); });
afterEach(() => { cleanup(); vi.clearAllTimers(); vi.useRealTimers(); });
function Draft() {
  const secret = useSensitiveInput();
  return <><input aria-label="secret" value={secret.value} onChange={event => secret.setValue(event.target.value)} /><button onClick={secret.toggleReveal}>reveal</button><span>{String(secret.revealed)}</span></>;
}
it("composes nested activity without allowing a child to reactivate a hidden page", () => {
  function Probe() { return <span>{String(useToolActive())}</span>; }
  const view = render(<ToolActivityProvider active={false}><ToolActivityProvider active><Probe /></ToolActivityProvider></ToolActivityProvider>);
  expect(screen.getByText("false")).toBeInTheDocument();
  view.rerender(<ToolActivityProvider active><ToolActivityProvider active={false}><Probe /></ToolActivityProvider></ToolActivityProvider>);
  expect(screen.getByText("false")).toBeInTheDocument();
});
it("clears hidden signing drafts and their revealed state while keeping the component mounted", () => {
  const view = render(<ToolActivityProvider active><Draft /></ToolActivityProvider>);
  fireEvent.change(screen.getByLabelText("secret"), { target: { value: "synthetic-secret" } });
  fireEvent.click(screen.getByText("reveal"));
  view.rerender(<ToolActivityProvider active={false}><Draft /></ToolActivityProvider>);
  expect(screen.getByLabelText("secret")).toHaveValue("");
  expect(screen.getByText("false")).toBeInTheDocument();
  view.rerender(<ToolActivityProvider active><Draft /></ToolActivityProvider>);
  expect(screen.getByLabelText("secret")).toHaveValue("");
});
it("pauses ABI IPC while hidden and rejects a late description before refreshing the current draft", async () => {
  let finish;
  describeEvmAbi.mockImplementationOnce(() => new Promise(resolve => { finish = resolve; }));
  const { result, rerender } = renderHook(({ active }) => useAbiDescription("draft", active), { initialProps: { active: true } });
  await act(async () => vi.advanceTimersByTimeAsync(200));
  rerender({ active: false });
  await act(async () => finish({ functions: [{ signature: "late()" }], events: [] }));
  expect(result.current.description.functions).toEqual([]);
  await act(async () => vi.advanceTimersByTimeAsync(500));
  expect(describeEvmAbi).toHaveBeenCalledTimes(1);
  describeEvmAbi.mockResolvedValue({ functions: [{ signature: "current()" }], events: [] });
  rerender({ active: true });
  await act(async () => vi.advanceTimersByTimeAsync(200));
  expect(result.current.description.functions[0].signature).toBe("current()");
});
