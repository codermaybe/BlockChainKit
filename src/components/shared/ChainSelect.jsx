import React, { useEffect, useId, useLayoutEffect, useMemo, useRef, useState } from "react";
import { Select, theme } from "antd";

const PAGE_SIZE = 60;
const LIST_HEIGHT = 256;
const EMPTY_OPTIONS = [];

export default function ChainSelect({ options = EMPTY_OPTIONS, value, onChange, onSelect, disabled = false, ...props }) {
  const { token } = theme.useToken();
  const id = `chain-select-${useId().replace(/:/g, "")}`;
  const selectRef = useRef(null);
  const [open, setOpen] = useState(false);
  const keyboardScroll = useRef(false);
  const [search, setSearch] = useState("");
  const [count, setCount] = useState(PAGE_SIZE);
  const [activeIndex, setActiveIndex] = useState(0);
  const byValue = useMemo(() => new Map(options.map(option => [option.value, option])), [options]);
  const filtered = useMemo(() => {
    const query = search.trim().toLowerCase();
    return query ? options.filter(option => option.label.toLowerCase().includes(query)) : options;
  }, [options, search]);
  const visible = useMemo(() => filtered.slice(0, count).map((option, index) => ({
    ...option,
    "data-chain-index": index,
    // Keep option objects stable while moving the keyboard or mouse cursor.
    style: {
      ...option.style,
      backgroundColor: option.value === value ? token.controlItemBgActive : "transparent",
    },
  })), [filtered, count, token.controlItemBgActive, value]);

  const reset = () => {
    setSearch("");
    setCount(PAGE_SIZE);
    setActiveIndex(0);
  };
  useEffect(() => {
    setSearch("");
    setCount(PAGE_SIZE);
    setActiveIndex(0);
  }, [options]);
  useEffect(() => {
    if (disabled) {
      setOpen(false);
      setSearch("");
      setCount(PAGE_SIZE);
      setActiveIndex(0);
    }
  }, [disabled]);
  useLayoutEffect(() => {
    if (open && keyboardScroll.current) {
      keyboardScroll.current = false;
      selectRef.current?.scrollTo({ index: activeIndex, align: "auto" });
    }
  }, [activeIndex, count, open]);

  const changeOpen = (next) => {
    reset();
    if (next) {
      const selectedIndex = options.findIndex(option => option.value === value);
      setActiveIndex(selectedIndex >= 0 && selectedIndex < PAGE_SIZE ? selectedIndex : 0);
    }
    setOpen(next && !disabled);
  };
  const choose = (nextValue) => {
    const option = byValue.get(nextValue);
    if (nextValue !== value) onChange?.(nextValue, option);
    onSelect?.(nextValue, option);
    changeOpen(false);
  };
  const handleKeyDown = (event) => {
    if (!open || disabled || event.isComposing || event.nativeEvent.isComposing
      || event.keyCode === 229 || event.altKey || event.ctrlKey || event.metaKey) return;
    const step = Math.max(1, Math.floor(LIST_HEIGHT / token.controlHeight));
    const next = {
      ArrowDown: activeIndex + 1,
      ArrowUp: activeIndex - 1,
      PageDown: activeIndex + step,
      PageUp: activeIndex - step,
      Home: 0,
      End: filtered.length - 1,
    }[event.key];
    if (next !== undefined && filtered.length) {
      event.preventDefault();
      event.stopPropagation();
      const index = Math.max(0, Math.min(next, filtered.length - 1));
      setCount(current => Math.max(current, Math.ceil((index + 1) / PAGE_SIZE) * PAGE_SIZE));
      keyboardScroll.current = true;
      setActiveIndex(index);
    } else if (event.key === "Enter" || event.key === "Tab") {
      event.stopPropagation();
      if (event.key === "Enter") event.preventDefault();
      const option = filtered[activeIndex];
      if (option) choose(option.value);
      else changeOpen(false);
    }
  };

  return (
    <div style={{ display: "contents" }} onKeyDownCapture={handleKeyDown}>
      <Select
        {...props}
        ref={selectRef}
        value={value}
        disabled={disabled}
        open={open && !disabled}
        onOpenChange={changeOpen}
        options={visible}
        virtual
        listHeight={LIST_HEIGHT}
        listItemHeight={token.controlHeight}
        showSearch={{
          searchValue: search,
          filterOption: false,
          onSearch: (query) => {
            setSearch(query);
            setCount(PAGE_SIZE);
            setActiveIndex(0);
          },
        }}
        labelRender={({ value: selected, label }) => byValue.get(selected)?.label ?? label ?? selected}
        onChange={(nextValue) => onChange?.(nextValue, byValue.get(nextValue))}
        onSelect={(nextValue) => onSelect?.(nextValue, byValue.get(nextValue))}
        onPopupScroll={(event) => {
          const { scrollTop, scrollHeight, clientHeight } = event.target;
          if (scrollHeight - scrollTop - clientHeight <= token.controlHeight * 2) {
            setCount(current => Math.min(filtered.length, current + PAGE_SIZE));
          }
          const rowTop = activeIndex * token.controlHeight;
          if (rowTop + token.controlHeight <= scrollTop || rowTop >= scrollTop + clientHeight) {
            setActiveIndex(Math.max(0, Math.min(filtered.length - 1, Math.floor(scrollTop / token.controlHeight))));
          }
        }}
        // Use the public input slot to point at the real, visible option, not
        // AntD's hidden virtual accessibility rows with its independent cursor.
        components={{ input: <input
          aria-controls={`${id}-list`}
          aria-owns={`${id}-list`}
          aria-activedescendant={open && visible[activeIndex] ? `${id}-option-${activeIndex}` : undefined}
        /> }}
        popupRender={(menu) => (
          <div id={`${id}-list`} role="listbox" onMouseMove={(event) => {
            const row = event.target.closest("[data-chain-index]");
            if (row) setActiveIndex(Number(row.dataset.chainIndex));
          }}>
            <style>{`#${id}-list [role="listbox"] { display: none; }
              #${id}-list [data-chain-index="${activeIndex}"] { background-color: ${token.controlItemBgHover} !important; }`}</style>
            {menu}
          </div>
        )}
        optionRender={(option, { index }) => (
          <span id={`${id}-option-${index}`} role="option" aria-selected={option.value === value}
            aria-posinset={index + 1} aria-setsize={filtered.length}>
            {option.label}
          </span>
        )}
      />
    </div>
  );
}
