import { useMemo, useState } from "react";
import {
  Alert,
  Button,
  Card,
  InputNumber,
  Modal,
  Radio,
  Space,
  Switch,
  Table,
  Typography,
  message,
} from "antd";
import { DownloadOutlined, WalletOutlined } from "@ant-design/icons";
import {
  createFromMnemonic,
  createFromPrivateKeyList,
  createRandomWallets,
} from "../../../services/wallet/WalletManager";
import { downloadCsv } from "../../../utils/taskRunner";
import { LOG_CATEGORY } from "../../../config/categories.js";
import { useSensitiveInput } from "../../../hooks/useSensitiveInput.js";
import { useTaskLog } from "../../../state/TaskLogContext";
import { useI18n } from "../../../lib/i18n.jsx";
import SensitiveField from "../../shared/SensitiveField.jsx";

const { Text } = Typography;

const TEXT = {
  zh: {
    modes: {
      random: "随机生成",
      mnemonic: "助记词批量派生",
      privateKeyList: "私钥列表导入",
    },
    title: "批量钱包生成（EVM）",
    safetyTitle: "安全提醒",
    safetyDescription: "私钥与助记词属于高敏感信息。建议仅在离线环境操作，不要截图、不要上传云端。",
    count: "生成数量",
    startIndex: "起始索引",
    mnemonic: "助记词",
    mnemonicPlaceholder: "输入助记词（12/24词）",
    privateKeyList: "私钥列表",
    privateKeyListPlaceholder: "每行一个私钥，支持 0x 开头或纯十六进制",
    startGenerate: "开始生成",
    exportCsv: "导出 CSV",
    showPrivateKey: "显示私钥",
    on: "开",
    off: "关",
    highRiskTitle: "高风险操作",
    highRiskContent: "即将显示所有私钥明文，请确认当前环境安全且无人旁观。",
    confirmShow: "确认显示",
    cancel: "取消",
    columns: {
      address: "地址",
      privateKey: "私钥",
      source: "来源",
      derivationPath: "派生路径",
    },
    logStart: "开始批量钱包生成",
    logSuccess: "批量钱包生成完成",
    logError: "批量钱包生成失败",
    generated: (count) => `已生成 ${count} 条钱包记录`,
    generateFailed: "生成失败",
    noExportData: "暂无可导出的数据",
  },
  en: {
    modes: {
      random: "Random",
      mnemonic: "Derive from mnemonic",
      privateKeyList: "Import private key list",
    },
    title: "Batch Wallet Generator (EVM)",
    safetyTitle: "Security Reminder",
    safetyDescription:
      "Private keys and mnemonics are highly sensitive. Use an offline environment, avoid screenshots, and do not upload them to cloud storage.",
    count: "Quantity",
    startIndex: "Start index",
    mnemonic: "Mnemonic",
    mnemonicPlaceholder: "Enter mnemonic (12/24 words)",
    privateKeyList: "Private key list",
    privateKeyListPlaceholder: "One private key per line, with 0x prefix or raw hex",
    startGenerate: "Generate",
    exportCsv: "Export CSV",
    showPrivateKey: "Show private keys",
    on: "On",
    off: "Off",
    highRiskTitle: "High-risk operation",
    highRiskContent:
      "You are about to reveal all private keys in plaintext. Confirm the environment is secure and nobody can see your screen.",
    confirmShow: "Show",
    cancel: "Cancel",
    columns: {
      address: "Address",
      privateKey: "Private key",
      source: "Source",
      derivationPath: "Derivation path",
    },
    logStart: "Started batch wallet generation",
    logSuccess: "Batch wallet generation completed",
    logError: "Batch wallet generation failed",
    generated: (count) => `Generated ${count} wallet records`,
    generateFailed: "Generation failed",
    noExportData: "No data to export",
  },
};

