import { createContext, useContext } from "react";

const ToolActivityContext = createContext(true);

export function useToolActive(active = true) {
  return useContext(ToolActivityContext) && active;
}

export function ToolActivityProvider({ active, children }) {
  const inheritedActive = useToolActive(active);
  return <ToolActivityContext.Provider value={inheritedActive}>{children}</ToolActivityContext.Provider>;
}
