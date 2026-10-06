import { act,renderHook } from "@testing-library/react";
import {expect,it} from "vitest";
import {useSensitiveInput} from "./useSensitiveInput.js";
it("clears a signing draft immediately on one-way import and exposes a stable cleanup callback",()=>{
 const {result,rerender,unmount}=renderHook(()=>useSensitiveInput());const clear=result.current.clear;
 act(()=>result.current.setValue("synthetic-session-secret"));let value;act(()=>{value=result.current.getOnce();});expect(value).toBe("synthetic-session-secret");expect(result.current.value).toBe("");expect(result.current.getOnce()).toBe("");rerender();expect(result.current.clear).toBe(clear);unmount();
});
