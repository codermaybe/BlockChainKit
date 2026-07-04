import { Button, Card, Divider, Space, message } from "antd";
import { ethers } from "ethers";
import { useState } from "react";
import { useSensitiveInput } from "../../../../hooks/useSensitiveInput.js";
import { useI18n } from "../../../../lib/i18n.jsx";
import SensitiveField from "../../../shared/SensitiveField.jsx";
import { createFromPrivateKeyList } from "../../../../services/wallet/WalletManager";

const TEXT = {
  zh: {
    invalidMnemonic: "助记词错误，请重新输入",
    invalidPrivateKey: "私钥错误，请重新输入",
    privateKeyNoMnemonic: "私钥无法恢复助记词",
    mnemonic: "助记词",
    privateKey: "私钥",
    recoverMnemonic: "助记词恢复钱包",
    recoverPrivateKey: "私钥恢复钱包",
    walletInfo: "钱包信息",
    walletAddress: "钱包地址",
    walletPrivateKey: "钱包私钥",
    walletMnemonic: "钱包助记词",
  },
  en: {
    invalidMnemonic: "Invalid mnemonic. Please try again.",
    invalidPrivateKey: "Invalid private key. Please try again.",
    privateKeyNoMnemonic: "Mnemonic cannot be recovered from a private key",
    mnemonic: "Mnemonic",
    privateKey: "Private Key",
    recoverMnemonic: "Recover Wallet from Mnemonic",
    recoverPrivateKey: "Recover Wallet from Private Key",
    walletInfo: "Wallet Info",
    walletAddress: "Wallet Address",
    walletPrivateKey: "Wallet Private Key",
    walletMnemonic: "Wallet Mnemonic",
  },
};

const NO_MNEMONIC = "__NO_MNEMONIC__";

export default function WalletRecover() {
  const { locale } = useI18n();
  const text = TEXT[locale] ?? TEXT.zh;
  const mnemonicInput = useSensitiveInput();
  const privateKeyInput = useSensitiveInput();
  const [wallet, setWallet] = useState({
    privateKey: "",
    address: "",
    mnemonic: "",
  });

  const recoverFromMnemonic = () => {
    try {
      const currentMnemonic = mnemonicInput.getOnce();
      const recovered = ethers.Wallet.fromPhrase(currentMnemonic);
      setWallet({
        privateKey: recovered.privateKey,
        address: recovered.address,
        mnemonic: recovered.mnemonic?.phrase || "",
      });
    } catch {
      message.error(text.invalidMnemonic);
    }
  };

  const recoverFromPrivateKey = () => {
    try {
      const currentPrivateKey = privateKeyInput.getOnce();
      const recovered = createFromPrivateKeyList(currentPrivateKey)[0];
      setWallet({
        privateKey: recovered.privateKey,
        address: recovered.address,
        mnemonic: recovered.mnemonic || NO_MNEMONIC,
      });
    } catch {
      message.error(text.invalidPrivateKey);
    }
  };

  return (
    <>
      <br />
      <Space orientation="vertical" size="middle" style={{ width: "100%" }}>
        <SensitiveField {...mnemonicInput} label={text.mnemonic} multiline />
        <Button onClick={recoverFromMnemonic}>{text.recoverMnemonic}</Button>

        <SensitiveField {...privateKeyInput} label={text.privateKey} />
        <Button onClick={recoverFromPrivateKey}>{text.recoverPrivateKey}</Button>
      </Space>
      <Divider />

      <Card title={text.walletInfo}>
        <Space orientation="vertical" size="middle" style={{ width: "100%" }}>
          <SensitiveField value={wallet.address} label={text.walletAddress} readOnly />
          <SensitiveField value={wallet.privateKey} label={text.walletPrivateKey} readOnly />
          <SensitiveField
            value={wallet.mnemonic === NO_MNEMONIC ? text.privateKeyNoMnemonic : wallet.mnemonic}
            label={text.walletMnemonic}
            readOnly
            multiline
          />
        </Space>
      </Card>
    </>
  );
}
