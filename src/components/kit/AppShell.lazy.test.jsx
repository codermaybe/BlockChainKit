import { lazy, useContext, useEffect, useState } from "react";
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import { useSensitiveInput } from "../../hooks/useSensitiveInput.js";
import { TaskCenterContext } from "../../state/TaskCenterContext.jsx";
import { useToolNavigation } from "../../state/ToolNavigationContext.jsx";
import { useToolActive } from "../../state/ToolLifecycleContext.jsx";
import AppShell from "./AppShell.jsx";

let tools, drawers;
const mounted = vi.fn();
const observing = vi.fn();
const stopped = vi.fn();
const drawerRendered = vi.fn();

vi.mock("../../lib/i18n.jsx", () => ({ useI18n: () => ({ t: key => key }) }));
vi.mock("../../state/AppSettingsContext.jsx", () => ({ useAppSettings: () => ({ preferredEvmChainKey: "eth-mainnet" }) }));
vi.mock("./DashboardPanel.jsx", () => ({ default: () => <p>Dashboard content</p> }));
vi.mock("./Sidebar.jsx", () => ({ default: ({ active, onSelect }) => <nav>
  {["dashboard", "units", "pending-a", "pending-b"].map(id => <button key={id} aria-current={id === active ? "page" : undefined} onClick={() => onSelect(id)}>{id}</button>)}
</nav> }));
vi.mock("./Topbar.jsx", () => ({ default: ({ title, onSettings, onLogs }) => <>
  <h1>{title}</h1><button onClick={onSettings}>Settings</button><button onClick={onLogs}>Tasks</button>
</> }));
vi.mock("../../config/shellNavigation.jsx", () => ({
  DEFAULT_SHELL_KEY: "dashboard",
  getShellItem: id => id === "dashboard" || tools[id] ? { id, labelKey: id, toolKey: id === "dashboard" ? undefined : id } : null,
  getShellGroup: () => null,
  getShellContent: (id, props) => { const Tool = tools[id]; return Tool ? <Tool {...props} /> : null; },
}));
vi.mock("../shared/GlobalSettingsDrawer.jsx", () => ({ default: props => <DrawerProbe kind="settings" {...props} /> }));
vi.mock("../shared/TaskLogDrawer.jsx", () => ({ default: props => <DrawerProbe kind="tasks" {...props} /> }));

function deferredTool(id) {
  let resolve;
  const promise = new Promise(done => { resolve = done; });
  const load = vi.fn(() => promise);
  return { Component: lazy(load), load, resolve: () => resolve({ default: () => <ToolProbe id={id} /> }) };
}

function ToolProbe({ id }) {
  const active = useToolActive();
  const secret = useSensitiveInput();
  const [draft, setDraft] = useState("");
  const openTask = useContext(TaskCenterContext);
  const { navigate: openTool, request } = useToolNavigation();
  useEffect(() => {
    if (request?.payload?.draft) setDraft(request.payload.draft);
  }, [request]);
  useEffect(() => { mounted(id); }, [id]);
  useEffect(() => {
    if (!active) return;
    observing(id);
    return () => stopped(id);
  }, [active, id]);
  return <section aria-label={`${id} tool`} data-active={String(active)}>
    <label>{id} draft<input value={draft} onChange={event => setDraft(event.target.value)} /></label>
    <label>{id} secret<input value={secret.value} onChange={event => secret.setValue(event.target.value)} /></label>
    <button onClick={() => openTask(42)}>Inspect task from {id}</button>
    <button onClick={() => openTool(id, { draft: `${id} handoff` })}>Load {id} draft</button>
  </section>;
}

function DrawerProbe({ kind, open, onClose, selectionRequest }) {
  const { navigate } = useToolNavigation();
  // Capture the public dismissal callback so the shell can receive a close
  // notification even while the drawer's lazy body has not committed.
  drawerRendered(kind, { onClose });
  const Content = drawers[kind].Content;
  const active = useToolActive();
  const secret = useSensitiveInput();
  return <section aria-label={`${kind} drawer`} hidden={!open} data-active={String(active)}>
    <button onClick={onClose}>Close {kind}</button>
    <label>{kind} secret<input value={secret.value} onChange={event => secret.setValue(event.target.value)} /></label>
    {kind === "tasks" && <span>Selected task: {selectionRequest?.id ?? "none"}</span>}
    {kind === "tasks" && <button onClick={() => navigate("units", { kind: "transaction-rescue" })}>Load tool draft</button>}
    {Content && <Content />}
  </section>;
}

