import { useEffect, useEffectEvent, useRef } from "react";
import { useToolNavigation } from "../state/ToolNavigationContext.jsx";

// Apply navigation drafts once, only after the destination becomes visible.
// No background requests or signing authority can be transferred by this hook.
export function useToolHandoff(kind, active, apply) {
  const { request } = useToolNavigation();
  const applied = useRef(null);
  const applyEvent = useEffectEvent(apply);
  useEffect(() => {
    if (!active || request?.payload?.kind !== kind || applied.current === request.token) return;
    applied.current = request.token;
    applyEvent(request.payload);
  }, [active, kind, request]);
}
