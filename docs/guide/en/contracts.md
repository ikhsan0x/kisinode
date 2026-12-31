# Tokens and smart contracts

Contracts are programs that run on the network. They are written in Solidity and compiled with the same tools as for Ethereum.

## Make a token, without code

1. In the app, choose **Contract**, then **Create a token**.
2. Enter the **Name of the token**, a **Symbol** and the **Supply**.
3. Choose **Review**, then **Deploy now**.

All tokens belong to you at first. Nobody can change the name or the supply later. Sending a token costs a network fee in KISI. Anybody can copy the name of a token, so compare the address of its contract.

## Deploy your own contract

Choose **Deploy a contract** and give it the JSON file of Foundry, Hardhat or Remix. Compile with the `evmVersion` `osaka` or an older one.

## Use a contract

Choose **Open another contract** and paste its address. The chain only stores the machine code, so you may need the ABI from its author. If KisiScan has verified the source code, the app knows its functions.

Every call is first tried on your own node, so you see a refusal before it costs anything. **Anybody can deploy a contract, and its code can be harmful.** Only send something to contracts that you trust.

## For developers

Ethereum tools such as viem and ethers can read the chain at `https://rpc.kevincode.space`, network number 5474. MetaMask cannot send, because its signatures are not post-quantum. Websites use the Kisinode wallet instead.

- [Smart contracts and RPC](../../CONTRACTS.md)
- [Building apps that use the wallet](../../DAPPS.md)
