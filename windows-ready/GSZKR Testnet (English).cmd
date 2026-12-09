@echo off
cd /d "%~dp0"
rem a newer node that could not be put in place while the old one was running
if exist gszkr-node.new.exe move /y gszkr-node.new.exe gszkr-node.exe >nul
title GSZKR - Testnet
if exist "wallet-testnet\grin-wallet.toml" goto run

echo There is no Testnet wallet here yet. Making one.
echo   1 - a new wallet
echo   2 - restore from a recovery phrase
set /p KIND="Choice, 1 or 2: "
mkdir wallet-testnet 2>nul
mkdir wallet-testnet\node 2>nul
echo.
echo The program asks for a new password, twice.
if "%KIND%"=="2" (
  gszkr-wallet.exe --testnet --top_level_dir "%~dp0wallet-testnet" init -r
) else (
  echo Then it shows the recovery phrase: write it down.
  gszkr-wallet.exe --testnet --top_level_dir "%~dp0wallet-testnet" init
)
if not exist "wallet-testnet\grin-wallet.toml" (
  echo No wallet was made.
  pause
  exit /b
)
>wallet-testnet\node\gszkr.toml echo state = "gszk"
echo.
echo Wallet: %~dp0wallet-testnet
echo Press a key to start the node.
pause >nul
cls

:run
if not exist "wallet-testnet\node" mkdir wallet-testnet\node
echo The node asks for the wallet password and opens the test page in the browser.
echo If the page does not open by itself, copy the address of the line "test page:" into the browser.
echo Testnet: there are no receipts for it, the node syncs from genesis. The first sync takes about 25 minutes and 3.3 GB.
echo Keep this window open. Ctrl+C stops the node.
echo.
gszkr-node.exe --testnet --no-anchor --dir "%~dp0wallet-testnet\node" --wallet-dir "%~dp0wallet-testnet" --ui 3421 --open
echo.
echo The node has stopped.
pause
