import { useEffect, useState } from "react";
import { EVM_CHAIN_OPTIONS, getEvmChainByKey } from "../config/chainRegistry";
import { useAppSettings } from "../state/AppSettingsContext";

export function useChainRpc() {
  const settings = useAppSettings();
  const preferredChainKey = settings.preferredEvmChainKey || settings.preferredChainKey;
  const [chainKey, setChainKey] = useState(preferredChainKey);
  const [rpc, setRpc] = useState(settings.getEvmRpcOverride(preferredChainKey));

  useEffect(() => {
    setChainKey(preferredChainKey);
    setRpc(settings.getEvmRpcOverride(preferredChainKey));
  }, [preferredChainKey, settings]);

  useEffect(() => {
    setRpc(settings.getEvmRpcOverride(chainKey));
  }, [chainKey, settings]);

  const onChangeChain = (nextChainKey) => {
    setChainKey(nextChainKey);
    settings.setPreferredEvmChainKey(nextChainKey);
    setRpc(settings.getEvmRpcOverride(nextChainKey));
  };

  const onChangeRpc = (nextRpc) => {
    const value = nextRpc || "";
    setRpc(value);
    settings.setEvmRpcOverride(chainKey, value);
  };

  const selectedChain = getEvmChainByKey(chainKey);
  return {
    chainKey,
    rpc: settings.getResolvedEvmRpc(chainKey, rpc),
    chainId: selectedChain.chainId,
    symbol: selectedChain.symbol,
    chainOptions: EVM_CHAIN_OPTIONS,
    onChangeChain,
    onChangeRpc,
    setChainKey: onChangeChain,
    setRpc: onChangeRpc,
  };
}
