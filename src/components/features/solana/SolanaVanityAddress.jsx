import { useMemo, useRef, useState } from "react";
import {
  Alert,
  Button,
  Card,
  Input,
  InputNumber,
  Modal,
  Radio,
  Space,
  Statistic,
  Switch,
  Table,
  Tag,
  Typography,
  message,
} from "antd";
import { DownloadOutlined, SearchOutlined, StopOutlined } from "@ant-design/icons";
import { Keypair } from "@solana/web3.js";
import { LOG_CATEGORY } from "../../../config/categories.js";
import { useTaskLog } from "../../../state/TaskLogContext";
import { useI18n } from "../../../lib/i18n.jsx";
import { downloadCsv } from "../../../utils/taskRunner";

const { Text } = Typography;

const BASE58_RE = /^[1-9A-HJ-NP-Za-km-z]+$/;

const TEXT = {
  zh: {
    title: "Solana 虚荣地址计算",
    alertTitle: "本工具仅在本地浏览器生成 Keypair",
    alertDescription:
      "匹配长度越长，计算量越大。Secret Key 是钱包控制权，导出后请离线保存，不要上传或截图。",
    matchPosition: "匹配位置",
    prefix: "前缀",
    suffix: "后缀",
    contains: "包含",
    pattern: "匹配字符",
    patternPlaceholder: "例如: SOL 或 abc",
    caseSensitive: "区分大小写",
    targetCount: "目标数量",
    maxAttempts: "最大尝试次数",
    batchSize: "每批尝试",
    start: "开始计算",
    stop: "停止",
    exportCsv: "导出 CSV",
    showSecretKey: "显示 Secret Key",
    on: "开",
    off: "关",
    attempts: "尝试次数",
    found: "命中数量",
    speed: "速度",
    elapsed: "耗时",
    attemptsPerSecond: "次/秒",
    seconds: "秒",
    elapsedValue: (value) => `${(value / 1000).toFixed(2)}秒`,
    stopped: "已停止",
    address: "地址",
    hitAttempt: "命中尝试",
    highRiskTitle: "高风险操作",
    highRiskContent:
      "即将显示本地生成的 Solana Secret Key 明文。请确认当前环境安全且不会被截图或录屏。",
    confirmShow: "确认显示",
    cancel: "取消",
    missingPattern: "请输入要匹配的字符",
    invalidPattern: "Solana 地址使用 Base58，不能包含 0、O、I、l 等字符",
    foundMessage: (count) => `已找到 ${count} 个匹配地址`,
    stoppedMessage: "已停止计算",
    notFound: "达到最大尝试次数，未找到匹配地址",
    calculateFailed: "计算失败",
    noExportResult: "暂无可导出的结果",
    showSecretBeforeExport: "导出前需要先确认显示 Secret Key",
    logStart: "开始计算 Solana 虚荣地址",
    logStopped: "Solana 虚荣地址计算已停止",
    logDone: "Solana 虚荣地址计算完成",
    logError: "Solana 虚荣地址计算失败",
  },
  en: {
    title: "Solana Vanity Address Generator",
    alertTitle: "This tool generates Keypairs only in the local browser",
    alertDescription:
      "Longer patterns require more computation. Secret Key controls the wallet. Store exports offline and do not upload or screenshot them.",
    matchPosition: "Match position",
    prefix: "Prefix",
    suffix: "Suffix",
    contains: "Contains",
    pattern: "Pattern",
    patternPlaceholder: "Example: SOL or abc",
    caseSensitive: "Case sensitive",
    targetCount: "Target count",
    maxAttempts: "Max attempts",
    batchSize: "Attempts per batch",
    start: "Start",
    stop: "Stop",
    exportCsv: "Export CSV",
    showSecretKey: "Show Secret Key",
    on: "On",
    off: "Off",
    attempts: "Attempts",
    found: "Matches",
    speed: "Speed",
    elapsed: "Elapsed",
    attemptsPerSecond: "attempts/sec",
    seconds: "sec",
    elapsedValue: (value) => `${(value / 1000).toFixed(2)}s`,
    stopped: "Stopped",
    address: "Address",
    hitAttempt: "Hit attempt",
    highRiskTitle: "High-risk operation",
    highRiskContent:
      "You are about to reveal locally generated Solana Secret Keys in plaintext. Confirm the environment is secure and cannot be captured.",
    confirmShow: "Show",
    cancel: "Cancel",
    missingPattern: "Enter the pattern to match",
    invalidPattern: "Solana addresses use Base58 and cannot contain characters such as 0, O, I, or l",
    foundMessage: (count) => `Found ${count} matching address${count === 1 ? "" : "es"}`,
    stoppedMessage: "Calculation stopped",
    notFound: "Reached the maximum attempts without finding a matching address",
    calculateFailed: "Calculation failed",
    noExportResult: "No results to export",
    showSecretBeforeExport: "Confirm showing Secret Key before exporting",
    logStart: "Started Solana vanity address calculation",
    logStopped: "Solana vanity address calculation stopped",
    logDone: "Solana vanity address calculation completed",
    logError: "Solana vanity address calculation failed",
  },
};

