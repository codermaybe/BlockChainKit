import { createContext, useCallback, useContext, useEffect, useState } from "react";
import { listAddressLabels } from "../native/addressBook.js";
const EMPTY = { labels: [], error: "", refresh: async () => {} };
const AddressBookContext = createContext(EMPTY);
export function AddressBookProvider({ children }) {
  const [labels, setLabels] = useState([]);
  const [error, setError] = useState("");
  const refresh = useCallback(async () => { const result = await listAddressLabels(); setLabels(result); setError(""); }, []);
  useEffect(() => {
    let live = true;
    listAddressLabels().then(result => { if (live) setLabels(result); }).catch(cause => { if (live) setError(cause.message); });
    return () => { live = false; };
  }, []);
  return <AddressBookContext.Provider value={{ labels, error, refresh }}>{children}</AddressBookContext.Provider>;
}
export const useAddressBook = () => useContext(AddressBookContext);
