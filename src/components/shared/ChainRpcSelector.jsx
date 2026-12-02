import React, { useState } from "react";
import { useI18n } from "../../lib/i18n.jsx";
import { Field } from "../kit/workspace.jsx";

import PublicRpcEditor from "./PublicRpcEditor.jsx";
import ConnectionCredentialControl from "./ConnectionCredentialControl.jsx";
import ChainSelect from "./ChainSelect.jsx";

// Chain select plus a read-only RPC line; the endpoint editor only opens on demand.
// Explorer-only tools pass showRpc={false} because they never use the RPC endpoint.
export default function ChainRpcSelector({
  chainKey,
  chainId,
  rpc,
  chainOptions = [],
  onChangeChain,
  onChangeRpc,
  disabled = false,
  chainLabel,
  family = "evm_rpc",
  showRpc = true,
}) {
  const { t, locale } = useI18n();
  const [editing, setEditing] = useState(false);

  return (
    <div className="flex flex-col gap-2">
      <Field label={chainLabel || t("chainRpc.chain")}>
        <ChainSelect
          style={{ width: "100%" }}
          options={chainOptions}
          value={chainKey}
          onChange={(value) => { setEditing(false); onChangeChain(value); }}
          disabled={disabled}
          aria-label={chainLabel || t("chainRpc.chain")}
        />
        {family === "evm_rpc" && <p className="m-0 mt-1 text-xs text-muted-foreground">{locale === "zh" ? "当前目录支持18位原生币EVM网络；不保证节点在线。" : "This catalog supports EVM networks with 18-decimal native currencies; nodes are not guaranteed online."}</p>}
      </Field>
      {showRpc ? (
        <>
          <div className="flex min-w-0 items-center gap-2 text-xs">
            <span className="shrink-0 text-muted-foreground">RPC</span>
            <span title={rpc} className="min-w-0 flex-1 truncate font-mono text-foreground/80">{rpc || t("chainRpc.placeholder")}</span>
            <button
              type="button"
              disabled={disabled}
              onClick={() => setEditing((open) => !open)}
              className="shrink-0 font-medium text-primary hover:underline disabled:pointer-events-none disabled:opacity-50"
            >
              {editing ? t("chainRpc.cancel") : t("chainRpc.edit")}
            </button>
          </div>
          {editing ? (
            <PublicRpcEditor
              key={`${chainKey}:${rpc}`}
              family={family}
              chainKey={chainKey}
              chainId={chainId}
              value={rpc}
              onSave={(value) => { setEditing(false); onChangeRpc(value); }}
              placeholder={t("chainRpc.placeholder")}
              disabled={disabled}
            />
          ) : null}
          {rpc?.includes("{credential}") && <ConnectionCredentialControl key={`credential:${rpc}`} family={family} endpoint={rpc} />}
        </>
      ) : null}
    </div>
  );
}
