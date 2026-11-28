export const ABI_CODEC_MODES = ["calldata", "parameters", "output"];
export const ABI_CODEC_LIMITS = { parameters: 64, signature: 4096, data: 131074, value: 65536 };
export const ABI_CODEC_EXAMPLES = {
  calldata: "transfer(address,uint256)",
  parameters: "f(uint256[],(address,uint256),bytes)",
  output: "balanceOf(address)(uint256)",
};

// Draft text composition only; Native Core parses and validates every definition.
export function composeCodecSignature(name, rows, mode) {
  const params = rows.map((row) => `${row.type.trim()}${row.name.trim() ? ` ${row.name.trim()}` : ""}`).join(",");
  return mode === "output" ? `${name.trim() || "f"}()(${params})` : `${name.trim() || "f"}(${params})`;
}