function normalizePattern(value) {
  return (value || "").trim();
}

function matchesAddress(address, pattern, mode, caseSensitive) {
  const source = caseSensitive ? address : address.toLowerCase();
  const target = caseSensitive ? pattern : pattern.toLowerCase();

  if (mode === "prefix") {
    return source.startsWith(target);
  }
  if (mode === "suffix") {
    return source.endsWith(target);
  }
  return source.includes(target);
}

function secretKeyToJson(secretKey) {
  return `[${Array.from(secretKey).join(",")}]`;
}

function waitForNextFrame() {
  return new Promise((resolve) => {
    window.setTimeout(resolve, 0);
  });
}

export default function SolanaVanityAddress() {
  const { locale } = useI18n();
  const text = TEXT[locale] ?? TEXT.zh;
  const { addLog } = useTaskLog();
  const stopRef = useRef(false);

  const [mode, setMode] = useState("prefix");
  const [pattern, setPattern] = useState("");
  const [caseSensitive, setCaseSensitive] = useState(true);
  const [targetCount, setTargetCount] = useState(1);
  const [maxAttempts, setMaxAttempts] = useState(200000);
  const [batchSize, setBatchSize] = useState(500);
  const [running, setRunning] = useState(false);
  const [showSecretKey, setShowSecretKey] = useState(false);
  const [results, setResults] = useState([]);
  const [stats, setStats] = useState({
    attempts: 0,
    found: 0,
    startedAt: 0,
    elapsedMs: 0,
    stopped: false,
  });

  const patternValue = normalizePattern(pattern);
  const invalidPattern = !!patternValue && !BASE58_RE.test(patternValue);
  const attemptsPerSecond =
    stats.elapsedMs > 0 ? Math.round((stats.attempts / stats.elapsedMs) * 1000) : 0;

  const columns = useMemo(
    () => [
      { title: "#", dataIndex: "index", key: "index", width: 72 },
      {
        title: text.address,
        dataIndex: "address",
        key: "address",
        ellipsis: true,
        render: (value) => (
          <Text copyable ellipsis>
            {value}
          </Text>
        ),
      },
      {
        title: "Secret Key",
        dataIndex: "secretKeyJson",
        key: "secretKeyJson",
        ellipsis: true,
        render: (value) =>
          showSecretKey ? (
            <Text copyable ellipsis>
              {value}
            </Text>
          ) : (
            "******"
          ),
      },
      {
        title: text.hitAttempt,
        dataIndex: "attempts",
        key: "attempts",
        width: 120,
      },
      {
        title: text.elapsed,
        dataIndex: "elapsedMs",
        key: "elapsedMs",
        width: 120,
        render: (value) => text.elapsedValue(value),
      },
    ],
    [showSecretKey, text]
  );

  const resetRunState = () => {
    setResults([]);
    setStats({
      attempts: 0,
      found: 0,
      startedAt: Date.now(),
      elapsedMs: 0,
      stopped: false,
    });
  };

  const handleShowSecretKeyChange = (checked) => {
    if (!checked) {
      setShowSecretKey(false);
      return;
    }

    Modal.confirm({
      title: text.highRiskTitle,
      content: text.highRiskContent,
      okText: text.confirmShow,
      okType: "danger",
      cancelText: text.cancel,
      onOk: () => setShowSecretKey(true),
    });
  };

  const handleStart = async () => {
    const target = normalizePattern(pattern);
    if (!target) {
      message.warning(text.missingPattern);
      return;
    }
    if (!BASE58_RE.test(target)) {
      message.error(text.invalidPattern);
      return;
    }

    stopRef.current = false;
    setRunning(true);
    resetRunState();
    addLog({
      level: "info",
      category: LOG_CATEGORY.SOLANA_VANITY,
      message: text.logStart,
      meta: { mode, pattern: target, targetCount, maxAttempts, caseSensitive },
    });

    const startedAt = performance.now();
    let attempts = 0;
    const foundRows = [];

    try {
      while (!stopRef.current && attempts < maxAttempts && foundRows.length < targetCount) {
        const currentBatch = Math.min(batchSize, maxAttempts - attempts);
        for (let i = 0; i < currentBatch; i += 1) {
          attempts += 1;
          const keypair = Keypair.generate();
          const address = keypair.publicKey.toBase58();

          if (matchesAddress(address, target, mode, caseSensitive)) {
            foundRows.push({
              index: foundRows.length + 1,
              address,
              secretKeyJson: secretKeyToJson(keypair.secretKey),
              attempts,
              elapsedMs: Math.round(performance.now() - startedAt),
            });
            if (foundRows.length >= targetCount) {
              break;
            }
          }
        }

        const elapsedMs = Math.round(performance.now() - startedAt);
        setResults([...foundRows]);
        setStats({
          attempts,
          found: foundRows.length,
          startedAt: Date.now() - elapsedMs,
          elapsedMs,
          stopped: stopRef.current,
        });

        if (!stopRef.current && attempts < maxAttempts && foundRows.length < targetCount) {
          await waitForNextFrame();
        }
      }

      const stopped = stopRef.current;
      const elapsedMs = Math.round(performance.now() - startedAt);
      setStats({
        attempts,
        found: foundRows.length,
        startedAt: Date.now() - elapsedMs,
        elapsedMs,
        stopped,
      });
      setResults(foundRows);

      addLog({
        level: foundRows.length ? "success" : "warning",
        category: LOG_CATEGORY.SOLANA_VANITY,
        message: stopped ? text.logStopped : text.logDone,
        meta: { attempts, found: foundRows.length, elapsedMs },
      });

      if (foundRows.length) {
        message.success(text.foundMessage(foundRows.length));
      } else if (stopped) {
        message.info(text.stoppedMessage);
      } else {
        message.warning(text.notFound);
      }
    } catch (error) {
      addLog({
        level: "error",
        category: LOG_CATEGORY.SOLANA_VANITY,
        message: text.logError,
        meta: { error: error?.message || "unknown" },
      });
      message.error(error?.message || text.calculateFailed);
    } finally {
      setRunning(false);
      stopRef.current = false;
    }
  };

  const handleStop = () => {
    stopRef.current = true;
  };

  const handleExport = () => {
    if (!results.length) {
      message.warning(text.noExportResult);
      return;
    }
    if (!showSecretKey) {
      message.warning(text.showSecretBeforeExport);
      return;
    }

    downloadCsv("solana-vanity-addresses.csv", [
      ["#", text.address, "Secret Key", text.attempts, text.elapsed],
      ...results.map((item) => [
        item.index,
        item.address,
        item.secretKeyJson,
        item.attempts,
        item.elapsedMs,
      ]),
    ]);
  };

  return (
    <Card title={text.title}>
      <Space orientation="vertical" size="middle" style={{ width: "100%" }}>
        <Alert
          type="warning"
          showIcon
          title={text.alertTitle}
          description={text.alertDescription}
        />

        <div className="grid grid-cols-1 gap-3 lg:grid-cols-4">
          <div className="space-y-2">
            <Text strong>{text.matchPosition}</Text>
            <Radio.Group value={mode} onChange={(e) => setMode(e.target.value)} optionType="button">
              <Radio.Button value="prefix">{text.prefix}</Radio.Button>
              <Radio.Button value="suffix">{text.suffix}</Radio.Button>
              <Radio.Button value="contains">{text.contains}</Radio.Button>
            </Radio.Group>
          </div>

          <div className="space-y-2 lg:col-span-2">
            <Text strong>{text.pattern}</Text>
            <Input
              value={pattern}
              onChange={(e) => setPattern(e.target.value)}
              status={invalidPattern ? "error" : undefined}
              placeholder={text.patternPlaceholder}
              disabled={running}
            />
          </div>

          <div className="space-y-2">
            <Text strong>{text.caseSensitive}</Text>
            <div>
              <Switch
                checked={caseSensitive}
                onChange={setCaseSensitive}
                checkedChildren={text.on}
                unCheckedChildren={text.off}
                disabled={running}
              />
            </div>
          </div>
        </div>

        <div className="grid grid-cols-1 gap-3 md:grid-cols-3">
          <div className="space-y-2">
            <Text strong>{text.targetCount}</Text>
            <InputNumber
              className="!w-full"
              min={1}
              max={20}
              value={targetCount}
              onChange={(value) => setTargetCount(value || 1)}
              disabled={running}
            />
          </div>
          <div className="space-y-2">
            <Text strong>{text.maxAttempts}</Text>
            <InputNumber
              className="!w-full"
              min={100}
              max={50000000}
              step={10000}
              value={maxAttempts}
              onChange={(value) => setMaxAttempts(value || 100)}
              disabled={running}
            />
          </div>
          <div className="space-y-2">
            <Text strong>{text.batchSize}</Text>
            <InputNumber
              className="!w-full"
              min={50}
              max={5000}
              step={50}
              value={batchSize}
              onChange={(value) => setBatchSize(value || 50)}
              disabled={running}
            />
          </div>
        </div>

        <Space wrap>
          <Button
            type="primary"
            icon={<SearchOutlined />}
            onClick={handleStart}
            loading={running}
          >
            {text.start}
          </Button>
          <Button icon={<StopOutlined />} onClick={handleStop} disabled={!running}>
            {text.stop}
          </Button>
          <Button icon={<DownloadOutlined />} onClick={handleExport} disabled={!results.length}>
            {text.exportCsv}
          </Button>
          <Space>
            <Text>{text.showSecretKey}</Text>
            <Switch
              checked={showSecretKey}
              onChange={handleShowSecretKeyChange}
              checkedChildren={text.on}
              unCheckedChildren={text.off}
            />
          </Space>
        </Space>

        <Space size="large" wrap>
          <Statistic title={text.attempts} value={stats.attempts} />
          <Statistic title={text.found} value={stats.found} />
          <Statistic title={text.speed} value={attemptsPerSecond} suffix={text.attemptsPerSecond} />
          <Statistic title={text.elapsed} value={(stats.elapsedMs / 1000).toFixed(1)} suffix={text.seconds} />
          {stats.stopped && <Tag color="orange">{text.stopped}</Tag>}
        </Space>

        <Table
          rowKey={(record) => `${record.address}-${record.index}`}
          loading={running}
          dataSource={results}
          columns={columns}
          pagination={{ pageSize: 8 }}
          scroll={{ x: "max-content" }}
        />
      </Space>
    </Card>
  );
}
