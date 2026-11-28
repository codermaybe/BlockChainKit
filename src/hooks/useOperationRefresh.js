import { useEffect, useEffectEvent, useRef } from "react";
import { getOperation, waitForOperation } from "../native/client.js";
import { useToolActive } from "../state/ToolLifecycleContext.jsx";

const WAITING = new Set(["prepared", "running", "cancel_requested", "broadcasting"]);

// Reopening observes the durable task already started by the user. It must
// never create a replacement task or repeat an authorization.
export function useOperationRefresh(operation, requestedActive, onSnapshot, onError) {
  const active = useToolActive(requestedActive);
  const id = operation?.id;
  const hidden = useRef(null);
  // Use the latest committed callbacks without restarting the observation or
  // exposing callbacks from a render that suspends before it can commit.
  const publishSnapshot = useEffectEvent(onSnapshot);
  const publishError = useEffectEvent(cause => onError?.(cause));

  useEffect(() => {
    if (!active) { hidden.current = id; return; }
    if (!id || hidden.current !== id) return;
    hidden.current = null;
    const controller = new AbortController();
    (async () => {
      try {
        let next = await getOperation(id);
        if (controller.signal.aborted || !next) return;
        publishSnapshot(next);
        if (WAITING.has(next.state)) {
          next = await waitForOperation(next, { signal: controller.signal });
          if (!controller.signal.aborted) publishSnapshot(next);
        }
      } catch (cause) {
        if (controller.signal.aborted) return;
        if (cause.operation) publishSnapshot(cause.operation);
        publishError(cause);
      }
    })();
    return () => controller.abort();
  }, [active, id]);
}
