@echo off
chcp 65001 >nul
cd /d "%~dp0"
rem a newer node that could not be put in place while the old one was running
if exist gszkr-node.new.exe move /y gszkr-node.new.exe gszkr-node.exe >nul
title GSZKR - тестовой сети
if exist "wallet-testnet\grin-wallet.toml" goto run

echo Кошелька тестовой сети здесь ещё нет. Создаём.
echo   1 - новый кошелёк
echo   2 - восстановить из фразы
set /p KIND="Выбор (1 или 2): "
mkdir wallet-testnet 2>nul
mkdir wallet-testnet\node 2>nul
echo.
echo Программа спросит новый пароль (дважды).
if "%KIND%"=="2" (
  gszkr-wallet.exe --testnet --top_level_dir "%~dp0wallet-testnet" init -r
) else (
  echo Затем покажет фразу восстановления - запишите её.
  gszkr-wallet.exe --testnet --top_level_dir "%~dp0wallet-testnet" init
)
if not exist "wallet-testnet\grin-wallet.toml" (
  echo Кошелёк не создан.
  pause
  exit /b
)
>wallet-testnet\node\gszkr.toml echo state = "gszk"
echo.
echo Кошелёк создан: %~dp0wallet-testnet
echo Нажмите любую клавишу, чтобы запустить ноду.
pause >nul
cls

:run
if not exist "wallet-testnet\node" mkdir wallet-testnet\node
echo Нода спросит пароль кошелька и откроет тестовую страницу в браузере.
echo Если страница не открылась сама - скопируйте в браузер адрес из строки "test page:".
echo Тестовая сеть: квитанций для неё нет, нода идёт с генезиса. Первая синхронизация около 25 минут и 3,3 ГБ.
echo Это окно не закрывайте. Ctrl+C останавливает ноду.
echo.
gszkr-node.exe --testnet --no-anchor --dir "%~dp0wallet-testnet\node" --wallet-dir "%~dp0wallet-testnet" --ui 3421 --open
echo.
echo Нода остановлена.
pause
