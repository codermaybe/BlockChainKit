import { useId } from "react";
import { Input } from "antd";
import { useAddressBook } from "../../state/AddressBookContext.jsx";
import { labelNetworkKey } from "../../native/addressBook.js";
export default function AddressInput({ chainId, onChange, onBlur, ...props }) {
  const id = useId();
  const { labels } = useAddressBook();
  const options = labels.filter(entry => entry.chain_id === labelNetworkKey(chainId));
  return <><Input {...props} list={id} onChange={onChange} onBlur={event => {
    const value = event.target.value.trim();
    if (value.startsWith("@")) {
      const matches = options.filter(entry => entry.label.toLocaleLowerCase() === value.slice(1).toLocaleLowerCase());
      if (matches.length === 1) onChange?.({ target: { value: matches[0].address } });
    }
    onBlur?.(event);
  }} /><datalist id={id}>{options.map(entry => <option key={entry.address} value={entry.address}>@{entry.label}</option>)}</datalist></>;
}
export function AddressName({ address, chainId }) {
  const { labels } = useAddressBook();
  const match = labels.find(entry => entry.chain_id === labelNetworkKey(chainId) && entry.address.toLowerCase() === address?.toLowerCase());
  return match ? <small className="ml-1 text-xs text-muted-foreground">{match.label}</small> : null;
}
