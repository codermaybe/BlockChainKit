import React from "react";
import SolanaBalanceChecker from "../../components/features/solana/SolanaBalanceChecker.jsx";

// Single-tool page: the shell renders the tool directly, without a one-item tab strip.
export default function SolanaTab({ active = true }) {
  return <SolanaBalanceChecker active={active} />;
}