beforeEach(() => {
  vi.clearAllMocks();
  localStorage.removeItem("chainkit-active-tool");
  tools = { units: () => <ToolProbe id="units" /> };
  drawers = { settings: {}, tasks: {} };
});
function navigate(id) { fireEvent.click(screen.getByRole("button", { name: id, exact: true })); }
function region(id) { return screen.getByLabelText(`${id} tool`); }

it("closes a task drawer when its context action opens a tool draft", async () => {
  render(<AppShell />);
  fireEvent.click(screen.getByRole("button", { name: "Tasks", exact: true }));
  await screen.findByRole("button", { name: "Load tool draft" });
  fireEvent.click(screen.getByRole("button", { name: "Load tool draft" }));
  await waitFor(() => expect(region("units")).toBeVisible());
  expect(screen.getByLabelText("tasks drawer")).not.toBeVisible();
  expect(screen.getByLabelText("tasks drawer")).toHaveAttribute("data-active", "false");
});

it("keeps the committed page active until a lazy tool is ready, then pauses it and clears only its secret", async () => {
  const next = deferredTool("pending-a"); tools["pending-a"] = next.Component;
  render(<AppShell />);
  navigate("units");
  fireEvent.change(screen.getByLabelText("units draft"), { target: { value: "retained draft" } });
  fireEvent.change(screen.getByLabelText("units secret"), { target: { value: "synthetic-secret" } });
  navigate("pending-a");
  expect(next.load).toHaveBeenCalledOnce();
  expect(region("units")).toBeVisible();
  expect(region("units")).toHaveAttribute("data-active", "true");
  expect(screen.getByLabelText("units secret")).toHaveValue("synthetic-secret");
  expect(stopped).not.toHaveBeenCalled();
  expect(screen.getByRole("heading")).toHaveTextContent("units");
  expect(screen.getByRole("main")).toHaveAttribute("aria-busy", "true");
  expect(screen.queryByRole("status")).toBeNull();

  await act(async () => next.resolve());
  expect(region("pending-a")).toBeVisible();
  expect(region("units")).not.toBeVisible();
  expect(region("units")).toHaveAttribute("data-active", "false");
  expect(screen.getByLabelText("units secret")).toHaveValue("");
  expect(stopped).toHaveBeenCalledExactlyOnceWith("units");
  expect(screen.getByRole("heading")).toHaveTextContent("pending-a");
  expect(screen.getByRole("main")).toHaveAttribute("aria-busy", "false");
  navigate("units");
  expect(screen.getByLabelText("units draft")).toHaveValue("retained draft");
  expect(screen.getByLabelText("units secret")).toHaveValue("");
  expect(mounted.mock.calls.filter(([id]) => id === "units")).toHaveLength(1);
  expect(localStorage.getItem("chainkit-active-tool")).toBe("units");
});

it("delivers handoffs only to their target without overwriting another retained draft", async () => {
  tools["pending-a"] = () => <ToolProbe id="pending-a" />;
  render(<AppShell />);
  navigate("units");
  fireEvent.change(screen.getByLabelText("units draft"), { target: { value: "retained units draft" } });
  navigate("pending-a");
  fireEvent.click(screen.getByRole("button", { name: "Load pending-a draft", exact: true }));
  await waitFor(() => expect(screen.getByLabelText("pending-a draft")).toHaveValue("pending-a handoff"));
  navigate("units");
  expect(screen.getByLabelText("units draft")).toHaveValue("retained units draft");
  fireEvent.click(screen.getByRole("button", { name: "Load units draft", exact: true }));
  await waitFor(() => expect(screen.getByLabelText("units draft")).toHaveValue("units handoff"));
  expect(screen.getByLabelText("pending-a draft")).toHaveValue("pending-a handoff");
});

