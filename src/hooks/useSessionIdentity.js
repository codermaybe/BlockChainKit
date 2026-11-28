import { useToolActive } from "../state/ToolLifecycleContext.jsx";
import { useCallback, useEffect, useRef, useState } from "react";
import { importSessionIdentity, revokeSessionIdentity } from "../native/client.js";

// This view holds only an opaque reference. Native owns the shared session
// identity; unmounting must not revoke it while an authorized write uses it.
export function useSessionIdentity(requestedActive = true) {
  const active = useToolActive(requestedActive);
  const [identity, setIdentity] = useState(null);
  const [forgetting, setForgetting] = useState(false);
  const [notice, setNotice] = useState(null);
  const current = useRef({ live: false, active: false, generation: 0, identity: null, forgetting: false });

  useEffect(() => {
    const view = current.current;
    view.live = true;
    return () => { view.live = false; view.generation++; };
  }, []);

  useEffect(() => {
    const view = current.current;
    view.active = active;
    return () => { view.active = false; view.generation++; };
  }, [active]);

  const getIdentity = useCallback(async (secret, { signal } = {}) => {
    const view = current.current;
    if (!view.live || !view.active || view.forgetting || signal?.aborted) return null;
    const generation = view.generation;
    const next = secret ? await importSessionIdentity(secret) : view.identity;
    if (!view.live || !view.active || view.generation !== generation || signal?.aborted) return null;
    view.identity = next;
    setIdentity(next);
    if (next) setNotice(null);
    return next;
  }, []);

  const forgetIdentity = useCallback(async () => {
    const view = current.current;
    if (!view.live || !view.active || !view.identity || view.forgetting) return false;
    const reference = view.identity.reference;
    ++view.generation;
    view.forgetting = true;
    setForgetting(true);
    setNotice(null);
    try {
      await revokeSessionIdentity(reference);
      if (!view.live || view.identity?.reference !== reference) return false;
      view.identity = null;
      setIdentity(null);
      setNotice({ kind: "forgotten" });
      return true;
    } catch (cause) {
      if (view.live && view.identity?.reference === reference) {
        setNotice({ kind: "error", message: cause?.message || "Native Core request failed" });
      }
      return false;
    } finally {
      if (view.live) {
        view.forgetting = false;
        setForgetting(false);
      }
    }
  }, []);

  return { identity, getIdentity, forgetIdentity, forgetting, notice };
}
