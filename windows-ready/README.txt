GSZKR wallet base - a build for first tests (Windows x64)

Start: double-click "GSZKR Mainnet (English).cmd" (or "GSZKR Testnet (English).cmd").
On the first start it makes a wallet (new, or from a recovery phrase), then starts the node
and opens a test page in the browser. Later starts go straight to the node and the page.
The files without "(English)" are the same with Russian text.

What is here:
  gszkr-node.exe     the Grin node (staging) with our patch: it starts from a ZK history point
  gszkr-wallet.exe   the original grin-wallet, same commands
  wallet, wallet-testnet   wallets and node data (appear after the first start)

The programs are not signed: Windows shows a warning at the first start.

WHAT IS ORIGINAL AND WHAT IS CHANGED

The wallet (gszkr-wallet.exe) is the original grin-wallet: mimblewimble/grin-wallet, branch
staging, commit bd63ebb, not one line changed.

The node (gszkr-node.exe) is the original Grin node with one patch: mimblewimble/grin, branch
staging, commit b8904f9, plus patches/node.patch. What the patch changes:
  headers            original: from genesis, 1.7 GB     here: from a ZK history point, 250 KB
  old headers        original: all kept                 here: an anchor 2 880 blocks below the head
  state download     original: everything               here: modes full, light, minimal, gszk
  old kernels        original: downloaded and verified  here: a kernel receipt can stand for them
  old range proofs   original: downloaded and verified  here: a range proof receipt can stand for them
  dumps              original: none                     here: kernels and range proofs to a file
  HTTP API           original: always on                here: can be off
Networking, consensus, validation of new blocks and the transaction pool are the original code.

New code: starting the node, the settings in gszkr.toml, the anchor record signed with a key from
the wallet seed, the test page.

NODE SETTINGS

File: wallet\node\gszkr.toml (Testnet: wallet-testnet\node\gszkr.toml).
To change: stop the node (Ctrl+C in its window), edit the file in Notepad, start again.

  state = "gszk"            how much of the state to download: "full", "light", "minimal", "gszk"
  receipts = "all"          which receipts to rely on: "headers", "kernels", "headers+kernels", "all"
  anchor_depth = 2880       blocks below the head at which the anchor is set
  p2p_port = 3414           port for other nodes
  api_http_addr = "127.0.0.1:3413"   where the wallet finds the node

state and receipts are read only when the node folder is first filled. To change them later: stop
the node, delete the folder wallet\node\chain_data and the files anchor, anchor.next next to it,
edit gszkr.toml, start. The node syncs again; the wallet is not touched.

The test page is a bench, not a wallet interface: its buttons run gszkr-wallet.exe and show what it
printed. It is served to this computer only (127.0.0.1), by the address with a token that the node
prints in the line "test page:".

Receipts are built into the programs. This build has the header receipt only (Mainnet, height
4 134 220). Kernel and range proof receipts do not exist yet; when they do, they go into the folder
points of the sources and the programs are built again.

Sources, full description and what was tested: https://github.com/DanilaGrinRus/GSZKR/tree/wallet-base
Do not delete the folders wallet and wallet-testnet with the build: the wallets are in them.
