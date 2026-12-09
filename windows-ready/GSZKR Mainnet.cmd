@echo off
chcp 65001 >nul
cd /d "%~dp0"
rem a newer node that could not be put in place while the old one was running
if exist gszkr-node.new.exe move /y gszkr-node.new.exe gszkr-node.exe >nul
title GSZKR - Mainnet
if exist "wallet\grin-wallet.toml" goto run

echo Кошелька Mainnet здесь ещё нет. Создаём.
echo   1 - новый кошелёк
echo   2 - восстановить из фразы
set /p KIND="Выбор (1 или 2): "
mkdir wallet 2>nul
mkdir wallet\node 2>nul
echo.
echo Программа спросит новый пароль (дважды).
if "%KIND%"=="2" (
  gszkr-wallet.exe --top_level_dir "%~dp0wallet" init -r
) else (
  echo Затем покажет фразу восстановления - запишите её.
  gszkr-wallet.exe --top_level_dir "%~dp0wallet" init
)
if not exist "wallet\grin-wallet.toml" (
  echo Кошелёк не создан.
  pause
  exit /b
)
>wallet\node\gszkr.toml echo state = "gszk"
echo.
echo Кошелёк создан: %~dp0wallet
echo Нажмите любую клавишу, чтобы запустить ноду.
pause >nul
cls

:run
if not exist "wallet\node" mkdir wallet\node
echo Нода спросит пароль кошелька и откроет тестовую страницу в браузере.
echo Если страница не открылась сама - скопируйте в браузер адрес из строки "test page:".
echo Первая синхронизация занимает 5-8 минут.
echo Это окно не закрывайте. Ctrl+C останавливает ноду.
echo.
gszkr-node.exe --dir "%~dp0wallet\node" --wallet-dir "%~dp0wallet" --ui --open
echo.
echo Нода остановлена.
pause
