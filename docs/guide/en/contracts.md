# Tokens and smart contracts

Contracts are programs that run on the network. They are written in Solidity and compiled with the same tools as for Ethereum.

## Make a token, without code

1. Open **More** on a phone and choose **Create a token**. On a computer, choose **Tokens** in the menu.
2. Enter the **Name of the token**, a **Symbol** and **How many** there are.
3. Decide whether there can be more later. With **No, never**, not even you can change the number. With **Yes, up to a limit**, others have to trust that you do not make too many.
4. Choose **Review**, then **Create now**.

All tokens belong to you at first. Sending them costs a network fee in KISI. **Anybody can use the same name**, so give others the address of the token. A token of your own is for learning and has no price.

## Make unique tokens, such as certificates

Of a unique token (NFT), there is only one. They come in collections, for example all certificates of a class.

1. Choose **Unique tokens**, then **You made** (on a computer **Collections you made**), then **Create a collection**. The highest number of tokens can never be raised, so take a few more than you need.
2. In the collection, choose **Make tokens**. With **A list**, paste one line for each person: who gets it, then a link, straight from a spreadsheet.
3. Lists of more than 20 are split into several transactions, and you sign each one.

**The link is public and can never be changed or removed.** Do not put names of students, grades or phone numbers in it. For those, [proofs](proofs.md) are better. The app never loads pictures of unique tokens by itself, because their website would see your internet address.

## Deploy your own contract

Open **Smart contracts**, choose **Deploy a contract** and give it the JSON file of Foundry, Hardhat or Remix. Compile with the `evmVersion` `osaka` or an older one.

## Use a contract

Choose **Open another contract** and paste its address. The chain only stores the machine code, so you may need the ABI from its author. If KisiScan has verified the source code, the app knows its functions.

Every call is first tried on your own node, so you see a refusal before it costs anything. **Anybody can deploy a contract, and its code can be harmful.** Only send something to contracts that you trust.

## For developers

Ethereum tools such as viem and ethers can read the chain at `https://rpc.kevincode.space`, network number 5474. MetaMask cannot send, because its signatures are not post-quantum. Websites use the Kisinode wallet instead.

- [Smart contracts and RPC](../../CONTRACTS.md)
- [Building apps that use the wallet](../../DAPPS.md)
