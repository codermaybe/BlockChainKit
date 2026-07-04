import { ethers } from "ethers";
import { Button, Card, QRCode, Space } from "antd";
import { useSensitiveInput } from "../../../../hooks/useSensitiveInput.js";
import { useI18n } from "../../../../lib/i18n.jsx";
import SensitiveField from "../../../shared/SensitiveField.jsx";

const TEXT = {
  zh: {
    title: "钱包创建",
    address: "钱包地址",
    privateKey: "钱包私钥",
    mnemonic: "钱包助记词",
    generate: "生成钱包地址",
  },
  en: {
    title: "Create Wallet",
    address: "Wallet Address",
    privateKey: "Wallet Private Key",
    mnemonic: "Wallet Mnemonic",
    generate: "Generate Wallet Address",
  },
};

export default function WalletCreate() {
  const { locale } = useI18n();
  const text = TEXT[locale] ?? TEXT.zh;
  const walletAddress = useSensitiveInput();
  const walletPrivateKey = useSensitiveInput();
  const walletMnemonic = useSensitiveInput();

  const generateWallet = () => {
    const wallet = ethers.Wallet.createRandom();
    walletAddress.setValue(wallet.address);
    walletPrivateKey.setValue(wallet.privateKey);
    walletMnemonic.setValue(wallet.mnemonic?.phrase || "");
  };

  return (
    <div>
      <br />
      <Card title={text.title}>
        <Space orientation="vertical" size="middle" style={{ width: "100%" }}>
          {walletAddress.value ? <QRCode value={walletAddress.value} /> : null}
          <SensitiveField {...walletAddress} label={text.address} readOnly />
          <SensitiveField {...walletPrivateKey} label={text.privateKey} readOnly />
          <SensitiveField {...walletMnemonic} label={text.mnemonic} readOnly multiline />
        </Space>
      </Card>
      <Button onClick={generateWallet} style={{ marginTop: 16 }}>
        {text.generate}
      </Button>
    </div>
  );
}
