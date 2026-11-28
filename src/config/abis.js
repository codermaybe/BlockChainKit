export const ERC20_MIN_ABI = [
  "function name() view returns (string)",
  "function symbol() view returns (string)",
  "function decimals() view returns (uint8)",
  "function totalSupply() view returns (uint256)",
  "function balanceOf(address owner) view returns (uint256)",
  "function allowance(address owner, address spender) view returns (uint256)",
  "function approve(address spender, uint256 amount) returns (bool)",
  "function transfer(address to, uint256 amount) returns (bool)",
  "function transferFrom(address from, address to, uint256 amount) returns (bool)",
  "event Transfer(address indexed from, address indexed to, uint256 value)",
  "event Approval(address indexed owner, address indexed spender, uint256 value)",
];

export const ERC721_MIN_ABI = [
  "function balanceOf(address owner) view returns (uint256)",
  "function ownerOf(uint256 tokenId) view returns (address)",
  "function safeTransferFrom(address from, address to, uint256 tokenId)",
  "function safeTransferFrom(address from, address to, uint256 tokenId, bytes data)",
  "function transferFrom(address from, address to, uint256 tokenId)",
  "function approve(address to, uint256 tokenId)",
  "function getApproved(uint256 tokenId) view returns (address)",
  "function setApprovalForAll(address operator, bool approved)",
  "function isApprovedForAll(address owner, address operator) view returns (bool)",
  "event Transfer(address indexed from, address indexed to, uint256 indexed tokenId)",
  "event Approval(address indexed owner, address indexed approved, uint256 indexed tokenId)",
  "event ApprovalForAll(address indexed owner, address indexed operator, bool approved)",
];

export const ERC1155_MIN_ABI = [
  "function balanceOf(address account, uint256 id) view returns (uint256)",
  "function balanceOfBatch(address[] accounts, uint256[] ids) view returns (uint256[])",
  "function setApprovalForAll(address operator, bool approved)",
  "function isApprovedForAll(address account, address operator) view returns (bool)",
  "function safeTransferFrom(address from, address to, uint256 id, uint256 amount, bytes data)",
  "function safeBatchTransferFrom(address from, address to, uint256[] ids, uint256[] amounts, bytes data)",
  "event TransferSingle(address indexed operator, address indexed from, address indexed to, uint256 id, uint256 value)",
  "event TransferBatch(address indexed operator, address indexed from, address indexed to, uint256[] ids, uint256[] values)",
  "event ApprovalForAll(address indexed account, address indexed operator, bool approved)",
  "event URI(string value, uint256 indexed id)",
];

export const OWNABLE_MIN_ABI = [
  "function owner() view returns (address)",
  "function transferOwnership(address newOwner)",
  "function renounceOwnership()",
  "event OwnershipTransferred(address indexed previousOwner,address indexed newOwner)",
];
export const ACCESS_CONTROL_MIN_ABI = [
  "function hasRole(bytes32 role,address account) view returns (bool)",
  "function getRoleAdmin(bytes32 role) view returns (bytes32)",
  "function grantRole(bytes32 role,address account)",
  "function revokeRole(bytes32 role,address account)",
  "function renounceRole(bytes32 role,address callerConfirmation)",
  "event RoleGranted(bytes32 indexed role,address indexed account,address indexed sender)",
  "event RoleRevoked(bytes32 indexed role,address indexed account,address indexed sender)",
];
export const ERC4626_MIN_ABI = [
  "function asset() view returns (address)",
  "function totalAssets() view returns (uint256)",
  "function totalSupply() view returns (uint256)",
  "function balanceOf(address owner) view returns (uint256)",
  "function convertToShares(uint256 assets) view returns (uint256)",
  "function convertToAssets(uint256 shares) view returns (uint256)",
  "function maxDeposit(address receiver) view returns (uint256)",
  "function previewDeposit(uint256 assets) view returns (uint256)",
  "function deposit(uint256 assets,address receiver) returns (uint256)",
  "function maxMint(address receiver) view returns (uint256)",
  "function previewMint(uint256 shares) view returns (uint256)",
  "function mint(uint256 shares,address receiver) returns (uint256)",
  "function maxWithdraw(address owner) view returns (uint256)",
  "function previewWithdraw(uint256 assets) view returns (uint256)",
  "function withdraw(uint256 assets,address receiver,address owner) returns (uint256)",
  "function maxRedeem(address owner) view returns (uint256)",
  "function previewRedeem(uint256 shares) view returns (uint256)",
  "function redeem(uint256 shares,address receiver,address owner) returns (uint256)",
  "event Deposit(address indexed sender,address indexed owner,uint256 assets,uint256 shares)",
  "event Withdraw(address indexed sender,address indexed receiver,address indexed owner,uint256 assets,uint256 shares)",
];
// EIP-1967 defines slots and events, not a universal implementation() method.
export const EIP1967_EVENTS_ABI = [
  "event Upgraded(address indexed implementation)",
  "event AdminChanged(address previousAdmin,address newAdmin)",
  "event BeaconUpgraded(address indexed beacon)",
];

export const CONTRACT_PRESETS = [
  {
    key: "general",
    name: "通用",
    nameEn: "General",
    abi: null,
    description: "任意 ABI，手动粘贴",
    descriptionEn: "Any ABI, pasted manually",
  },
  {
    key: "erc20",
    name: "ERC20",
    nameEn: "ERC20",
    abi: ERC20_MIN_ABI,
    description: "同质化代币",
    descriptionEn: "Fungible token",
  },
  {
    key: "erc721",
    name: "ERC721",
    nameEn: "ERC721",
    abi: ERC721_MIN_ABI,
    description: "非同质化代币",
    descriptionEn: "Non-fungible token",
  },
  {
    key: "erc1155",
    name: "ERC1155",
    nameEn: "ERC1155",
    abi: ERC1155_MIN_ABI,
    description: "多代币标准",
    descriptionEn: "Multi-token standard",
  },
  { key: "ownable", name: "Ownable", nameEn: "Ownable", abi: OWNABLE_MIN_ABI, description: "所有者与所有权变更", descriptionEn: "Owner and ownership changes" },
  { key: "access-control", name: "AccessControl", nameEn: "AccessControl", abi: ACCESS_CONTROL_MIN_ABI, description: "角色权限", descriptionEn: "Role permissions" },
  { key: "erc4626", name: "ERC-4626", nameEn: "ERC-4626", abi: ERC4626_MIN_ABI, description: "代币化金库", descriptionEn: "Tokenized vault" },
  { key: "eip1967", name: "EIP-1967 代理事件", nameEn: "EIP-1967 proxy events", abi: EIP1967_EVENTS_ABI, description: "代理事件；实现/Admin/Beacon 通过 Code / Storage 查询", descriptionEn: "Proxy events; inspect implementation/admin/beacon in Code / Storage" },
];
