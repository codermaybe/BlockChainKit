import { useId, useState } from "react";
import { Input } from "antd";
import { useAddressBook } from "../../state/AddressBookContext.jsx";
import { labelNetworkKey } from "../../native/addressBook.js";
export default function AddressInput({ chainId, onChange, onBlur, onFocus, onKeyDown, onPressEnter, ...props }) {
  const id = useId();
  const [focused, setFocused] = useState(false);
  const [dismissed, setDismissed] = useState(false);
  const [selected, setSelected] = useState(-1);
  const { labels } = useAddressBook();
  const options = labels.filter(entry => entry.chain_id === labelNetworkKey(chainId));
  const query = String(props.value || "").trim().replace(/^@/, "").toLocaleLowerCase();
  const matches = options.filter(entry => entry.label.toLocaleLowerCase().includes(query) || entry.address.toLowerCase().includes(query)).slice(0, 20);
  const open = focused && !dismissed && !props.disabled && matches.length > 0;
  const activeIndex = selected < matches.length ? selected : -1;
  const choose = entry => {
    onChange?.({ target: { value: entry.address } });
    setDismissed(true); setSelected(-1);
  };
  return <div className="relative min-w-0">
    <Input {...props} role="combobox" aria-autocomplete="list" aria-expanded={open} aria-controls={open ? id : undefined}
      aria-activedescendant={open && activeIndex >= 0 ? `${id}-${activeIndex}` : undefined}
      onFocus={event => { setFocused(true); setDismissed(false); onFocus?.(event); }}
      onChange={event => { setDismissed(false); setSelected(-1); onChange?.(event); }}
      onKeyDown={event => {
        if (event.nativeEvent?.isComposing || event.isComposing || event.keyCode === 229) return;
        if ((event.key === "ArrowDown" || event.key === "ArrowUp") && matches.length) {
          event.preventDefault(); setDismissed(false);
          setSelected(event.key === "ArrowDown" ? (activeIndex + 1) % matches.length : (activeIndex <= 0 ? matches.length - 1 : activeIndex - 1));
        } else if (event.key === "Escape" && open) {
          event.preventDefault(); event.stopPropagation(); setDismissed(true);
        } else if (event.key === "Enter" && open && (activeIndex >= 0 || String(props.value || "").startsWith("@") && matches.length === 1)) {
          event.preventDefault(); event.stopPropagation(); choose(matches[Math.max(0, activeIndex)]);
        } else if (event.key === "Enter") onPressEnter?.(event);
        if (!event.defaultPrevented) onKeyDown?.(event);
      }}
      onBlur={event => {
    setFocused(false); setSelected(-1);
    const value = event.target.value.trim();
    if (value.startsWith("@")) {
      const matches = options.filter(entry => entry.label.toLocaleLowerCase() === value.slice(1).toLocaleLowerCase());
      if (matches.length === 1) onChange?.({ target: { value: matches[0].address } });
    }
    onBlur?.(event);
  }} />
    {open && <div id={id} role="listbox" className="absolute left-0 right-0 z-30 mt-1 max-h-48 overflow-auto rounded-md border border-border bg-card p-1 text-card-foreground">
      {matches.map((entry, index) => <div key={entry.address} id={`${id}-${index}`} role="option" aria-selected={activeIndex === index}
        className={`cursor-pointer rounded px-2 py-1.5 text-xs hover:bg-accent ${activeIndex === index ? "bg-accent" : ""}`}
        onMouseDown={event => event.preventDefault()} onClick={() => choose(entry)}>
        <div className="font-medium">{entry.label}</div><div className="truncate font-mono text-muted-foreground">{entry.address}</div>
      </div>)}
    </div>}
  </div>;
}
export function AddressName({ address, chainId }) {
  const { labels } = useAddressBook();
  const match = labels.find(entry => entry.chain_id === labelNetworkKey(chainId) && entry.address.toLowerCase() === address?.toLowerCase());
  return match ? <small className="ml-1 text-xs text-muted-foreground">{match.label}</small> : null;
}
