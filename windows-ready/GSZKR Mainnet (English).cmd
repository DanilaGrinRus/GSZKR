@echo off
cd /d "%~dp0"
rem a newer node that could not be put in place while the old one was running
if exist gszkr-node.new.exe move /y gszkr-node.new.exe gszkr-node.exe >nul
title GSZKR - Mainnet
if exist "wallet\grin-wallet.toml" goto run

echo There is no Mainnet wallet here yet. Making one.
echo   1 - a new wallet
echo   2 - restore from a recovery phrase
set /p KIND="Choice, 1 or 2: "
mkdir wallet 2>nul
mkdir wallet\node 2>nul
echo.
echo The program asks for a new password, twice.
if "%KIND%"=="2" (
  gszkr-wallet.exe --top_level_dir "%~dp0wallet" init -r
) else (
  echo Then it shows the recovery phrase: write it down.
  gszkr-wallet.exe --top_level_dir "%~dp0wallet" init
)
if not exist "wallet\grin-wallet.toml" (
  echo No wallet was made.
  pause
  exit /b
)
>wallet\node\gszkr.toml echo state = "gszk"
echo.
echo Wallet: %~dp0wallet
echo Press a key to start the node.
pause >nul
cls

:run
if not exist "wallet\node" mkdir wallet\node
echo The node asks for the wallet password and opens the test page in the browser.
echo If the page does not open by itself, copy the address of the line "test page:" into the browser.
echo The first sync takes 5 to 8 minutes.
echo Keep this window open. Ctrl+C stops the node.
echo.
gszkr-node.exe --dir "%~dp0wallet\node" --wallet-dir "%~dp0wallet" --ui --open
echo.
echo The node has stopped.
pause
