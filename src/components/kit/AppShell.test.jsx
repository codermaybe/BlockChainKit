import React, { useState } from "react";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import AppShell from "./AppShell.jsx";

vi.mock("../../lib/i18n.jsx", () => ({ useI18n: () => ({ t: (key) => key }) }));
vi.mock("../../state/AppSettingsContext.jsx", () => ({ useAppSettings: () => ({ preferredEvmChainKey: "eth-mainnet" }) }));
vi.mock("./DashboardPanel.jsx", () => ({ default: () => <p>Dashboard content</p> }));
vi.mock("./Sidebar.jsx", () => ({ default: ({ onSelect }) => <nav>{["dashboard", "units", "abi-codec"].map(id => <button key={id} onClick={() => onSelect(id)}>{id}</button>)}</nav> }));
vi.mock("./Topbar.jsx", () => ({ default: ({ onSettings, onLogs, onAddressBook }) => <><button onClick={onSettings}>Settings</button><button onClick={onLogs}>Tasks</button><button onClick={onAddressBook}>Address book</button></> }));
vi.mock("../shared/AddressBookDrawer.jsx", () => ({ default: () => <p>Address book content</p> }));
vi.mock("../shared/GlobalSettingsDrawer.jsx", () => ({ default: () => <p>Settings content</p> }));
vi.mock("../shared/TaskLogDrawer.jsx", () => ({ default: () => <p>Tasks content</p> }));
vi.mock("../../config/shellNavigation.jsx", () => {
  function Draft({ active }) {
    const [draft, setDraft] = useState("");
    return <label>Retained draft<input value={draft} onChange={event => setDraft(event.target.value)} data-active={String(active)} /></label>;
  }
  return {
    DEFAULT_SHELL_KEY: "dashboard",
    getShellItem: (id) => ["dashboard", "units", "abi-codec", "settings"].includes(id) ? { id, toolKey: ["units", "abi-codec"].includes(id) ? id : undefined } : null,
    getShellGroup: () => null,
    getShellContent: (id, props) => id === "units" ? <Draft {...props} /> : <p>Codec content</p>,
  };
});

beforeEach(() => localStorage.removeItem("chainkit-active-tool"));

it("opens the address book directly from the topbar", async () => {
  render(<AppShell />);
  fireEvent.click(screen.getByRole("button", { name: "Address book" }));
  expect(await screen.findByText("Address book content")).toBeVisible();
});

it("retains visited drafts, marks inactive pages and loads drawers only on demand", async () => {
  render(<AppShell />);
  expect(screen.queryByText("Settings content")).toBeNull();
  expect(screen.queryByText("Tasks content")).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "units", exact: true }));
  fireEvent.change(screen.getByLabelText("Retained draft"), { target: { value: "12345" } });
  fireEvent.click(screen.getByRole("button", { name: "abi-codec", exact: true }));
  expect(screen.getByLabelText("Retained draft")).not.toBeVisible();
  expect(screen.getByLabelText("Retained draft")).toHaveAttribute("data-active", "false");
  fireEvent.click(screen.getByRole("button", { name: "units", exact: true }));
  expect(screen.getByLabelText("Retained draft")).toHaveValue("12345");
  expect(localStorage.getItem("chainkit-active-tool")).toBe("units");
  fireEvent.click(screen.getByRole("button", { name: "Settings", exact: true }));
  expect(await screen.findByText("Settings content")).toBeInTheDocument();
});

it("restores a valid last tool and ignores drawer or unknown ids", async () => {
  localStorage.setItem("chainkit-active-tool", "units");
  const view = render(<AppShell />);
  expect(screen.getByLabelText("Retained draft")).toBeVisible();
  view.unmount();
  localStorage.setItem("chainkit-active-tool", "settings");
  render(<AppShell />);
  await waitFor(() => expect(screen.getByText("Dashboard content")).toBeVisible());
});