export default function BatchWalletGenerator() {
  const { locale } = useI18n();
  const text = TEXT[locale] ?? TEXT.zh;
  const { addLog } = useTaskLog();
  const [mode, setMode] = useState("random");
  const [count, setCount] = useState(20);
  const [startIndex, setStartIndex] = useState(0);
  const mnemonic = useSensitiveInput();
  const privateKeysText = useSensitiveInput();
  const [wallets, setWallets] = useState([]);
  const [loading, setLoading] = useState(false);
  const [showPrivateKey, setShowPrivateKey] = useState(false);

  const modeOptions = useMemo(
    () => [
      { label: text.modes.random, value: "random" },
      { label: text.modes.mnemonic, value: "mnemonic" },
      { label: text.modes.privateKeyList, value: "private-key-list" },
    ],
    [text]
  );

  const columns = useMemo(
    () => [
      { title: "#", dataIndex: "index", key: "index", width: 90 },
      { title: text.columns.address, dataIndex: "address", key: "address", ellipsis: true },
      {
        title: text.columns.privateKey,
        dataIndex: "privateKey",
        key: "privateKey",
        ellipsis: true,
        render: (value) => (showPrivateKey ? value : "******"),
      },
      {
        title: text.columns.source,
        dataIndex: "source",
        key: "source",
        width: 140,
      },
      {
        title: text.columns.derivationPath,
        dataIndex: "derivationPath",
        key: "derivationPath",
        ellipsis: true,
      },
    ],
    [showPrivateKey, text]
  );

  const handleGenerate = async () => {
    setLoading(true);
    addLog({
      level: "info",
      category: LOG_CATEGORY.BATCH_WALLET,
      message: text.logStart,
      meta: { mode, count, startIndex },
    });
    try {
      let rows = [];
      if (mode === "random") {
        rows = createRandomWallets(count);
      } else if (mode === "mnemonic") {
        rows = createFromMnemonic(mnemonic.getOnce(), count, startIndex);
      } else {
        rows = createFromPrivateKeyList(privateKeysText.getOnce());
      }

      setWallets(rows);
      addLog({
        level: "success",
        category: LOG_CATEGORY.BATCH_WALLET,
        message: text.logSuccess,
        meta: { mode, count: rows.length },
      });
      message.success(text.generated(rows.length));
    } catch (error) {
      addLog({
        level: "error",
        category: LOG_CATEGORY.BATCH_WALLET,
        message: text.logError,
        meta: { mode, error: error?.message || "unknown" },
      });
      message.error(error?.message || text.generateFailed);
    } finally {
      setLoading(false);
    }
  };

  const handleExport = () => {
    if (!wallets.length) {
      message.warning(text.noExportData);
      return;
    }

    const rows = [
      ["#", text.columns.address, text.columns.source, text.columns.derivationPath],
      ...wallets.map((item) => [item.index, item.address, item.source, item.derivationPath]),
    ];
    downloadCsv("batch-wallets.csv", rows);
  };

  const handleShowPrivateKeyChange = (checked) => {
    if (!checked) {
      setShowPrivateKey(false);
      return;
    }

    Modal.confirm({
      title: text.highRiskTitle,
      content: text.highRiskContent,
      okText: text.confirmShow,
      okType: "danger",
      cancelText: text.cancel,
      onOk: () => setShowPrivateKey(true),
    });
  };

  return (
    <Card title={text.title}>
      <Space orientation="vertical" size="middle" style={{ width: "100%" }}>
        <Alert
          type="warning"
          showIcon
          title={text.safetyTitle}
          description={text.safetyDescription}
        />

        <Radio.Group
          options={modeOptions}
          value={mode}
          onChange={(e) => setMode(e.target.value)}
          optionType="button"
          buttonStyle="solid"
        />

        {(mode === "random" || mode === "mnemonic") && (
          <Space wrap>
            <Text>{text.count}</Text>
            <InputNumber
              min={1}
              max={1000}
              value={count}
              onChange={(value) => setCount(value || 1)}
            />
            {mode === "mnemonic" && (
              <>
                <Text>{text.startIndex}</Text>
                <InputNumber
                  min={0}
                  value={startIndex}
                  onChange={(value) => setStartIndex(value || 0)}
                />
              </>
            )}
          </Space>
        )}

        {mode === "mnemonic" && (
          <SensitiveField
            {...mnemonic}
            multiline
            showWarning={false}
            label={text.mnemonic}
            placeholder={text.mnemonicPlaceholder}
          />
        )}

        {mode === "private-key-list" && (
          <SensitiveField
            {...privateKeysText}
            multiline
            showWarning={false}
            label={text.privateKeyList}
            placeholder={text.privateKeyListPlaceholder}
          />
        )}

        <Space>
          <Button
            type="primary"
            icon={<WalletOutlined />}
            onClick={handleGenerate}
            loading={loading}
          >
            {text.startGenerate}
          </Button>
          <Button icon={<DownloadOutlined />} onClick={handleExport}>
            {text.exportCsv}
          </Button>
          <Space>
            <Text>{text.showPrivateKey}</Text>
            <Switch
              checked={showPrivateKey}
              onChange={handleShowPrivateKeyChange}
              checkedChildren={text.on}
              unCheckedChildren={text.off}
            />
          </Space>
        </Space>

        <Table
          rowKey={(record, idx) => `${record.address}-${idx}`}
          loading={loading}
          dataSource={wallets}
          columns={columns}
          pagination={{ pageSize: 8 }}
          scroll={{ x: "max-content" }}
        />
      </Space>
    </Card>
  );
}
