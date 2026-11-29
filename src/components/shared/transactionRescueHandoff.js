import { transactionConnection } from "./transactionDebugHandoff.js";

// A navigation draft is never source evidence or permission to send a transaction.
export function transactionRescueHandoff(payload) {
  if (payload?.kind !== "transaction-rescue") return null;
  if (payload.hash != null && !/^0x[\da-f]{64}$/i.test(payload.hash)) return null;
  if (payload.address != null && !/^0x[\da-f]{40}$/i.test(payload.address)) return null;
  if (!payload.hash && !payload.address) return null;
  if (payload.action != null && !["speed_up", "cancel"].includes(payload.action)) return null;
  const connection = transactionConnection(payload);
  return connection ? { hash: payload.hash, address: payload.address, action: payload.action || "speed_up", connection } : null;
}
