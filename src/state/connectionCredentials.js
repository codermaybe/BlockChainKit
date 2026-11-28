// Invalidation only: no credentials, references or authoritative snapshots are
// retained here. Active controls re-query Native Core after a local mutation.
const changes = new EventTarget();
const EVENT = "connection-credential-changed";

export function watchConnectionCredentialChanges({ family, endpoint }, refresh) {
  const receive = ({ detail }) => {
    if (detail.family === family && detail.endpoint === endpoint) refresh();
  };
  changes.addEventListener(EVENT, receive);
  return () => changes.removeEventListener(EVENT, receive);
}

export function notifyConnectionCredentialChange({ family, endpoint }) {
  changes.dispatchEvent(new CustomEvent(EVENT, { detail: { family, endpoint } }));
}
