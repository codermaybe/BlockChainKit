import { useEffect, useState } from "react";
import { SOLANA_CLUSTER_OPTIONS, getSolanaClusterByKey } from "../config/chainRegistry";
import { useAppSettings } from "../state/AppSettingsContext";

export function useSolanaCluster() {
  const settings = useAppSettings();
  const preferredClusterKey = settings.preferredSolanaClusterKey;
  const [clusterKey, setClusterKey] = useState(preferredClusterKey);
  const [rpc, setRpc] = useState(settings.getSolanaRpcOverride(preferredClusterKey));

  useEffect(() => {
    setClusterKey(preferredClusterKey);
    setRpc(settings.getSolanaRpcOverride(preferredClusterKey));
  }, [preferredClusterKey, settings]);

  useEffect(() => {
    setRpc(settings.getSolanaRpcOverride(clusterKey));
  }, [clusterKey, settings]);

  const onChangeCluster = (nextClusterKey) => {
    setClusterKey(nextClusterKey);
    settings.setPreferredSolanaClusterKey(nextClusterKey);
    setRpc(settings.getSolanaRpcOverride(nextClusterKey));
  };

  const onChangeRpc = (nextRpc) => {
    const value = nextRpc || "";
    settings.setSolanaRpcOverride(clusterKey, value);
    setRpc(value);
  };

  return {
    clusterKey,
    rpc: settings.getResolvedSolanaRpc(clusterKey, rpc),
    genesisHash: getSolanaClusterByKey(clusterKey).genesisHash,
    clusterOptions: SOLANA_CLUSTER_OPTIONS,
    onChangeCluster,
    onChangeRpc,
    setClusterKey: onChangeCluster,
    setRpc: onChangeRpc,
  };
}
