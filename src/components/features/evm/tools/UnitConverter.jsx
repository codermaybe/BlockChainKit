import { useState, useCallback } from "react";
import { Input, Typography, Space, message } from "antd";
import { CopyOutlined } from "@ant-design/icons";
import { parseUnits, formatUnits } from "ethers";
import { useI18n } from "../../../../lib/i18n.jsx";

const { Title, Paragraph, Text } = Typography;

const TEXT = {
  zh: {
    copied: "已复制",
    copyFailed: "复制失败",
    title: "单位换算器（Wei / Gwei / Ether）",
    description: "输入任意一项，其余自动换算。支持小数（Gwei、Ether）。",
    weiLabel: "Wei（整数）",
    weiPlaceholder: "例如：1000000000000000000",
    gweiPlaceholder: "例如：1000000000",
    etherPlaceholder: "例如：1",
  },
  en: {
    copied: "Copied",
    copyFailed: "Copy failed",
    title: "Unit Converter (Wei / Gwei / Ether)",
    description: "Enter any value and the others convert automatically. Decimals are supported for Gwei and Ether.",
    weiLabel: "Wei (integer)",
    weiPlaceholder: "Example: 1000000000000000000",
    gweiPlaceholder: "Example: 1000000000",
    etherPlaceholder: "Example: 1",
  },
};

export default function UnitConverter() {
  const { locale } = useI18n();
  const text = TEXT[locale] ?? TEXT.zh;
  const [wei, setWei] = useState("");
  const [gwei, setGwei] = useState("");
  const [ether, setEther] = useState("");

  const copy = useCallback(async (val) => {
    try {
      await navigator.clipboard.writeText(val || "");
      message.success(text.copied);
    } catch {
      message.error(text.copyFailed);
    }
  }, [text]);

  const updateFromWei = useCallback(
    (v) => {
      if (v === "") {
        setWei("");
        setGwei("");
        setEther("");
        return;
      }
      try {
        // v must be integer string
        const g = formatUnits(v, "gwei");
        const e = formatUnits(v, "ether");
        setWei(v);
        setGwei(g);
        setEther(e);
      } catch {
        // ignore invalid
      }
    },
    []
  );

  const updateFromGwei = useCallback(
    (v) => {
      if (v === "") {
        setWei("");
        setGwei("");
        setEther("");
        return;
      }
      try {
        const w = parseUnits(v, "gwei").toString();
        const e = formatUnits(w, "ether");
        setWei(w);
        setGwei(v);
        setEther(e);
      } catch {
        // Ignore invalid intermediate decimal input.
      }
    },
    []
  );

  const updateFromEther = useCallback(
    (v) => {
      if (v === "") {
        setWei("");
        setGwei("");
        setEther("");
        return;
      }
      try {
        const w = parseUnits(v, "ether").toString();
        const g = formatUnits(w, "gwei");
        setWei(w);
        setGwei(g);
        setEther(v);
      } catch {
        // Ignore invalid intermediate decimal input.
      }
    },
    []
  );

  return (
    <div style={{ maxWidth: 720 }}>
      <Title level={4}>{text.title}</Title>
      <Paragraph type="secondary">
        {text.description}
      </Paragraph>

      <Space orientation="vertical" style={{ width: "100%" }} size="middle">
        <div>
          <Text strong style={{ display: "block", marginBottom: 4 }}>
            {text.weiLabel}
          </Text>
          <Input
            placeholder={text.weiPlaceholder}
            value={wei}
            onChange={(e) => {
              const v = e.target.value.trim();
              // Only allow digits for wei
              if (/^\d*$/.test(v)) {
                updateFromWei(v);
              }
            }}
            suffix={<CopyOutlined onClick={() => copy(wei)} />}
          />
        </div>

        <div>
          <Text strong style={{ display: "block", marginBottom: 4 }}>Gwei</Text>
          <Input
            placeholder={text.gweiPlaceholder}
            value={gwei}
            onChange={(e) => {
              const v = e.target.value.trim();
              // allow decimal
              if (/^\d*(?:\.\d*)?$/.test(v)) {
                updateFromGwei(v);
              }
            }}
            suffix={<CopyOutlined onClick={() => copy(gwei)} />}
          />
        </div>

        <div>
          <Text strong style={{ display: "block", marginBottom: 4 }}>Ether</Text>
          <Input
            placeholder={text.etherPlaceholder}
            value={ether}
            onChange={(e) => {
              const v = e.target.value.trim();
              if (/^\d*(?:\.\d*)?$/.test(v)) {
                updateFromEther(v);
              }
            }}
            suffix={<CopyOutlined onClick={() => copy(ether)} />}
          />
        </div>
      </Space>
    </div>
  );
}
