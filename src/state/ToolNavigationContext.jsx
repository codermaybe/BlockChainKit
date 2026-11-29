import { createContext, useContext } from "react";

// A one-shot draft handoff only; no signing authorization or execution travels
// between tools. The token allows consecutive handoffs of identical calldata.
export const ToolNavigationContext = createContext({ navigate: null, request: null, consume: null });
export function useToolNavigation() { return useContext(ToolNavigationContext); }
