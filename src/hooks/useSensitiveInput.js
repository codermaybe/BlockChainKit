import { useToolActive } from "../state/ToolLifecycleContext.jsx";
import { useCallback, useEffect, useRef, useState } from "react";

export function useSensitiveInput(initialValue = "", requestedActive = true) {
  const active = useToolActive(requestedActive);
  const [value, setValue] = useState(initialValue);
  const [revealed, setRevealed] = useState(false);
  const valueRef = useRef(initialValue);

  valueRef.current = value;

  const clear = useCallback(() => {
    setValue("");
    valueRef.current = "";
    setRevealed(false);
  }, []);

  useEffect(() => {
    if (!active) clear();
    return () => { valueRef.current = ""; };
  }, [active, clear]);

  const getOnce = () => {
    const current = valueRef.current;
    clear();
    return current;
  };

  return {
    value,
    revealed,
    setValue,
    setRevealed,
    toggleReveal: () => setRevealed((next) => !next),
    clear,
    getOnce,
  };
}