it("allows a later tool to commit while an abandoned lazy import is still pending", async () => {
  const first = deferredTool("pending-a"), second = deferredTool("pending-b");
  tools["pending-a"] = first.Component; tools["pending-b"] = second.Component;
  render(<AppShell />);
  navigate("pending-a"); navigate("pending-b");
  expect(first.load).toHaveBeenCalledOnce();
  expect(second.load).toHaveBeenCalledOnce();
  await act(async () => second.resolve());
  expect(region("pending-b")).toBeVisible();
  expect(screen.queryByLabelText("pending-a tool")).toBeNull();
  expect(mounted).not.toHaveBeenCalledWith("pending-a");
  await act(async () => first.resolve());
  expect(region("pending-b")).toBeVisible();
  expect(screen.queryByLabelText("pending-a tool")).toBeNull();
  expect(mounted).not.toHaveBeenCalledWith("pending-a");
});

it("restores a saved lazy tool through a loading view and lets a new selection replace it before it mounts", async () => {
  const first = deferredTool("pending-a"), second = deferredTool("pending-b");
  tools["pending-a"] = first.Component; tools["pending-b"] = second.Component;
  localStorage.setItem("chainkit-active-tool", "pending-a");
  render(<AppShell />);
  expect(first.load).toHaveBeenCalledOnce();
  expect(screen.getByRole("status")).toBeVisible();
  expect(screen.queryByText("Dashboard content")).toBeNull();
  expect(screen.getByRole("heading")).toHaveTextContent("pending-a");
  expect(localStorage.getItem("chainkit-active-tool")).toBe("pending-a");
  navigate("pending-b");
  await act(async () => second.resolve());
  expect(region("pending-b")).toBeVisible();
  expect(screen.queryByRole("status")).toBeNull();
  expect(localStorage.getItem("chainkit-active-tool")).toBe("pending-b");
  await act(async () => first.resolve());
  expect(screen.queryByLabelText("pending-a tool")).toBeNull();
  expect(mounted).not.toHaveBeenCalledWith("pending-a");
});

it.each([["settings", "Settings"], ["tasks", "Tasks"]])("does not retain or reopen a cancelled first %s drawer while its lazy body is pending", async (kind, label) => {
  const body = deferredTool(`${kind}-body`);
  drawers[kind].Content = body.Component;
  render(<AppShell />);
  fireEvent.click(screen.getByRole("button", { name: label, exact: true }));
  await waitFor(() => expect(body.load).toHaveBeenCalledOnce());
  expect(screen.queryByLabelText(`${kind} drawer`)).toBeNull();
  act(() => drawerRendered.mock.calls.findLast(([name]) => name === kind)[1].onClose());
  navigate("units");
  expect(region("units")).toBeVisible();
  expect(screen.queryByLabelText(`${kind} drawer`)).toBeNull();
  await act(async () => body.resolve());
  expect(screen.queryByLabelText(`${kind} drawer`)).toBeNull();
  expect(mounted).not.toHaveBeenCalledWith(`${kind}-body`);
  fireEvent.click(screen.getByRole("button", { name: label, exact: true }));
  expect(await screen.findByLabelText(`${kind} drawer`)).toBeVisible();
});

it("clears a retained drawer secret on close and applies the latest task selection when reopened", async () => {
  render(<AppShell />);
  navigate("units");
  fireEvent.click(screen.getByRole("button", { name: "Tasks", exact: true }));
  expect(await screen.findByLabelText("tasks drawer")).toBeVisible();
  fireEvent.change(screen.getByLabelText("tasks secret"), { target: { value: "synthetic-secret" } });
  fireEvent.click(screen.getByRole("button", { name: "Close tasks", exact: true }));
  expect(screen.getByLabelText("tasks drawer")).not.toBeVisible();
  expect(screen.getByLabelText("tasks drawer")).toHaveAttribute("data-active", "false");
  expect(screen.getByLabelText("tasks secret")).toHaveValue("");
  fireEvent.click(screen.getByRole("button", { name: "Inspect task from units", exact: true }));
  expect(screen.getByLabelText("tasks drawer")).toBeVisible();
  expect(screen.getByText("Selected task: 42")).toBeVisible();
  expect(screen.getByLabelText("tasks secret")).toHaveValue("");
  fireEvent.click(screen.getByRole("button", { name: "Close tasks", exact: true }));
  fireEvent.click(screen.getByRole("button", { name: "Tasks", exact: true }));
  expect(screen.getByText("Selected task: none")).toBeVisible();
});
