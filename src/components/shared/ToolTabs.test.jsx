import { useState } from "react";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { expect, it } from "vitest";
import { ToolActivityProvider, useToolActive } from "../../state/ToolLifecycleContext.jsx";
import ToolTabs from "./ToolTabs.jsx";

function Draft({ name }) {
  const active = useToolActive();
  const [value, setValue] = useState("");
  return <><input aria-label={name} value={value} onChange={event => setValue(event.target.value)} /><span data-testid={`${name}-active`}>{String(active)}</span></>;
}

it("mounts tabs on first visit, retains drafts, and deactivates every hidden tree", async () => {
  const items = [{ key: "a", label: "First", children: <Draft name="first" /> }, { key: "b", label: "Second", children: <Draft name="second" /> }];
  const tree = active => <ToolActivityProvider active={active}><ToolTabs items={items} /></ToolActivityProvider>;
  const view = render(tree(true));
  expect(screen.queryByLabelText("second")).toBeNull();
  fireEvent.change(screen.getByLabelText("first"), { target: { value: "public draft" } });
  fireEvent.click(screen.getByRole("tab", { name: "Second" }));
  await screen.findByLabelText("second");
  expect(screen.getByLabelText("first")).toHaveValue("public draft");
  expect(screen.getByTestId("first-active")).toHaveTextContent("false");
  expect(screen.getByTestId("second-active")).toHaveTextContent("true");
  view.rerender(tree(false));
  expect(screen.getByTestId("second-active")).toHaveTextContent("false");
  view.rerender(tree(true));
  fireEvent.click(screen.getByRole("tab", { name: "First" }));
  await waitFor(() => expect(screen.getByTestId("first-active")).toHaveTextContent("true"));
  expect(screen.getByLabelText("first")).toHaveValue("public draft");
  expect(screen.getByTestId("second-active")).toHaveTextContent("false");
});
