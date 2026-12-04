import React, { createContext, useContext, useEffect, useId, useLayoutEffect, useMemo, useRef, useState } from "react";
import { Select, theme } from "antd";

const LIST_HEIGHT = 256;
const EMPTY_OPTIONS = [];
const PopupVisibility = createContext(false);

function PopupLifetime({ children }) {
  // AntD caches popupRender's result after closing. Context still updates that
  // cached subtree, so release the virtual list without remounting the input.
  return useContext(PopupVisibility) ? children : null;
}

export default function ChainSelect({
  options = EMPTY_OPTIONS, value, onChange, onSelect, disabled = false, labelRender,
  onOpenChange, onPopupScroll, ...props
}) {
  const { token } = theme.useToken();
  const id = `chain-select-${useId().replace(/:/g, "")}`;
  const selectRef = useRef(null);
  const composing = useRef(false);
  const keyboardScroll = useRef(false);
  const [open, setOpen] = useState(false);
  const [search, setSearch] = useState("");
  const [activeIndex, setActiveIndex] = useState(0);
  const byValue = useMemo(() => {
    const map = new Map();
    for (const option of options) map.set(option.value, option);
    return map;
  }, [options]);
  const filtered = useMemo(() => {
    const query = search.trim().toLowerCase();
    return query ? options.filter(option => option.label.toLowerCase().includes(query)) : options;
  }, [options, search]);
  const enabledIndex = (start, direction = 1) => {
    for (let index = start; index >= 0 && index < filtered.length; index += direction) {
      if (!filtered[index].disabled) return index;
    }
    return -1;
  };

  useEffect(() => {
    setSearch("");
    setActiveIndex(0);
  }, [options]);
  useEffect(() => {
    if (disabled) {
      setOpen(false);
      setSearch("");
    }
  }, [disabled]);
  useLayoutEffect(() => {
    if (open && keyboardScroll.current) {
      keyboardScroll.current = false;
      selectRef.current?.scrollTo({ index: activeIndex, align: "auto" });
    }
  }, [activeIndex, open]);

  const changeOpen = (next) => {
    setSearch("");
    const selectedIndex = options.findIndex(option => option.value === value && !option.disabled);
    setActiveIndex(next && selectedIndex >= 0 ? selectedIndex : 0);
    keyboardScroll.current = next;
    setOpen(next && !disabled);
    onOpenChange?.(next && !disabled);
  };
  const choose = (option) => {
    if (option && !option.disabled) {
      if (option.value !== value) onChange?.(option.value, option);
      onSelect?.(option.value, option);
    }
    changeOpen(false);
  };
  // AntD owns virtualization and pointer scrolling. Its public API has
  // no active-index setter or Home/End/Page navigation, so keep one keyboard
  // cursor and point accessibility at the real rendered row, not its hidden
  // virtual accessibility proxy. No catalog slicing or option cloning occurs.
  const handleKeyDown = (event) => {
    if (!open || disabled) return;
    if (composing.current || event.nativeEvent.isComposing || event.keyCode === 229) {
      // Do not let AntD interpret an IME confirmation as option selection.
      event.stopPropagation();
      return;
    }
    if (event.altKey || event.ctrlKey || event.metaKey) return;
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
      const direction = event.key === "End" || event.key === "ArrowUp" || event.key === "PageUp" ? -1 : 1;
      const index = enabledIndex(Math.max(0, Math.min(next, filtered.length - 1)), direction);
      if (index >= 0) {
        keyboardScroll.current = true;
        setActiveIndex(index);
        // Also reveal an unchanged cursor after a pointer scroll.
        if (index === activeIndex) selectRef.current?.scrollTo({ index, align: "auto" });
      }
    } else if (event.key === "Enter" || event.key === "Tab") {
      event.stopPropagation();
      if (event.key === "Enter") event.preventDefault();
      choose(filtered[enabledIndex(activeIndex)]);
    }
  };
  const cursor = filtered[activeIndex]?.disabled ? enabledIndex(activeIndex) : activeIndex;

  return (
    <div style={{ display: "contents" }} onKeyDownCapture={handleKeyDown}
      onCompositionStartCapture={() => { composing.current = true; }}
      onCompositionEndCapture={() => { composing.current = false; }}>
      <PopupVisibility value={open && !disabled}>
      <Select
        {...props}
        ref={selectRef}
        value={value}
        disabled={disabled}
        open={open && !disabled}
        onOpenChange={changeOpen}
        options={open && !disabled ? filtered : EMPTY_OPTIONS}
        virtual
        listHeight={LIST_HEIGHT}
        listItemHeight={token.controlHeight}
        showSearch={{
          searchValue: search,
          filterOption: false,
          onSearch: (query) => {
            setSearch(query);
            setActiveIndex(0);
          },
        }}
        labelRender={labelRender ?? (({ value: selected, label }) => byValue.get(selected)?.label ?? label ?? selected)}
        onChange={(nextValue) => onChange?.(nextValue, byValue.get(nextValue))}
        onSelect={(nextValue) => onSelect?.(nextValue, byValue.get(nextValue))}
        onPopupScroll={(event) => {
          const { scrollTop, clientHeight } = event.target;
          const rowTop = cursor * token.controlHeight;
          if (rowTop + token.controlHeight <= scrollTop || rowTop >= scrollTop + clientHeight) {
            const index = enabledIndex(Math.max(0, Math.floor(scrollTop / token.controlHeight)));
            setActiveIndex(index);
          }
          onPopupScroll?.(event);
        }}
        components={{ input: <input
          aria-controls={`${id}-list`}
          aria-owns={`${id}-list`}
          aria-activedescendant={open && !disabled && filtered[cursor] ? `${id}-option-${cursor}` : undefined}
        /> }}
        popupRender={(menu) => (
          <PopupLifetime>
          <div id={`${id}-list`} role="listbox" className="chain-select-list"
            style={{ "--chain-option-active": token.controlItemBgHover, "--chain-option-selected": token.controlItemBgActive }}
            onMouseMove={(event) => {
              const row = event.target.closest("[data-chain-index]");
              if (row && !filtered[Number(row.dataset.chainIndex)]?.disabled) setActiveIndex(Number(row.dataset.chainIndex));
            }}>
            <style>{'.chain-select-list [role="listbox"] { display: none; }'}</style>
            {menu}
          </div>
          </PopupLifetime>
        )}
        optionRender={(option, { index }) => (
          <span id={`${id}-option-${index}`} role="option" data-chain-index={index}
            data-chain-active={index === cursor} aria-selected={option.value === value}
            aria-disabled={option.data.disabled || undefined}
            aria-posinset={index + 1} aria-setsize={filtered.length}>
            {option.label}
          </span>
        )}
      />
      </PopupVisibility>
    </div>
  );
}
