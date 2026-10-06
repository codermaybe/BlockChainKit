import { useEffect, useState } from "react";
import { describeEvmAbi } from "../native/client.js";

const EMPTY = { functions: [], events: [] };

// Only coordinates this view's draft. Native owns ABI semantics. A changed
// draft hides the old description immediately and rejects late IPC replies.
export function useAbiDescription(abi) {
  const input = typeof abi === "string" ? abi : JSON.stringify(abi);
  const [snapshot, setSnapshot] = useState(null);
  useEffect(() => {
    if (!input) return;
    let closed = false;
    const timer = setTimeout(() => {
      describeEvmAbi(input).then(
        (description) => { if (!closed) setSnapshot({ input, description, error: "" }); },
        (cause) => { if (!closed) setSnapshot({ input, description: EMPTY, error: cause.message }); },
      );
    }, 200);
    return () => { closed = true; clearTimeout(timer); };
  }, [input]);
  if (!input) return { description: EMPTY, error: "", loading: false };
  if (snapshot?.input !== input) return { description: EMPTY, error: "", loading: true };
  return { description: snapshot.description, error: snapshot.error, loading: false };
}
