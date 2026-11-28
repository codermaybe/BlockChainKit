export function parseLineItems(text) {
  return (text || "")
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter(Boolean);
}

// RPC results may contain untrusted contract strings. A spreadsheet must open
// them as text; raw evidence remains available in the Operation and artifacts.
export function serializeCsv(rows) {
  return rows
    .map((row) =>
      row
        .map((field) => {
          const value = field === null || field === undefined ? "" : `${field}`;
          const text = /^[\s\uFEFF]*[=+@-]|^[\t\r\n]/u.test(value) ? `'${value}` : value;
          return `"${text.replace(/"/g, '""')}"`;
        })
        .join(",")
    )
    .join("\n");
}

export function downloadCsv(filename, rows) {
  const csv = serializeCsv(rows);
  const blob = new Blob([csv], { type: "text/csv;charset=utf-8;" });
  const url = URL.createObjectURL(blob);
  const link = document.createElement("a");
  link.href = url;
  link.download = filename;
  link.style.display = "none";
  document.body.appendChild(link);
  link.click();
  document.body.removeChild(link);
  URL.revokeObjectURL(url);
}

// Presentation labels only; Native states still drive every action and outcome.
export function operationStateLabel(state, locale) {
  const labels = {
    prepared: ["待确认", "Prepared"], running: ["执行中", "Running"],
    cancel_requested: ["正在停止", "Stopping"], succeeded: ["成功", "Succeeded"], failed: ["失败", "Failed"],
    cancelled: ["已停止", "Cancelled"], interrupted: ["已中断", "Interrupted"],
    broadcasting: ["正在提交", "Broadcasting"], submitted: ["已提交", "Submitted"],
    indeterminate: ["待核对", "Indeterminate"], dormant: ["已休眠", "Dormant"],
  };
  return labels[state]?.[locale === "zh" ? 0 : 1] || state;
}

// Visual tone for a Native state; prepared/indeterminate need the user's attention.
export function operationStateTone(state) {
  if (state === "succeeded") return "success";
  if (["failed", "interrupted"].includes(state)) return "danger";
  if (["prepared", "indeterminate", "dormant"].includes(state)) return "warning";
  if (state === "cancelled") return "muted";
  return "info";
}

export function shortHash(value, head = 8, tail = 6) {
  if (!value || value.length <= head + tail + 3) return value;
  return `${value.slice(0, head)}…${value.slice(-tail)}`;
}
