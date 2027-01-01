# Questions and problems

## Is KISI worth money?

No. KISI is a test coin for learning, and the network may start over at any time.

## I lost my device. What now?

Open Kisinode on another device, choose **I have 24 words** and type your notes. With a passkey that your new device also has, choose **Sign in with a passkey**. Without both, nobody can restore the wallet.

## I forgot my password

The 24 words restore the wallet. Delete the wallet from the browser under **Settings**, **Security**, then choose **I have 24 words** and set a new password. Do this only if you have the words.

## The app says that it is open in another tab

Only one tab may run the node, so that its data stays intact. Choose **Use this tab**, or close the other one.

## Why does the node have to catch up?

A node in the browser stops when you close the tab. When you open it again, it fetches the blocks it has missed and checks them. You can send once it has caught up.

## The app says that the network uses a new version

Choose **Reload**, so that your node can take part again.

## The browser does not store data anymore

The node keeps running, but has to catch up again next time. Free some space on the device.

## Why are there no blocks for a while?

Blocks are only made when there is something to record. A block is final because validators have voted for it, not because of blocks after it.

## Who sees my internet address?

The servers that your node connects with, and other browsers, because nodes in browsers also talk to each other directly. The nodes do not tell each other which wallet they belong to. To connect only with servers, switch off **Connect with other browsers** in the settings.

## Can I use MetaMask?

Only to look. Its signatures are not post-quantum, so the network refuses its transactions.

## Somebody asks for my 24 words

Kisinode never asks for your 24 words. Whoever does is trying to rob you.

## Something else is wrong

Report it at [GitHub](https://github.com/ikhsan0x/kisinode/issues). Never include your 24 words or your password.
